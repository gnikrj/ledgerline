//! Contracts with a typestate: `Contract<Draft>` becomes `Contract<Active>` only by passing
//! a credit check (control C-01). Billing and provisioning take `&Contract<Active>`, so billing
//! a draft contract does not compile (see tests/compile_fail/bill_draft_contract.rs).

use crate::money::Money;
use crate::scenario::{Billing, ContractDef, LineKind, Pricing};
use chrono::NaiveDate;
use std::marker::PhantomData;
use thiserror::Error;

#[derive(Debug, Clone)]
pub struct Draft;
#[derive(Debug, Clone)]
pub struct Active;

#[derive(Debug, Clone)]
pub struct ContractLine {
    pub id: String,
    pub kind: LineKind,
    /// Price for the whole term (subscription, services, data), monthly minimum (commit),
    /// or credit pack size (prepaid). Zero for pure usage lines.
    pub amount: Money,
    pub billing: Option<Billing>,
    pub metric: Option<String>,
    pub pricing: Option<Pricing>,
    pub expires: Option<NaiveDate>,
    pub ssp: Option<Money>,
}

/// A customer contract. The private state marker means nothing outside this module can
/// build a `Contract<Active>` directly.
#[derive(Debug, Clone)]
pub struct Contract<S> {
    id: String,
    customer: String,
    signed: NaiveDate,
    start: NaiveDate,
    end: NaiveDate,
    lines: Vec<ContractLine>,
    _state: PhantomData<S>,
}

impl<S> Contract<S> {
    pub fn id(&self) -> &str {
        &self.id
    }
    pub fn customer(&self) -> &str {
        &self.customer
    }
    pub fn signed(&self) -> NaiveDate {
        self.signed
    }
    pub fn start(&self) -> NaiveDate {
        self.start
    }
    pub fn end(&self) -> NaiveDate {
        self.end
    }
    pub fn lines(&self) -> &[ContractLine] {
        &self.lines
    }
    pub fn line(&self, id: &str) -> Option<&ContractLine> {
        self.lines.iter().find(|l| l.id == id)
    }
    /// Term length in days, inclusive of the start and end dates.
    pub fn term_days(&self) -> i64 {
        (self.end - self.start).num_days() + 1
    }
    /// Total fixed consideration: the sum of fixed-fee lines. Usage and commit lines are
    /// variable and are not counted toward the credit check.
    pub fn fixed_value(&self) -> Money {
        self.lines.iter().filter(|l| l.kind.is_fixed_fee()).map(|l| l.amount).sum()
    }
}

impl Contract<Draft> {
    pub fn draft(
        id: impl Into<String>,
        customer: impl Into<String>,
        signed: NaiveDate,
        start: NaiveDate,
        end: NaiveDate,
        lines: Vec<ContractLine>,
    ) -> Contract<Draft> {
        Contract {
            id: id.into(),
            customer: customer.into(),
            signed,
            start,
            end,
            lines,
            _state: PhantomData,
        }
    }

    pub fn from_def(def: &ContractDef) -> Contract<Draft> {
        let lines = def
            .lines
            .iter()
            .map(|l| ContractLine {
                id: l.id.clone(),
                kind: l.kind,
                amount: l.amount.unwrap_or(Money::ZERO),
                billing: l.billing,
                metric: l.metric.clone(),
                pricing: l.pricing.clone(),
                expires: l.expires,
                ssp: l.ssp,
            })
            .collect();
        Contract::draft(&def.id, &def.customer, def.signed, def.start, def.end, lines)
    }

    /// The only way to get a `Contract<Active>`. On a failed check the draft comes back
    /// inside the `CreditHold` so the caller can keep it on hold.
    pub fn confirm(self, check: &CreditCheck) -> Result<Contract<Active>, CreditHold> {
        if check.passes() {
            Ok(Contract {
                id: self.id,
                customer: self.customer,
                signed: self.signed,
                start: self.start,
                end: self.end,
                lines: self.lines,
                _state: PhantomData,
            })
        } else {
            Err(CreditHold { exposure: check.exposure(), limit: check.limit, draft: Box::new(self) })
        }
    }
}

/// Inputs to the credit decision, built by the caller from the customer master and AR.
#[derive(Debug, Clone)]
pub struct CreditCheck {
    pub limit: Money,
    pub open_ar: Money,
    pub contract_value: Money,
    override_by: Option<String>,
}

impl CreditCheck {
    pub fn new(limit: Money, open_ar: Money, contract_value: Money) -> CreditCheck {
        CreditCheck { limit, open_ar, contract_value, override_by: None }
    }

    /// A named approver releases a credit hold.
    pub fn with_override(mut self, approved_by: impl Into<String>) -> CreditCheck {
        self.override_by = Some(approved_by.into());
        self
    }

    pub fn exposure(&self) -> Money {
        self.open_ar + self.contract_value
    }

    pub fn override_by(&self) -> Option<&str> {
        self.override_by.as_deref()
    }

    pub fn passes(&self) -> bool {
        self.override_by.is_some() || self.exposure() <= self.limit
    }
}

#[derive(Debug, Error)]
#[error("credit hold: exposure {exposure} exceeds limit {limit}")]
pub struct CreditHold {
    pub exposure: Money,
    pub limit: Money,
    pub draft: Box<Contract<Draft>>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn sub(amount: &str) -> ContractLine {
        ContractLine {
            id: "L1".into(),
            kind: LineKind::Subscription,
            amount: Money::parse(amount),
            billing: Some(Billing::AnnualInAdvance),
            metric: None,
            pricing: None,
            expires: None,
            ssp: None,
        }
    }

    fn draft(amount: &str) -> Contract<Draft> {
        Contract::draft("K1", "C1", d("2026-01-01"), d("2026-01-01"), d("2026-12-31"), vec![sub(amount)])
    }

    #[test]
    fn passes_at_exactly_the_limit() {
        let c = draft("20000.00");
        let ok = c.confirm(&CreditCheck::new(Money::parse("20000.00"), Money::ZERO, Money::parse("20000.00")));
        assert!(ok.is_ok());
    }

    #[test]
    fn open_ar_counts_toward_exposure() {
        let c = draft("10000.00");
        let held = c.confirm(&CreditCheck::new(Money::parse("20000.00"), Money::parse("10000.01"), Money::parse("10000.00")));
        let hold = held.unwrap_err();
        assert_eq!(hold.exposure, Money::parse("20000.01"));
        assert_eq!(hold.draft.id(), "K1");
    }

    #[test]
    fn override_releases_a_hold() {
        let c = draft("25000.00");
        let check = CreditCheck::new(Money::parse("20000.00"), Money::ZERO, Money::parse("25000.00")).with_override("CFO");
        assert!(c.confirm(&check).is_ok());
    }

    #[test]
    fn term_days_are_inclusive() {
        assert_eq!(draft("1.00").term_days(), 365);
    }
}
