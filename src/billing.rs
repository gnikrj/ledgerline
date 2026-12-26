//! Billing: schedules, invoices, and the receivables register.
//!
//! Control C-02: an `Invoice` can only be built by `Invoice::issue` from a `BillingSource`,
//! which is either a `ScheduleLine` (produced from an Active contract) or a
//! `ClosedUsagePeriod`. Invoice fields are private.

use crate::capability::{Capability, Live};
use crate::contract::{Active, Contract};
use crate::ledger::Account;
use crate::money::Money;
use crate::prebill::ReviewedInvoice;
use crate::scenario::{Billing, LineKind, Pricing};
use crate::usage::ClosedUsagePeriod;
use chrono::{Datelike, Duration, Months, NaiveDate};
use thiserror::Error;

/// Payment terms: "net N" (or "due on receipt", which is net 0).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaymentTerms {
    pub net_days: i64,
}

impl PaymentTerms {
    pub fn net(days: i64) -> PaymentTerms {
        PaymentTerms { net_days: days }
    }

    pub fn parse(s: &str) -> Option<PaymentTerms> {
        let t = s.trim().to_ascii_lowercase();
        if t == "due on receipt" {
            return Some(PaymentTerms::net(0));
        }
        let n = t.strip_prefix("net")?.trim();
        n.parse::<i64>().ok().filter(|d| *d >= 0).map(PaymentTerms::net)
    }

    pub fn due(self, invoice_date: NaiveDate) -> NaiveDate {
        invoice_date + Duration::days(self.net_days)
    }
}

pub fn add_months(d: NaiveDate, n: u32) -> NaiveDate {
    d.checked_add_months(Months::new(n)).unwrap_or(d)
}

/// The revenue stream an invoice line belongs to (used for credit memos).
pub fn stream_for(kind: LineKind) -> Account {
    match kind {
        LineKind::Subscription => Account::SubscriptionRevenue,
        LineKind::Usage | LineKind::Commit | LineKind::PrepaidCredits | LineKind::PromoCredits => Account::UsageRevenue,
        LineKind::Services => Account::ServicesRevenue,
        LineKind::DataLicense => Account::DataLicenseRevenue,
        LineKind::DataAccess => Account::DataAccessRevenue,
    }
}

/// One scheduled invoice. Only `schedule`, `delivery_invoice` and `modification_invoice`
/// create these, and each requires an Active contract.
#[derive(Debug, Clone)]
pub struct ScheduleLine {
    id: String,
    contract: String,
    line: String,
    kind: LineKind,
    date: NaiveDate,
    amount: Money,
}

impl ScheduleLine {
    pub fn id(&self) -> &str {
        &self.id
    }
    pub fn contract(&self) -> &str {
        &self.contract
    }
    pub fn line(&self) -> &str {
        &self.line
    }
    pub fn kind(&self) -> LineKind {
        self.kind
    }
    pub fn date(&self) -> NaiveDate {
        self.date
    }
    pub fn amount(&self) -> Money {
        self.amount
    }
    pub(crate) fn add_amount(&mut self, delta: Money) {
        self.amount += delta;
    }
}

fn ym(d: NaiveDate) -> String {
    format!("{:04}-{:02}", d.year(), d.month())
}

/// Split `total` into `n` installments rounded to cents; the last one absorbs the remainder.
pub fn split_evenly(total: Money, n: usize) -> Vec<Money> {
    if n == 0 {
        return vec![];
    }
    let each = total.times(rust_decimal::Decimal::ONE / rust_decimal::Decimal::from(n as u64)).round_cents();
    let mut out = vec![each; n];
    out[n - 1] = total - each.times(rust_decimal::Decimal::from((n - 1) as u64));
    out
}

/// Advance billing months per invoice for a cadence (None = whole term in one invoice).
fn cadence_months(b: Billing) -> Option<u32> {
    match b {
        Billing::AnnualInAdvance => Some(12),
        Billing::SemiannualInAdvance => Some(6),
        Billing::QuarterlyInAdvance => Some(3),
        Billing::MonthlyInAdvance | Billing::MonthlyInArrears => Some(1),
        Billing::MultiYearUpfront => None,
    }
}

/// Start dates of each service period for a cadence, counted from the contract start.
fn period_starts(start: NaiveDate, end: NaiveDate, step: Option<u32>) -> Vec<NaiveDate> {
    let Some(step) = step else { return vec![start] };
    let mut v = Vec::new();
    let mut i = 0;
    loop {
        let s = add_months(start, i * step);
        if s > end {
            break;
        }
        v.push(s);
        i += 1;
    }
    v
}

/// The invoice schedule for every advance-billed line of an Active contract.
/// Usage and commit lines are billed from closed usage periods; data licenses on delivery.
pub fn schedule(contract: &Contract<Active>) -> Vec<ScheduleLine> {
    let mut out = Vec::new();
    for l in contract.lines() {
        let mk = |id: String, date: NaiveDate, amount: Money| ScheduleLine {
            id,
            contract: contract.id().to_string(),
            line: l.id.clone(),
            kind: l.kind,
            date,
            amount,
        };
        let base = |date: NaiveDate| format!("{}-{}-{}", contract.id(), l.id, ym(date));
        match l.kind {
            LineKind::Subscription | LineKind::DataAccess => {
                let billing = l.billing.unwrap_or(Billing::AnnualInAdvance);
                let starts = period_starts(contract.start(), contract.end(), cadence_months(billing));
                for (s, amt) in starts.iter().zip(split_evenly(l.amount, starts.len())) {
                    out.push(mk(base(*s), *s, amt));
                }
            }
            LineKind::Services | LineKind::PrepaidCredits => {
                out.push(mk(base(contract.start()), contract.start(), l.amount));
            }
            // trial credits are never invoiced (section 14.3)
            LineKind::Usage | LineKind::Commit | LineKind::DataLicense | LineKind::PromoCredits => {}
        }
    }
    out
}

/// The invoice for a data license, raised when the data is delivered.
pub fn delivery_invoice(contract: &Contract<Active>, line_id: &str, date: NaiveDate) -> Option<ScheduleLine> {
    let l = contract.line(line_id).filter(|l| l.kind == LineKind::DataLicense)?;
    Some(ScheduleLine {
        id: format!("{}-{}-{}", contract.id(), l.id, ym(date)),
        contract: contract.id().to_string(),
        line: l.id.clone(),
        kind: l.kind,
        date,
        amount: l.amount,
    })
}

/// The one-off invoice for the prorated delta of an upgrade or downgrade.
pub fn modification_invoice(
    contract: &Contract<Active>,
    line_id: &str,
    effective: NaiveDate,
    amount: Money,
) -> Option<ScheduleLine> {
    let l = contract.line(line_id)?;
    Some(ScheduleLine {
        id: format!("{}-{}-MOD-{}", contract.id(), l.id, effective),
        contract: contract.id().to_string(),
        line: l.id.clone(),
        kind: l.kind,
        date: effective,
        amount,
    })
}

/// The invoice for prepaid credits bought on top of a contract's credit line.
pub fn top_up_invoice(contract: &Contract<Active>, line_id: &str, date: NaiveDate, amount: Money) -> Option<ScheduleLine> {
    let l = contract.line(line_id).filter(|l| l.kind == LineKind::PrepaidCredits)?;
    Some(ScheduleLine {
        id: format!("{}-{}-TOPUP-{}", contract.id(), l.id, date),
        contract: contract.id().to_string(),
        line: l.id.clone(),
        kind: l.kind,
        date,
        amount,
    })
}

/// How a closed usage period is rated into an invoice line.
#[derive(Debug, Clone)]
pub struct UsageTerms<'a> {
    /// Only a live capability can be rated (C-46).
    pub capability: &'a Capability<Live>,
    pub line_id: &'a str,
    pub kind: LineKind,
    pub metric: &'a str,
    pub pricing: &'a Pricing,
    /// Prorated monthly minimum for commit lines.
    pub commit_minimum: Option<Money>,
    /// Prepaid credits available to draw down (usage lines only).
    pub credit_available: Money,
}

#[derive(Debug, Clone)]
pub struct IssueContext<'a> {
    pub customer: &'a str,
    pub terms: PaymentTerms,
    pub date: NaiveDate,
    pub usage: Option<UsageTerms<'a>>,
}

/// Where an invoice may come from. There is no other way to make an `Invoice`.
#[derive(Debug)]
pub enum BillingSource {
    Scheduled(ScheduleLine),
    Usage(ClosedUsagePeriod),
}

#[derive(Debug, Error)]
pub enum BillingError {
    #[error("a usage invoice needs usage terms")]
    MissingUsageTerms,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Basis {
    /// Billed before the service is delivered: Dr AR, Cr DeferredRevenue.
    Advance,
    /// Billed after delivery: Dr AR, Cr UnbilledReceivable.
    Arrears,
}

#[derive(Debug, Clone)]
pub struct Invoice {
    id: String,
    contract: String,
    line: String,
    customer: String,
    date: NaiveDate,
    due: NaiveDate,
    scheduled_for: NaiveDate,
    amount: Money,
    stream: Account,
    basis: Basis,
    source: &'static str,
    usage_rated: Option<Money>,
    credit_applied: Money,
    gross: Money,
}

impl Invoice {
    pub fn issue(source: BillingSource, ctx: &IssueContext) -> Result<Invoice, BillingError> {
        match source {
            BillingSource::Scheduled(s) => Ok(Invoice {
                id: s.id,
                contract: s.contract,
                line: s.line,
                customer: ctx.customer.to_string(),
                date: ctx.date,
                due: ctx.terms.due(ctx.date),
                scheduled_for: s.date,
                amount: s.amount,
                stream: stream_for(s.kind),
                basis: Basis::Advance,
                source: "schedule",
                usage_rated: None,
                credit_applied: Money::ZERO,
                gross: s.amount,
            }),
            BillingSource::Usage(closed) => {
                let u = ctx.usage.as_ref().ok_or(BillingError::MissingUsageTerms)?;
                let rated = u.capability.rate(&closed, u.metric, u.pricing).amount;
                let gross = match u.commit_minimum {
                    Some(min) => rated.max(min),
                    None => rated,
                };
                let credit = if u.kind == LineKind::Usage { u.credit_available.min(gross) } else { Money::ZERO };
                let period_end = crate::usage::period_bounds(closed.period()).map(|b| b.1).unwrap_or(ctx.date);
                Ok(Invoice {
                    id: match closed.segment() {
                        Some(n) => format!("{}-{}-{}-S{n}", closed.contract(), u.line_id, closed.period()),
                        None => format!("{}-{}-{}", closed.contract(), u.line_id, closed.period()),
                    },
                    contract: closed.contract().to_string(),
                    line: u.line_id.to_string(),
                    customer: ctx.customer.to_string(),
                    date: ctx.date,
                    due: ctx.terms.due(ctx.date),
                    scheduled_for: period_end,
                    amount: gross - credit,
                    stream: Account::UsageRevenue,
                    basis: Basis::Arrears,
                    source: "usage",
                    usage_rated: Some(rated),
                    credit_applied: credit,
                    gross,
                })
            }
        }
    }

    /// A draft released later is dated, and falls due, from its release (section 17.2).
    pub(crate) fn redate(&mut self, on: NaiveDate, terms: PaymentTerms) {
        self.date = on;
        self.due = terms.due(on);
    }

    pub fn id(&self) -> &str {
        &self.id
    }
    pub fn contract(&self) -> &str {
        &self.contract
    }
    pub fn line(&self) -> &str {
        &self.line
    }
    pub fn customer(&self) -> &str {
        &self.customer
    }
    pub fn date(&self) -> NaiveDate {
        self.date
    }
    pub fn due(&self) -> NaiveDate {
        self.due
    }
    /// The date billing was triggered (schedule date or period end); invoice date minus this is billing lag.
    pub fn scheduled_for(&self) -> NaiveDate {
        self.scheduled_for
    }
    /// Amount billed to the customer (after any prepaid credit drawdown).
    pub fn amount(&self) -> Money {
        self.amount
    }
    pub fn stream(&self) -> Account {
        self.stream
    }
    pub fn basis(&self) -> Basis {
        self.basis
    }
    pub fn source(&self) -> &'static str {
        self.source
    }
    pub fn usage_rated(&self) -> Option<Money> {
        self.usage_rated
    }
    pub fn credit_applied(&self) -> Money {
        self.credit_applied
    }
    /// Earned amount before prepaid credits: `amount + credit_applied`.
    pub fn gross(&self) -> Money {
        self.gross
    }
}

/// One invoice's position in the receivables subledger.
#[derive(Debug, Clone)]
pub struct ArItem {
    pub invoice: Invoice,
    /// Still in AccountsReceivable.
    pub open: Money,
    /// Short-paid amount sitting in DeductionsReceivable.
    pub deduction: Money,
    pub deduction_reason: Option<String>,
    pub dispute_since: Option<NaiveDate>,
    pub dispute_reason: Option<String>,
    pub first_payment: Option<NaiveDate>,
    pub credited: Money,
    pub written_off: Money,
}

impl ArItem {
    pub fn outstanding(&self) -> Money {
        self.open + self.deduction
    }
}

#[derive(Debug, Default, Clone)]
pub struct Receivables {
    items: Vec<ArItem>,
}

impl Receivables {
    /// Only a reviewed invoice can become a receivable (C-48).
    pub fn add(&mut self, reviewed: ReviewedInvoice) {
        let invoice = reviewed.into_invoice();
        let open = invoice.amount();
        self.items.push(ArItem {
            invoice,
            open,
            deduction: Money::ZERO,
            deduction_reason: None,
            dispute_since: None,
            dispute_reason: None,
            first_payment: None,
            credited: Money::ZERO,
            written_off: Money::ZERO,
        });
    }

    pub fn items(&self) -> &[ArItem] {
        &self.items
    }

    pub fn get(&self, id: &str) -> Option<&ArItem> {
        self.items.iter().find(|i| i.invoice.id() == id)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut ArItem> {
        self.items.iter_mut().find(|i| i.invoice.id() == id)
    }

    /// Open AR plus deductions still owed by a customer (used by the credit check).
    pub fn customer_exposure(&self, customer: &str) -> Money {
        self.items.iter().filter(|i| i.invoice.customer() == customer).map(|i| i.outstanding()).sum()
    }

    pub fn total_open(&self) -> Money {
        self.items.iter().map(|i| i.open).sum()
    }

    pub fn total_deductions(&self) -> Money {
        self.items.iter().map(|i| i.deduction).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::{Contract, ContractLine, CreditCheck};

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn active(line: ContractLine, start: &str, end: &str) -> Contract<Active> {
        Contract::draft("K1", "C1", d(start), d(start), d(end), vec![line])
            .confirm(&CreditCheck::new(Money::parse("1000000"), Money::ZERO, Money::ZERO))
            .unwrap()
    }

    fn sub(amount: &str, b: Billing) -> ContractLine {
        ContractLine {
            id: "L1".into(),
            kind: LineKind::Subscription,
            amount: Money::parse(amount),
            billing: Some(b),
            metric: None,
            pricing: None,
            expires: None,
            ssp: None,
        }
    }

    #[test]
    fn terms_parse_net_days() {
        assert_eq!(PaymentTerms::parse("net 30"), Some(PaymentTerms::net(30)));
        assert_eq!(PaymentTerms::parse("Net 45"), Some(PaymentTerms::net(45)));
        assert_eq!(PaymentTerms::parse("due on receipt"), Some(PaymentTerms::net(0)));
        assert_eq!(PaymentTerms::parse("whenever"), None);
        assert_eq!(PaymentTerms::net(30).due(d("2026-01-15")), d("2026-02-14"));
    }

    #[test]
    fn monthly_schedule_uses_service_month_ids_and_absorbs_rounding() {
        let k = active(sub("100.00", Billing::MonthlyInAdvance), "2026-01-01", "2026-03-31");
        let s = schedule(&k);
        let ids: Vec<_> = s.iter().map(|x| x.id()).collect();
        assert_eq!(ids, ["K1-L1-2026-01", "K1-L1-2026-02", "K1-L1-2026-03"]);
        let amts: Vec<_> = s.iter().map(|x| x.amount()).collect();
        assert_eq!(amts, [Money::parse("33.33"), Money::parse("33.33"), Money::parse("33.34")]);
    }

    #[test]
    fn annual_is_one_invoice_on_the_start_date() {
        let k = active(sub("120000.00", Billing::AnnualInAdvance), "2026-01-15", "2027-01-14");
        let s = schedule(&k);
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].id(), "K1-L1-2026-01");
        assert_eq!(s[0].date(), d("2026-01-15"));
    }

    #[test]
    fn quarterly_and_multi_year_cadences() {
        let k = active(sub("1200.00", Billing::QuarterlyInAdvance), "2026-01-01", "2026-12-31");
        assert_eq!(schedule(&k).len(), 4);
        let k = active(sub("3600.00", Billing::MultiYearUpfront), "2026-01-01", "2028-12-31");
        let s = schedule(&k);
        assert_eq!((s.len(), s[0].amount()), (1, Money::parse("3600.00")));
    }

    #[test]
    fn invoice_from_schedule_sets_due_date() {
        let k = active(sub("120000.00", Billing::AnnualInAdvance), "2026-01-15", "2027-01-14");
        let line = schedule(&k).remove(0);
        let ctx = IssueContext { customer: "C1", terms: PaymentTerms::net(30), date: d("2026-01-15"), usage: None };
        let inv = Invoice::issue(BillingSource::Scheduled(line), &ctx).unwrap();
        assert_eq!(inv.due(), d("2026-02-14"));
        assert_eq!(inv.basis(), Basis::Advance);
    }
}
