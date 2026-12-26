//! Measures derived from a finished run: launch readiness (DESIGN 16.5) and billing quality (17.6).
//! Nothing here posts or decides anything; every figure is recomputed from the run's own records.

use crate::capability::{self, Entry};
use crate::engine::Run;
use crate::metering::ReadState;
use crate::money::Money;
use crate::prebill::ReviewRow;
use crate::scenario::RootCause;
use crate::usage::{self, UsageRecord};
use chrono::NaiveDate;
use rust_decimal::{Decimal, RoundingStrategy};
use std::collections::{BTreeMap, BTreeSet};

pub struct CapabilityRow {
    pub capability: String,
    pub meter: String,
    pub metric: String,
    pub owner: String,
    pub price: String,
    pub rule: String,
    pub state: &'static str,
    pub readiness: &'static str,
    /// Why go-live would be refused today.
    pub blockers: Vec<String>,
    pub requested_on: NaiveDate,
    pub live_on: Option<NaiveDate>,
    pub tests_passed: usize,
    pub tests_total: usize,
    pub signed_off_by: String,
    pub source_unit: String,
    pub held_quantity: u64,
    /// None until there is a rating to value it with.
    pub held_value: Option<Money>,
    pub first_billed: Option<NaiveDate>,
    pub margin: Margin,
}

impl CapabilityRow {
    pub fn time_to_monetize(&self) -> Option<i64> {
        self.first_billed.map(|d| (d - self.requested_on).num_days())
    }
}

/// Revenue against an illustrative cost to serve.
#[derive(Debug, Clone, Copy, Default)]
pub struct Margin {
    pub units: u64,
    pub revenue: Money,
    pub cost: Option<Money>,
}

impl Margin {
    pub fn amount(&self) -> Option<Money> {
        self.cost.map(|c| self.revenue - c)
    }
    pub fn pct(&self) -> Option<Decimal> {
        self.amount().and_then(|m| pct(m.0, self.revenue.0))
    }
}

/// One decimal place, halves rounded up: the way a reader would round it. (Money uses banker's rounding.)
fn tenth(x: Decimal) -> Decimal {
    let mut x = x.round_dp_with_strategy(1, RoundingStrategy::MidpointAwayFromZero);
    x.rescale(1);
    x
}

/// `part` as a percentage of `whole`, to one decimal place.
pub fn pct(part: Decimal, whole: Decimal) -> Option<Decimal> {
    (!whole.is_zero()).then(|| tenth(part / whole * Decimal::from(100)))
}

/// Usage revenue, units and cost for one capability by month. Usage covered by trial credits earns nothing.
pub fn margins(run: &Run, e: &Entry) -> BTreeMap<String, Margin> {
    let cost = e.rating().and_then(|r| r.cost_per_unit);
    let mut out: BTreeMap<String, Margin> = BTreeMap::new();
    for f in run.usage_facts.iter().filter(|f| f.metric == e.profile().metric && f.quantity > 0) {
        let trial: Money = run.promo_ledger.iter().filter(|r| r.event == "drawn" && r.reference == f.invoice).map(|r| r.amount).sum();
        let m = out.entry(f.period.clone()).or_default();
        m.units += f.quantity;
        m.revenue += f.invoice_amount + f.credit_applied - trial;
        m.cost = cost.map(|c| Money(Decimal::from(m.units) * c).round_cents());
    }
    out
}

pub fn capability_rows(run: &Run) -> Vec<CapabilityRow> {
    run.registry.entries.iter().map(|e| capability_row(run, e)).collect()
}

fn capability_row(run: &Run, e: &Entry) -> CapabilityRow {
    let p = e.profile();
    let tests = e.test_results();
    // held usage, valued a contract and a month at a time, the way it would be billed
    let mut held: BTreeMap<(Option<&str>, String), Vec<UsageRecord>> = BTreeMap::new();
    for r in run.metering.readings.iter().filter(|r| r.meter == p.meter && matches!(r.state, ReadState::Held(_))) {
        let rec = UsageRecord { event_id: r.event_id.clone(), date: r.used_on, metric: p.metric.clone(), quantity: r.quantity };
        held.entry((r.contract.as_deref(), usage::period_of(r.used_on))).or_default().push(rec);
    }
    let held_value = e.rating().map(|_| {
        held.iter()
            .filter_map(|((k, label), recs)| {
                let price = k.and_then(|k| run.metric_price(k, &p.metric, recs[0].date));
                e.value(recs, price, usage::month_days(label))
            })
            .sum()
    });
    let total = margins(run, e).values().fold(Margin::default(), |a, m| Margin {
        units: a.units + m.units,
        revenue: a.revenue + m.revenue,
        cost: m.cost.map(|c| c + a.cost.unwrap_or_default()),
    });
    CapabilityRow {
        capability: p.capability.clone(),
        meter: p.meter.clone(),
        metric: p.metric.clone(),
        owner: p.owner.clone(),
        price: e.rating().map(|r| r.price_label.clone()).unwrap_or_default(),
        rule: e.rating().map(|r| capability::rule_text(p, &r.conversion)).unwrap_or_default(),
        state: e.state(),
        readiness: e.readiness(),
        blockers: e.blockers(),
        requested_on: p.requested_on,
        live_on: e.live_on(),
        tests_passed: tests.iter().filter(|(_, r)| r.as_ref().is_some_and(|r| r.passed())).count(),
        tests_total: tests.len(),
        signed_off_by: e.signoff().map(|s| s.by.clone()).unwrap_or_default(),
        source_unit: p.source_unit.clone(),
        held_quantity: held.values().flatten().map(|r| r.quantity).sum(),
        held_value,
        first_billed: run.capability_billed.get(&p.capability).copied(),
        margin: total,
    }
}

/// One month of billing quality. Everything is counted in the month that was billed, not the month
/// the invoice or the credit happened to be posted, so a late credit marks down the bill run that
/// caused it.
#[derive(Debug, Clone, Default)]
pub struct QualityRow {
    pub period: String,
    pub invoices: usize,
    pub right_first_time: usize,
    pub billed: Money,
    pub error_credits: Money,
    pub readings: usize,
    pub readings_on_time: usize,
    pub drafts: usize,
    pub drafts_flagged: usize,
    /// Days each flagged draft was held, up to the as-of date if it is still in review.
    pub days_held: i64,
    pub launches: Vec<i64>,
}

fn share(part: usize, whole: usize) -> Option<Decimal> {
    pct(Decimal::from(part as u64), Decimal::from(whole as u64))
}

fn mean(sum: i64, n: usize) -> Option<Decimal> {
    (n > 0).then(|| tenth(Decimal::from(sum) / Decimal::from(n as u64)))
}

impl QualityRow {
    pub fn first_time_right(&self) -> Option<Decimal> {
        share(self.right_first_time, self.invoices)
    }
    pub fn accuracy(&self) -> Option<Decimal> {
        pct((self.billed - self.error_credits).0, self.billed.0)
    }
    pub fn metering_reliability(&self) -> Option<Decimal> {
        share(self.readings_on_time, self.readings)
    }
    pub fn flagged(&self) -> Option<Decimal> {
        share(self.drafts_flagged, self.drafts)
    }
    pub fn avg_days_held(&self) -> Option<Decimal> {
        mean(self.days_held, self.drafts_flagged)
    }
    pub fn time_to_monetize(&self) -> Option<Decimal> {
        mean(self.launches.iter().sum(), self.launches.len())
    }
}

/// The month an invoice bills for: the usage month, or the month a scheduled invoice fell due to be raised.
fn billed_month(run: &Run, invoice: &str) -> Option<String> {
    if let Some(f) = run.usage_facts.iter().find(|f| f.invoice == invoice) {
        return Some(f.period.clone());
    }
    run.ar.get(invoice).map(|i| usage::period_of(i.invoice.scheduled_for()))
}

/// Billing quality for every closed month.
pub fn billing_quality(run: &Run) -> Vec<QualityRow> {
    let months: BTreeSet<&String> = run.closed.iter().map(|c| &c.label).collect();
    let mut rows: BTreeMap<&str, QualityRow> = months.into_iter().map(|m| (m.as_str(), QualityRow { period: m.clone(), ..Default::default() })).collect();
    let wrong: BTreeMap<&str, Money> = run.credit_memos.iter().filter(|m| m.root_cause == RootCause::BillingError).fold(BTreeMap::new(), |mut a, m| {
        *a.entry(m.invoice.as_str()).or_default() += m.amount;
        a
    });
    for i in run.ar.items() {
        let id = i.invoice.id();
        let Some(row) = billed_month(run, id).and_then(|m| rows.get_mut(m.as_str())) else { continue };
        row.invoices += 1;
        row.billed += i.invoice.amount();
        match wrong.get(id) {
            Some(credit) => row.error_credits += *credit,
            None => row.right_first_time += 1,
        }
    }
    let month_of: BTreeMap<&str, &str> = run.usage_facts.iter().map(|f| (f.invoice.as_str(), f.period.as_str())).collect();
    for r in run.metering.readings.iter().filter(|r| !matches!(r.state, ReadState::Duplicate | ReadState::Refused)) {
        let month = usage::period_of(r.used_on);
        let Some(row) = rows.get_mut(month.as_str()) else { continue };
        row.readings += 1;
        // a draft in review counts: metering did its part, and days held measures the wait
        let invoice = run.metering.billed_on.get(&r.event_id);
        row.readings_on_time += usize::from(invoice.and_then(|i| month_of.get(i.as_str())).is_some_and(|m| *m == month));
    }
    for r in &run.reviews {
        let Some(row) = rows.get_mut(r.period.as_str()) else { continue };
        row.drafts += 1;
        if ReviewRow::flagged(r) {
            row.drafts_flagged += 1;
            row.days_held += r.days_held(run.as_of);
        }
    }
    for c in capability_rows(run) {
        // the launch counts in the month whose usage it first billed
        let first = run.usage_facts.iter().filter(|f| f.metric == c.metric && f.quantity > 0 && !run.metering.drafts.contains(&f.invoice)).map(|f| f.period.as_str()).min();
        if let (Some(days), Some(row)) = (c.time_to_monetize(), first.and_then(|m| rows.get_mut(m))) {
            row.launches.push(days);
        }
    }
    rows.into_values().collect()
}
