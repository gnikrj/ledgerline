//! Metering: what happens to a reading between the product and the invoice (DESIGN section 15).
//!
//! Every reading received ends in exactly one place: a duplicate, refused, held (with a reason),
//! invoiced, or booked and waiting for its period to close. C-42 proves the places add up to what
//! was received, and compares what was received with the product's own daily totals.

use crate::money::Money;
use chrono::NaiveDate;
use std::collections::{BTreeMap, BTreeSet};

/// Why a reading cannot be billed yet. Held readings are never dropped: they are listed, aged and
/// released when the reason is fixed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum HoldReason {
    /// The service is not registered to a contract.
    NoContract,
    /// The meter is not in the catalog, or the contract has no line that prices it.
    NoPrice,
    /// The usage date is outside the contract's term.
    OutsideTerm,
    /// The meter belongs to a capability that has not finished its launch (section 16).
    CapabilityNotLive,
}

impl HoldReason {
    pub fn text(self) -> &'static str {
        match self {
            HoldReason::NoContract => "service is not registered to a contract",
            HoldReason::NoPrice => "meter has no price on the contract",
            HoldReason::OutsideTerm => "usage date is outside the contract term",
            HoldReason::CapabilityNotLive => "capability is not live yet",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadState {
    Duplicate,
    Refused,
    Held(HoldReason),
    Booked,
}

#[derive(Debug, Clone)]
pub struct Reading {
    pub event_id: String,
    /// The product service that metered it. Usage sent straight to billing carries its contract id.
    pub service: String,
    pub meter: String,
    pub used_on: NaiveDate,
    pub arrived: NaiveDate,
    pub quantity: u64,
    pub contract: Option<String>,
    pub metric: Option<String>,
    pub state: ReadState,
    /// Sent to a cloud marketplace as a metering record.
    pub to_marketplace: bool,
}

/// The product's own count for one service, meter and day, compared with what billing received.
#[derive(Debug, Clone)]
pub struct SourceTotal {
    pub service: String,
    pub meter: String,
    pub used_on: NaiveDate,
    pub reported: u64,
    pub received: u64,
    pub flagged: Option<NaiveDate>,
    pub cleared: Option<NaiveDate>,
    /// Value of the first difference found, when the line has a simple unit price.
    pub value: Option<Money>,
    pub first_gap: i128,
}

/// A run of days on which a daily meter reported nothing.
#[derive(Debug, Clone)]
pub struct Silence {
    pub service: String,
    pub meter: String,
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub flagged: NaiveDate,
    pub cleared: Option<NaiveDate>,
}

/// One daily metering record sent to a cloud marketplace.
#[derive(Debug, Clone)]
pub struct Submission {
    pub quantity: u64,
    pub rejected: Option<(NaiveDate, String)>,
    pub accepted_again: Option<NaiveDate>,
    pub value: Option<Money>,
}

impl Submission {
    pub fn open(&self) -> bool {
        self.rejected.is_some() && self.accepted_again.is_none()
    }
}

/// A group of held readings: one exception per service, meter and reason.
#[derive(Debug, Clone)]
pub struct Hold {
    pub service: String,
    pub meter: String,
    pub reason: HoldReason,
    pub since: NaiveDate,
}

/// (contract, metric, day)
pub type SubmissionKey = (String, String, NaiveDate);

#[derive(Debug, Default)]
pub struct Metering {
    pub readings: Vec<Reading>,
    pub totals: Vec<SourceTotal>,
    pub silences: Vec<Silence>,
    pub submissions: BTreeMap<SubmissionKey, Submission>,
    pub holds: Vec<Hold>,
    /// Invoice (or credit draw) that billed each reading, by event_id.
    pub billed_on: BTreeMap<String, String>,
    /// Usage booked and not yet invoiced at the as-of date, straight from the open periods.
    pub open_qty: BTreeMap<(String, String), u64>,
    /// Drafts still in review: their readings are not invoiced yet (section 17).
    pub drafts: BTreeSet<String>,
    /// Days with a reading, per daily meter that has reported at least once.
    pub days_seen: BTreeMap<(String, String), BTreeSet<NaiveDate>>,
}

/// Where received readings ended up, in the order the waterfall shows them.
pub const BUCKETS: [&str; 5] = ["duplicate", "refused", "held", "invoiced", "open"];

impl Metering {
    pub fn received(&self, service: &str, meter: &str, day: NaiveDate) -> u64 {
        self.readings
            .iter()
            .filter(|r| r.state != ReadState::Duplicate && r.service == service && r.meter == meter && r.used_on == day)
            .map(|r| r.quantity)
            .sum()
    }

    /// The one place a reading is in.
    pub fn bucket(&self, r: &Reading) -> &'static str {
        match r.state {
            ReadState::Duplicate => "duplicate",
            ReadState::Refused => "refused",
            ReadState::Held(_) => "held",
            ReadState::Booked if self.billed_on.get(&r.event_id).is_some_and(|i| !self.drafts.contains(i)) => "invoiced",
            ReadState::Booked => "open",
        }
    }

    /// Tie readings to the invoice that rates them.
    pub fn bill(&mut self, ids: impl IntoIterator<Item = String>, invoice: &str) {
        self.billed_on.extend(ids.into_iter().map(|id| (id, invoice.to_string())));
    }

    /// (metric or unmapped meter, bucket) -> (readings, quantity)
    pub fn waterfall(&self) -> BTreeMap<(String, &'static str), (usize, u64)> {
        let mut m: BTreeMap<(String, &'static str), (usize, u64)> = BTreeMap::new();
        for r in &self.readings {
            let e = m.entry((r.metric.clone().unwrap_or_else(|| r.meter.clone()), self.bucket(r))).or_default();
            e.0 += 1;
            e.1 += r.quantity;
        }
        m
    }

    pub fn held(&self, h: &Hold) -> (usize, u64) {
        self.readings
            .iter()
            .filter(|r| r.service == h.service && r.meter == h.meter && r.state == ReadState::Held(h.reason))
            .fold((0, 0), |a, r| (a.0 + 1, a.1 + r.quantity))
    }
}
