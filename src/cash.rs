//! Cash application. A `Payment` is created only by the bank feed (which rejects a repeated
//! payment_id, C-05) and `apply` takes it by value with no Clone, so the same payment cannot
//! be applied twice (see tests/compile_fail/apply_payment_twice.rs).

use crate::billing::Receivables;
use crate::money::Money;
use chrono::NaiveDate;
use std::collections::HashSet;
use thiserror::Error;

/// A raw line from the bank file.
#[derive(Debug, Clone)]
pub struct BankLine {
    pub payment_id: String,
    pub customer: String,
    pub date: NaiveDate,
    pub amount: Money,
    pub remittance: Vec<String>,
    pub reason: Option<String>,
}

/// Cash received and not yet applied. Not Clone or Copy: it is consumed by `apply`.
#[derive(Debug)]
pub struct Payment {
    id: String,
    customer: String,
    date: NaiveDate,
    amount: Money,
    remittance: Vec<String>,
    reason: Option<String>,
}

impl Payment {
    pub fn id(&self) -> &str {
        &self.id
    }
    pub fn amount(&self) -> Money {
        self.amount
    }
    pub fn customer(&self) -> &str {
        &self.customer
    }
    pub fn date(&self) -> NaiveDate {
        self.date
    }
}

#[derive(Debug, Error, PartialEq, Eq)]
#[error("duplicate bank line: payment_id {0} was already received")]
pub struct DuplicateBankLine(pub String);

#[derive(Debug, Default)]
pub struct BankFeed {
    seen: HashSet<String>,
    pub received: Vec<(String, Money)>,
    pub duplicates: Vec<String>,
}

impl BankFeed {
    pub fn new() -> BankFeed {
        BankFeed::default()
    }

    pub fn receive(&mut self, line: BankLine) -> Result<Payment, DuplicateBankLine> {
        if !self.seen.insert(line.payment_id.clone()) {
            self.duplicates.push(line.payment_id.clone());
            return Err(DuplicateBankLine(line.payment_id));
        }
        self.received.push((line.payment_id.clone(), line.amount));
        Ok(Payment {
            id: line.payment_id,
            customer: line.customer,
            date: line.date,
            amount: line.amount,
            remittance: line.remittance,
            reason: line.reason,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Allocation {
    pub invoice: String,
    pub amount: Money,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deduction {
    pub invoice: String,
    pub amount: Money,
    pub reason: String,
}

/// Cash on account: received, not applied to any invoice yet.
#[derive(Debug, Clone)]
pub struct Unapplied {
    pub payment_id: String,
    pub customer: String,
    pub received: NaiveDate,
    pub remaining: Money,
}

#[derive(Debug)]
pub struct Applied {
    pub payment_id: String,
    pub customer: String,
    pub date: NaiveDate,
    pub amount: Money,
    pub allocations: Vec<Allocation>,
    pub deductions: Vec<Deduction>,
    pub unapplied: Option<Unapplied>,
    /// Remittance ids that could not be used (unknown invoice or another customer's invoice).
    pub rejected_remittance: Vec<String>,
}

/// Apply a payment to the invoices it lists, oldest first. A residual on an invoice that
/// received cash, when the bank line carries a reason, moves to deductions. Whatever cash is
/// left stays unapplied. Consumes the payment.
pub fn apply(payment: Payment, ar: &mut Receivables) -> Applied {
    let Payment { id, customer, date, amount, remittance, reason } = payment;
    let mut rejected = Vec::new();
    let mut listed: Vec<(NaiveDate, String)> = Vec::new();
    for inv in &remittance {
        match ar.get(inv) {
            Some(item) if item.invoice.customer() == customer => listed.push((item.invoice.date(), inv.clone())),
            _ => rejected.push(inv.clone()),
        }
    }
    listed.sort();
    let mut remaining = amount;
    let mut allocations = Vec::new();
    for (_, inv) in &listed {
        let Some(item) = ar.get_mut(inv) else { continue };
        let take = remaining.min(item.open);
        if take.is_zero() {
            continue;
        }
        item.open -= take;
        item.first_payment.get_or_insert(date);
        remaining -= take;
        allocations.push(Allocation { invoice: inv.clone(), amount: take });
    }
    let mut deductions = Vec::new();
    if let Some(reason) = reason.filter(|r| !r.trim().is_empty()) {
        for a in &allocations {
            let Some(item) = ar.get_mut(&a.invoice) else { continue };
            if item.open > Money::ZERO {
                let amt = item.open;
                item.open = Money::ZERO;
                item.deduction += amt;
                item.deduction_reason = Some(reason.clone());
                deductions.push(Deduction { invoice: a.invoice.clone(), amount: amt, reason: reason.clone() });
            }
        }
    }
    let unapplied = (remaining > Money::ZERO).then(|| Unapplied {
        payment_id: id.clone(),
        customer: customer.clone(),
        received: date,
        remaining,
    });
    Applied { payment_id: id, customer, date, amount, allocations, deductions, unapplied, rejected_remittance: rejected }
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum MatchError {
    #[error("invoice {0} not found")]
    UnknownInvoice(String),
    #[error("invoice {invoice} belongs to a different customer than payment {payment}")]
    WrongCustomer { invoice: String, payment: String },
    #[error("nothing to apply: invoice {0} has no open balance or the payment has no unapplied cash")]
    NothingToApply(String),
}

/// Apply unapplied cash to one invoice (analyst `match`, or an approved/auto AI match).
/// Applies the smaller of the two balances and returns the amount applied.
pub fn match_unapplied(u: &mut Unapplied, ar: &mut Receivables, invoice: &str, on: NaiveDate) -> Result<Money, MatchError> {
    let item = ar.get_mut(invoice).ok_or_else(|| MatchError::UnknownInvoice(invoice.into()))?;
    if item.invoice.customer() != u.customer {
        return Err(MatchError::WrongCustomer { invoice: invoice.into(), payment: u.payment_id.clone() });
    }
    let take = u.remaining.min(item.open);
    if take.is_zero() {
        return Err(MatchError::NothingToApply(invoice.into()));
    }
    item.open -= take;
    item.first_payment.get_or_insert(on);
    u.remaining -= take;
    Ok(take)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::billing::{BillingSource, Invoice, IssueContext, PaymentTerms, schedule};
    use crate::contract::{Contract, ContractLine, CreditCheck};
    use crate::scenario::{Billing, LineKind};

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn book(amount: &str) -> Receivables {
        let line = ContractLine {
            id: "L1".into(),
            kind: LineKind::Subscription,
            amount: Money::parse(amount),
            billing: Some(Billing::AnnualInAdvance),
            metric: None,
            pricing: None,
            expires: None,
            ssp: None,
        };
        let k = Contract::draft("K1", "C1", d("2026-01-01"), d("2026-01-01"), d("2026-12-31"), vec![line])
            .confirm(&CreditCheck::new(Money::parse("1000000"), Money::ZERO, Money::ZERO))
            .unwrap();
        let ctx = IssueContext { customer: "C1", terms: PaymentTerms::net(30), date: d("2026-01-01"), usage: None };
        let mut ar = Receivables::default();
        for s in schedule(&k) {
            ar.add(crate::prebill::ReviewedInvoice::outside_review(Invoice::issue(BillingSource::Scheduled(s), &ctx).unwrap()));
        }
        ar
    }

    fn line(id: &str, amount: &str, remit: &[&str], reason: Option<&str>) -> BankLine {
        BankLine {
            payment_id: id.into(),
            customer: "C1".into(),
            date: d("2026-02-01"),
            amount: Money::parse(amount),
            remittance: remit.iter().map(|s| s.to_string()).collect(),
            reason: reason.map(String::from),
        }
    }

    #[test]
    fn bank_feed_rejects_duplicates() {
        let mut f = BankFeed::new();
        assert!(f.receive(line("P1", "10", &[], None)).is_ok());
        assert_eq!(f.receive(line("P1", "10", &[], None)).unwrap_err(), DuplicateBankLine("P1".into()));
        assert_eq!(f.duplicates.len(), 1);
    }

    #[test]
    fn exact_payment_clears_the_invoice() {
        let mut ar = book("1000.00");
        let p = BankFeed::new().receive(line("P1", "1000.00", &["K1-L1-2026-01"], None)).unwrap();
        let a = apply(p, &mut ar);
        assert_eq!(a.allocations[0].amount, Money::parse("1000.00"));
        assert!(a.unapplied.is_none() && a.deductions.is_empty());
        assert_eq!(ar.total_open(), Money::ZERO);
    }

    #[test]
    fn short_pay_with_reason_becomes_a_deduction() {
        let mut ar = book("1000.00");
        let p = BankFeed::new().receive(line("P1", "950.00", &["K1-L1-2026-01"], Some("freight"))).unwrap();
        let a = apply(p, &mut ar);
        assert_eq!(a.deductions[0].amount, Money::parse("50.00"));
        assert_eq!(ar.total_open(), Money::ZERO);
        assert_eq!(ar.total_deductions(), Money::parse("50.00"));
    }

    #[test]
    fn short_pay_without_reason_stays_in_ar() {
        let mut ar = book("1000.00");
        let p = BankFeed::new().receive(line("P1", "950.00", &["K1-L1-2026-01"], None)).unwrap();
        apply(p, &mut ar);
        assert_eq!(ar.total_open(), Money::parse("50.00"));
    }

    #[test]
    fn excess_and_no_remittance_stay_unapplied_then_match() {
        let mut ar = book("1000.00");
        let p = BankFeed::new().receive(line("P1", "1200.00", &["K1-L1-2026-01"], None)).unwrap();
        let a = apply(p, &mut ar);
        assert_eq!(a.unapplied.as_ref().unwrap().remaining, Money::parse("200.00"));

        let mut ar = book("1000.00");
        let p = BankFeed::new().receive(line("P2", "1000.00", &[], None)).unwrap();
        let mut u = apply(p, &mut ar).unapplied.unwrap();
        assert_eq!(ar.total_open(), Money::parse("1000.00"));
        let n = match_unapplied(&mut u, &mut ar, "K1-L1-2026-01", d("2026-02-12")).unwrap();
        assert_eq!(n, Money::parse("1000.00"));
        assert_eq!(u.remaining, Money::ZERO);
        assert!(match_unapplied(&mut u, &mut ar, "K1-L1-2026-01", d("2026-02-12")).is_err());
    }
}
