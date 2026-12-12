//! Collections: aging, DSO, dispute reason coding, next-best-action, write-off authority (C-09),
//! and an indicative allowance matrix.

use crate::billing::Receivables;
use crate::money::Money;
use chrono::{Duration, NaiveDate};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Bucket {
    Current,
    Days1To30,
    Days31To60,
    Days61To90,
    Over90,
}

impl Bucket {
    pub const ALL: [Bucket; 5] =
        [Bucket::Current, Bucket::Days1To30, Bucket::Days31To60, Bucket::Days61To90, Bucket::Over90];

    pub fn label(self) -> &'static str {
        match self {
            Bucket::Current => "Current",
            Bucket::Days1To30 => "1-30",
            Bucket::Days31To60 => "31-60",
            Bucket::Days61To90 => "61-90",
            Bucket::Over90 => "90+",
        }
    }

    /// Bucket by days past due (zero or negative = current).
    pub fn for_days_past_due(d: i64) -> Bucket {
        match d {
            i64::MIN..=0 => Bucket::Current,
            1..=30 => Bucket::Days1To30,
            31..=60 => Bucket::Days31To60,
            61..=90 => Bucket::Days61To90,
            _ => Bucket::Over90,
        }
    }

    /// Illustrative reserve rate, not a calibrated loss model.
    pub fn illustrative_reserve_rate(self) -> Decimal {
        match self {
            Bucket::Current => dec!(0.01),
            Bucket::Days1To30 => dec!(0.03),
            Bucket::Days31To60 => dec!(0.10),
            Bucket::Days61To90 => dec!(0.25),
            Bucket::Over90 => dec!(0.50),
        }
    }
}

#[derive(Debug, Clone)]
pub struct AgingRow {
    pub customer: String,
    pub invoice: String,
    pub invoice_date: NaiveDate,
    pub due: NaiveDate,
    pub days_past_due: i64,
    pub bucket: Bucket,
    pub amount: Money,
    pub disputed: bool,
    pub action: &'static str,
}

/// Aging of invoice balances still in AccountsReceivable (deductions are reported separately).
pub fn aging(ar: &Receivables, as_of: NaiveDate) -> Vec<AgingRow> {
    ar.items()
        .iter()
        .filter(|i| i.open > Money::ZERO)
        .map(|i| {
            let dpd = (as_of - i.invoice.due()).num_days();
            let disputed = i.dispute_since.is_some();
            AgingRow {
                customer: i.invoice.customer().to_string(),
                invoice: i.invoice.id().to_string(),
                invoice_date: i.invoice.date(),
                due: i.invoice.due(),
                days_past_due: dpd,
                bucket: Bucket::for_days_past_due(dpd),
                amount: i.open,
                disputed,
                action: next_best_action(dpd, disputed),
            }
        })
        .collect()
}

/// Rules-first next-best-action (DESIGN 8.5); a drafting model could replace the text later.
pub fn next_best_action(days_past_due: i64, disputed: bool) -> &'static str {
    if disputed {
        return "Hold dunning; resolve the dispute";
    }
    match Bucket::for_days_past_due(days_past_due) {
        Bucket::Current => "None; not yet due",
        Bucket::Days1To30 => "Send friendly reminder",
        Bucket::Days31To60 => "Call the AP contact; confirm payment date",
        Bucket::Days61To90 => "Escalate to account owner; consider credit hold",
        Bucket::Over90 => "Review for allowance or write-off",
    }
}

pub fn aging_total(rows: &[AgingRow]) -> Money {
    rows.iter().map(|r| r.amount).sum()
}

pub fn bucket_totals(rows: &[AgingRow]) -> Vec<(Bucket, Money)> {
    Bucket::ALL.iter().map(|b| (*b, rows.iter().filter(|r| r.bucket == *b).map(|r| r.amount).sum())).collect()
}

/// Indicative allowance from the aging matrix, rounded to cents.
pub fn indicative_allowance(rows: &[AgingRow]) -> Money {
    bucket_totals(rows).into_iter().map(|(b, amt)| amt.times(b.illustrative_reserve_rate())).sum::<Money>().round_cents()
}

/// DSO = AR (including deductions still owed) / billings in the trailing 90 days x 90.
pub fn dso(ar: &Receivables, as_of: NaiveDate) -> Option<Decimal> {
    let from = as_of - Duration::days(90);
    let billings: Money = ar
        .items()
        .iter()
        .filter(|i| i.invoice.date() > from && i.invoice.date() <= as_of)
        .map(|i| i.invoice.amount())
        .sum();
    if billings.is_zero() {
        return None;
    }
    let owed: Money = ar.items().iter().map(|i| i.outstanding()).sum();
    Some((owed.0 / billings.0 * dec!(90)).round_dp(1))
}

/// Keyword rules for coding a dispute or deduction reason (AI can replace this later).
pub fn code_reason(text: &str) -> &'static str {
    let t = text.to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| t.contains(w));
    if has(&["duplicate", "double"]) {
        "DUPLICATE_BILLING"
    } else if has(&["rate", "price", "pricing"]) {
        "PRICING"
    } else if has(&["seat", "user", "license count", "quantity"]) {
        "QUANTITY"
    } else if has(&["tax", "vat"]) {
        "TAX"
    } else if has(&["outage", "sla", "service", "down"]) {
        "SERVICE_QUALITY"
    } else if has(&["freight", "shipping"]) {
        "FREIGHT"
    } else {
        "OTHER"
    }
}

#[derive(Debug, Error, PartialEq, Eq)]
#[error("segregation of duties: {person} both posted and approved the write-off")]
pub struct SodViolation {
    pub person: String,
}

/// Control C-09: the person who posts a write-off may not approve it.
pub fn check_write_off_authority(posted_by: &str, approved_by: &str) -> Result<(), SodViolation> {
    if posted_by.trim().eq_ignore_ascii_case(approved_by.trim()) {
        Err(SodViolation { person: posted_by.to_string() })
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buckets_by_days_past_due() {
        let b = Bucket::for_days_past_due;
        assert_eq!(b(-5), Bucket::Current);
        assert_eq!(b(0), Bucket::Current);
        assert_eq!(b(1), Bucket::Days1To30);
        assert_eq!(b(30), Bucket::Days1To30);
        assert_eq!(b(31), Bucket::Days31To60);
        assert_eq!(b(61), Bucket::Days61To90);
        assert_eq!(b(91), Bucket::Over90);
    }

    #[test]
    fn write_off_needs_two_people() {
        assert!(check_write_off_authority("A", "B").is_ok());
        assert!(check_write_off_authority("J. Reyes", "j. reyes ").is_err());
    }

    #[test]
    fn reason_codes() {
        assert_eq!(code_reason("seat count disputed by customer"), "QUANTITY");
        assert_eq!(code_reason("rate_dispute"), "PRICING");
        assert_eq!(code_reason("who knows"), "OTHER");
    }
}
