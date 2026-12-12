//! Usage metering: dedupe by event_id (C-04), monthly periods, closing, and rating.
//!
//! An open `UsagePeriod` can only become billable by `close(self)`, which consumes it and
//! returns a `ClosedUsagePeriod` (private fields). Billing accepts only the closed type
//! (control C-02; see tests/compile_fail/invoice_open_usage_period.rs).

use crate::money::Money;
use crate::scenario::Pricing;
use chrono::{Datelike, NaiveDate};
use rust_decimal::Decimal;
use std::collections::{BTreeMap, HashSet};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageRecord {
    pub event_id: String,
    pub date: NaiveDate,
    pub metric: String,
    pub quantity: u64,
}

/// Remembers every event_id it has accepted. A repeat is refused and counted (C-04).
#[derive(Debug, Default)]
pub struct UsageMeter {
    seen: HashSet<String>,
    pub accepted: usize,
    pub duplicates: Vec<String>,
}

impl UsageMeter {
    pub fn accept(&mut self, event_id: &str) -> bool {
        if self.seen.insert(event_id.to_string()) {
            self.accepted += 1;
            true
        } else {
            self.duplicates.push(event_id.to_string());
            false
        }
    }
}

/// "YYYY-MM" label for a date.
pub fn period_of(date: NaiveDate) -> String {
    format!("{:04}-{:02}", date.year(), date.month())
}

/// First and last day of a "YYYY-MM" period.
pub fn period_bounds(period: &str) -> Option<(NaiveDate, NaiveDate)> {
    let (y, m) = period.split_once('-')?;
    let (y, m): (i32, u32) = (y.parse().ok()?, m.parse().ok()?);
    let first = NaiveDate::from_ymd_opt(y, m, 1)?;
    let next = if m == 12 { NaiveDate::from_ymd_opt(y + 1, 1, 1)? } else { NaiveDate::from_ymd_opt(y, m + 1, 1)? };
    Some((first, next.pred_opt()?))
}

pub fn next_period(period: &str) -> Option<String> {
    let (_, end) = period_bounds(period)?;
    Some(period_of(end.succ_opt()?))
}

/// Usage collected for one contract and one month, still open for new records.
#[derive(Debug)]
pub struct UsagePeriod {
    contract: String,
    period: String,
    records: Vec<UsageRecord>,
}

impl UsagePeriod {
    pub fn new(contract: impl Into<String>, period: impl Into<String>) -> UsagePeriod {
        UsagePeriod { contract: contract.into(), period: period.into(), records: Vec::new() }
    }

    pub fn add(&mut self, record: UsageRecord) {
        self.records.push(record);
    }

    pub fn contract(&self) -> &str {
        &self.contract
    }

    pub fn period(&self) -> &str {
        &self.period
    }

    pub fn records(&self) -> &[UsageRecord] {
        &self.records
    }

    /// Freeze the period. Consumes the open period, so nothing can be added afterwards.
    pub fn close(self) -> ClosedUsagePeriod {
        ClosedUsagePeriod { contract: self.contract, period: self.period, records: self.records }
    }
}

/// A frozen usage period. The only way to get one is `UsagePeriod::close`.
#[derive(Debug)]
pub struct ClosedUsagePeriod {
    contract: String,
    period: String,
    records: Vec<UsageRecord>,
}

impl ClosedUsagePeriod {
    pub fn contract(&self) -> &str {
        &self.contract
    }

    pub fn period(&self) -> &str {
        &self.period
    }

    pub fn records(&self) -> &[UsageRecord] {
        &self.records
    }

    pub fn quantity(&self, metric: &str) -> u64 {
        self.records.iter().filter(|r| r.metric == metric).map(|r| r.quantity).sum()
    }

    /// Largest single-day quantity for the metric (days with several events are summed).
    pub fn peak_day(&self, metric: &str) -> u64 {
        let mut per_day: BTreeMap<NaiveDate, u64> = BTreeMap::new();
        for r in self.records.iter().filter(|r| r.metric == metric) {
            *per_day.entry(r.date).or_default() += r.quantity;
        }
        per_day.values().copied().max().unwrap_or(0)
    }

    /// Rated amount for one metric, rounded to cents once.
    pub fn rate(&self, pricing: &Pricing, metric: &str) -> Money {
        rate_quantities(pricing, self.quantity(metric), self.peak_day(metric))
    }
}

/// Pure rating function: the same code is used to bill and to recompute (C-06).
/// Tiers are graduated: each tier's units are charged at that tier's price.
pub fn rate_quantities(pricing: &Pricing, quantity: u64, peak_day: u64) -> Money {
    let raw = match pricing {
        Pricing::Flat { unit_price } => Decimal::from(quantity) * unit_price,
        Pricing::PeakDay { unit_price } => Decimal::from(peak_day) * unit_price,
        Pricing::Tiered { tiers } => {
            let mut total = Decimal::ZERO;
            let mut floor = 0u64;
            for t in tiers {
                let ceiling = t.up_to.unwrap_or(u64::MAX);
                if quantity > floor {
                    let units = quantity.min(ceiling) - floor;
                    total += Decimal::from(units) * t.unit_price;
                }
                floor = ceiling;
                if quantity <= ceiling {
                    break;
                }
            }
            total
        }
    };
    Money(raw).round_cents()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenario::Tier;
    use rust_decimal_macros::dec;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn rec(id: &str, date: &str, qty: u64) -> UsageRecord {
        UsageRecord { event_id: id.into(), date: d(date), metric: "m".into(), quantity: qty }
    }

    fn tiered() -> Pricing {
        Pricing::Tiered {
            tiers: vec![
                Tier { up_to: Some(1_000_000), unit_price: dec!(0.001) },
                Tier { up_to: None, unit_price: dec!(0.0008) },
            ],
        }
    }

    #[test]
    fn meter_counts_duplicates() {
        let mut m = UsageMeter::default();
        assert!(m.accept("a"));
        assert!(!m.accept("a"));
        assert_eq!((m.accepted, m.duplicates.len()), (1, 1));
    }

    #[test]
    fn tiered_rating_is_graduated() {
        assert_eq!(rate_quantities(&tiered(), 2_000_000, 0), Money::parse("1800.00"));
        assert_eq!(rate_quantities(&tiered(), 1_200_000, 0), Money::parse("1160.00"));
        assert_eq!(rate_quantities(&tiered(), 500, 0), Money::parse("0.50"));
        assert_eq!(rate_quantities(&tiered(), 0, 0), Money::ZERO);
    }

    #[test]
    fn peak_day_uses_the_busiest_day() {
        let mut p = UsagePeriod::new("K1", "2026-01");
        p.add(rec("1", "2026-01-05", 120));
        p.add(rec("2", "2026-01-18", 100));
        p.add(rec("3", "2026-01-18", 80));
        let closed = p.close();
        assert_eq!(closed.peak_day("m"), 180);
        assert_eq!(closed.rate(&Pricing::PeakDay { unit_price: dec!(40.00) }, "m"), Money::parse("7200.00"));
    }

    #[test]
    fn period_helpers() {
        assert_eq!(period_of(d("2026-01-31")), "2026-01");
        assert_eq!(period_bounds("2026-02").unwrap().1, d("2026-02-28"));
        assert_eq!(next_period("2026-12").unwrap(), "2027-01");
    }
}
