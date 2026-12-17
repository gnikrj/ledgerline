//! ASC 606 revenue subledger: performance obligations, SSP allocation, ratable and
//! point-in-time recognition, prospective modifications, and prepaid credit pools.

use crate::contract::{Active, Contract};
use crate::ledger::Account;
use crate::money::Money;
use crate::scenario::LineKind;
use chrono::{Duration, NaiveDate};
use rust_decimal::Decimal;
use std::collections::BTreeMap;

/// One stretch of a ratable schedule. `base` is what had been earned before `from`;
/// `total` is spread evenly over the days from `from` to the obligation's end.
#[derive(Debug, Clone)]
struct Segment {
    from: NaiveDate,
    base: Money,
    total: Money,
}

#[derive(Debug, Clone)]
enum Pattern {
    Ratable { end: NaiveDate, segments: Vec<Segment> },
    PointInTime { satisfied: bool },
}

#[derive(Debug, Clone)]
pub struct Obligation {
    pub contract: String,
    pub line: String,
    pub kind: LineKind,
    pub stream: Account,
    pub start: NaiveDate,
    pub end: NaiveDate,
    /// Transaction price allocated to this obligation (after SSP reallocation).
    pub allocated: Money,
    pub posted: Money,
    pattern: Pattern,
}

fn days(from: NaiveDate, to: NaiveDate) -> i64 {
    (to - from).num_days() + 1
}

impl Obligation {
    pub fn ratable(
        contract: &str,
        line: &str,
        kind: LineKind,
        stream: Account,
        start: NaiveDate,
        end: NaiveDate,
        allocated: Money,
    ) -> Obligation {
        Obligation {
            contract: contract.into(),
            line: line.into(),
            kind,
            stream,
            start,
            end,
            allocated,
            posted: Money::ZERO,
            pattern: Pattern::Ratable { end, segments: vec![Segment { from: start, base: Money::ZERO, total: allocated }] },
        }
    }

    pub fn point_in_time(
        contract: &str,
        line: &str,
        kind: LineKind,
        stream: Account,
        start: NaiveDate,
        end: NaiveDate,
        allocated: Money,
    ) -> Obligation {
        Obligation {
            contract: contract.into(),
            line: line.into(),
            kind,
            stream,
            start,
            end,
            allocated,
            posted: Money::ZERO,
            pattern: Pattern::PointInTime { satisfied: false },
        }
    }

    pub fn is_ratable(&self) -> bool {
        matches!(self.pattern, Pattern::Ratable { .. })
    }

    pub fn is_satisfied(&self) -> bool {
        matches!(self.pattern, Pattern::PointInTime { satisfied: true })
    }

    /// Cumulative revenue earned through `through`, by the rounding rule in DESIGN.md
    /// section 2: round(total x days elapsed / days in segment), so periods never drift.
    pub fn cumulative(&self, through: NaiveDate) -> Money {
        match &self.pattern {
            Pattern::PointInTime { satisfied } => {
                if *satisfied { self.allocated } else { Money::ZERO }
            }
            Pattern::Ratable { end, segments } => {
                let Some(seg) = segments.iter().rev().find(|s| s.from <= through) else {
                    return Money::ZERO;
                };
                let elapsed = days(seg.from, through.min(*end));
                let seg_days = days(seg.from, *end);
                if seg_days <= 0 {
                    return seg.base + seg.total;
                }
                let part = seg.total.times(Decimal::from(elapsed) / Decimal::from(seg_days)).round_cents();
                seg.base + part
            }
        }
    }

    /// Revenue still to post if the books are closed through `through`.
    pub fn due(&self, through: NaiveDate) -> Money {
        self.cumulative(through) - self.posted
    }

    /// Prospective modification: what was earned before `effective` stays; the unearned
    /// remainder plus the billed delta is spread over the days from `effective` to the end.
    pub fn modify(&mut self, effective: NaiveDate, billed_delta: Money) {
        let effective = effective.max(self.start);
        let base = self.cumulative(effective - Duration::days(1));
        let new_total = self.allocated + billed_delta;
        if let Pattern::Ratable { segments, .. } = &mut self.pattern {
            segments.push(Segment { from: effective, base, total: new_total - base });
        }
        self.allocated = new_total;
    }

    pub fn satisfy(&mut self) -> Money {
        if let Pattern::PointInTime { satisfied } = &mut self.pattern {
            *satisfied = true;
        }
        self.allocated - self.posted
    }
}

/// ASC 606 step 4: when 2+ fixed-fee lines carry an SSP, split the combined fixed price in
/// proportion to SSP. Returns the allocated price per line id (all lines are present).
/// The last line absorbs rounding so allocations sum exactly to the price.
pub fn allocate(contract: &Contract<Active>) -> BTreeMap<String, Money> {
    let mut out: BTreeMap<String, Money> =
        contract.lines().iter().map(|l| (l.id.clone(), l.amount)).collect();
    let group: Vec<_> =
        contract.lines().iter().filter(|l| l.kind.is_reallocable() && l.ssp.is_some()).collect();
    if group.len() < 2 {
        return out;
    }
    let price: Money = group.iter().map(|l| l.amount).sum();
    let ssp_total: Money = group.iter().map(|l| l.ssp.unwrap_or(Money::ZERO)).sum();
    if ssp_total.is_zero() {
        return out;
    }
    let mut assigned = Money::ZERO;
    for (i, l) in group.iter().enumerate() {
        let share = if i == group.len() - 1 {
            price - assigned
        } else {
            price.times(l.ssp.unwrap_or(Money::ZERO).0 / ssp_total.0).round_cents()
        };
        assigned += share;
        out.insert(l.id.clone(), share);
    }
    out
}

/// A prepaid credit pack. Usage draws it down; what remains at expiry is breakage.
#[derive(Debug, Clone)]
pub struct CreditPool {
    pub line: String,
    pub funded: Money,
    pub balance: Money,
    pub expires: NaiveDate,
    pub expired: bool,
    /// Free trial credits (no cash received): no revenue when drawn, no breakage at expiry.
    pub promo: bool,
}

impl CreditPool {
    pub fn draw(&mut self, amount: Money) -> Money {
        let take = amount.min(self.balance);
        self.balance -= take;
        take
    }

    /// Returns the breakage amount (zero if already expired).
    pub fn expire(&mut self) -> Money {
        if self.expired {
            return Money::ZERO;
        }
        self.expired = true;
        std::mem::replace(&mut self.balance, Money::ZERO)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::{Contract, ContractLine, CreditCheck};
    use crate::scenario::Billing;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn ob(total: &str, start: &str, end: &str) -> Obligation {
        Obligation::ratable("K1", "L1", LineKind::Subscription, Account::SubscriptionRevenue, d(start), d(end), Money::parse(total))
    }

    #[test]
    fn ratable_matches_the_design_example() {
        let o = ob("120000.00", "2026-01-15", "2027-01-14");
        assert_eq!(o.cumulative(d("2026-01-31")), Money::parse("5589.04"));
        assert_eq!(o.cumulative(d("2026-03-31")), Money::parse("24986.30"));
        assert_eq!(o.cumulative(d("2027-01-14")), Money::parse("120000.00"));
        assert_eq!(o.cumulative(d("2030-01-01")), Money::parse("120000.00"));
        assert_eq!(o.cumulative(d("2026-01-14")), Money::ZERO);
    }

    #[test]
    fn month_by_month_postings_sum_exactly_to_the_total() {
        let mut o = ob("100.00", "2026-01-01", "2026-12-31");
        let mut sum = Money::ZERO;
        for m in 1..=12u32 {
            let month_end = if m == 12 { d("2026-12-31") } else { crate::billing::add_months(d("2026-01-01"), m) - Duration::days(1) };
            let due = o.due(month_end);
            o.posted += due;
            sum += due;
        }
        assert_eq!(sum, Money::parse("100.00"));
    }

    #[test]
    fn modification_is_prospective() {
        let mut o = ob("36000.00", "2026-01-01", "2026-12-31");
        let before = o.cumulative(d("2026-03-31"));
        assert_eq!(before, Money::parse("8876.71"));
        o.modify(d("2026-04-01"), Money::parse("9041.10"));
        assert_eq!(o.cumulative(d("2026-03-31")), before);
        assert_eq!(o.cumulative(d("2026-12-31")), Money::parse("45041.10"));
    }

    #[test]
    fn ssp_reallocation() {
        let line = |id: &str, kind, amt: &str, ssp: &str| ContractLine {
            id: id.into(),
            kind,
            amount: Money::parse(amt),
            billing: Some(Billing::AnnualInAdvance),
            metric: None,
            pricing: None,
            expires: None,
            ssp: Some(Money::parse(ssp)),
        };
        let k = Contract::draft(
            "K1",
            "C1",
            d("2026-01-01"),
            d("2026-01-01"),
            d("2026-12-31"),
            vec![line("L1", LineKind::Subscription, "90000", "80000"), line("L2", LineKind::Services, "30000", "20000")],
        )
        .confirm(&CreditCheck::new(Money::parse("1000000"), Money::ZERO, Money::ZERO))
        .unwrap();
        let a = allocate(&k);
        assert_eq!(a["L1"], Money::parse("96000.00"));
        assert_eq!(a["L2"], Money::parse("24000.00"));
    }

    #[test]
    fn credit_pool_draw_and_breakage() {
        let mut p = CreditPool { line: "L1".into(), funded: Money::parse("100"), balance: Money::parse("100"), expires: d("2026-03-31"), expired: false, promo: false };
        assert_eq!(p.draw(Money::parse("30")), Money::parse("30"));
        assert_eq!(p.draw(Money::parse("100")), Money::parse("70"));
        assert_eq!(p.expire(), Money::ZERO);
        assert_eq!(p.expire(), Money::ZERO);
    }
}
