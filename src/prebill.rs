//! Pre-bill review (DESIGN section 17): usage invoices start as drafts, automated checks run, clean
//! drafts are issued and flagged ones wait for a person.
//!
//! Control C-48: receivables accept only a `ReviewedInvoice`. A `DraftInvoice` becomes one by passing
//! every check or by a release with a name and a reason, and a hard stop can't be released (see
//! tests/compile_fail/post_draft_invoice.rs).

use crate::ai::{PolicyChange, change_log_problems, sha256_hex};
use crate::billing::{Invoice, PaymentTerms};
use crate::money::Money;
use crate::scenario::Pricing;
use chrono::NaiveDate;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use serde::Deserialize;
use std::path::Path;

/// Thresholds, change-managed like the AI policy.
#[derive(Debug, Clone, Deserialize)]
pub struct PrebillPolicy {
    /// Usage above this many times the trailing average is a spike.
    pub spike_multiple: Decimal,
    pub spike_trailing_periods: usize,
    pub spike_min_prior_periods: usize,
    /// Charges further than this from the prior invoice are out of band.
    pub band_pct: Decimal,
    /// Most billing units that rounding may add or drop on one invoice (C-47).
    pub residual_tolerance_units: Decimal,
    pub policy_version: String,
    #[serde(default)]
    pub change_log: Vec<PolicyChange>,
}

impl PrebillPolicy {
    /// The values in DESIGN 17.3, used when no policy file is supplied.
    pub fn builtin_default() -> PrebillPolicy {
        PrebillPolicy {
            spike_multiple: dec!(3),
            spike_trailing_periods: 3,
            spike_min_prior_periods: 2,
            band_pct: dec!(50),
            residual_tolerance_units: dec!(1),
            policy_version: "builtin-default".into(),
            change_log: vec![],
        }
    }

    pub fn load(path: &Path) -> Result<(PrebillPolicy, String), String> {
        let bytes = std::fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        let policy = serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok((policy, sha256_hex(&bytes)))
    }

    pub fn problems(&self) -> Vec<String> {
        change_log_problems(&self.change_log)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Check {
    Rate,
    Duplicate,
    Spike,
    Band,
    Quiet,
    Incomplete,
    Balance,
}

impl Check {
    pub fn name(self) -> &'static str {
        match self {
            Check::Rate => "rate check",
            Check::Duplicate => "duplicate",
            Check::Spike => "usage spike",
            Check::Band => "out of band",
            Check::Quiet => "went quiet",
            Check::Incomplete => "incomplete usage",
            Check::Balance => "credit balance",
        }
    }

    /// A hard stop is wrong on its face: it can be corrected or voided, never released.
    pub fn hard_stop(self) -> bool {
        matches!(self, Check::Rate | Check::Duplicate)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub check: Check,
    pub detail: String,
}

/// What the checks look at for one draft.
#[derive(Debug, Clone)]
pub struct Facts<'a> {
    pub billed_at: &'a Pricing,
    pub in_force: Option<&'a Pricing>,
    pub duplicate: bool,
    /// The month-end invoice. A mid-month cut gets only the hard-stop checks, because the rest
    /// compare whole months.
    pub month_end: bool,
    /// Month totals for the line: quantity and charges before credits.
    pub quantity: u64,
    pub charges: Money,
    /// The same for earlier months, oldest first.
    pub prior: Vec<(u64, Money)>,
    pub incomplete: Vec<String>,
    /// Paid credits left before this draft drew on them, and this draft's own charges.
    pub paid_credits: Money,
    pub all_credits: Money,
    pub draft_charges: Money,
}

pub fn price_text(p: &Pricing) -> String {
    match p {
        Pricing::Flat { unit_price } => format!("{unit_price} a unit"),
        Pricing::PeakDay { unit_price } => format!("{unit_price} a unit on the peak day"),
        Pricing::DailyAverage { unit_price } => format!("{unit_price} a unit on the daily average"),
        Pricing::Tiered { tiers } => format!("tiers {}", tiers.iter().map(|t| t.unit_price.to_string()).collect::<Vec<_>>().join("/")),
    }
}

pub fn run_checks(policy: &PrebillPolicy, f: &Facts) -> Vec<Hit> {
    let mut hits = vec![];
    let mut hit = |check, detail: String| hits.push(Hit { check, detail });
    if let Some(p) = f.in_force.filter(|p| *p != f.billed_at) {
        hit(Check::Rate, format!("billed at {}; the contract says {}", price_text(f.billed_at), price_text(p)));
    }
    if f.duplicate {
        hit(Check::Duplicate, "this contract, line and period already has an invoice or a draft".into());
    }
    if !f.month_end {
        return hits;
    }
    let recent = &f.prior[f.prior.len().saturating_sub(policy.spike_trailing_periods)..];
    if recent.len() >= policy.spike_min_prior_periods.max(1) {
        let avg = recent.iter().map(|p| Decimal::from(p.0)).sum::<Decimal>() / Decimal::from(recent.len() as u64);
        if avg > Decimal::ZERO && Decimal::from(f.quantity) > policy.spike_multiple * avg {
            let times = (Decimal::from(f.quantity) / avg).round_dp(1);
            hit(Check::Spike, format!("usage {} is {times}x the {}-period average of {}", f.quantity, recent.len(), avg.round_dp(0)));
        }
    }
    if let Some((last_qty, last)) = f.prior.last() {
        if *last > Money::ZERO {
            let change = ((f.charges - *last).0 / last.0 * Decimal::from(100)).round_dp(1);
            if change.abs() > policy.band_pct {
                hit(Check::Band, format!("charges {} are {change:+}% against {last} last time", f.charges));
            }
        }
        if f.quantity == 0 && *last_qty > 0 {
            hit(Check::Quiet, format!("no usage this period, {last_qty} last period"));
        }
    }
    if !f.incomplete.is_empty() {
        hit(Check::Incomplete, f.incomplete.join("; "));
    }
    if f.paid_credits > Money::ZERO && f.draft_charges > f.all_credits {
        hit(Check::Balance, format!("charges {} are more than the {} of credits left", f.draft_charges, f.all_credits));
    }
    hits
}

/// A usage invoice that has been built and checked but not sent.
#[derive(Debug, Clone)]
pub struct DraftInvoice {
    invoice: Invoice,
    hits: Vec<Hit>,
}

/// An invoice cleared to post to receivables.
#[derive(Debug, Clone)]
pub struct ReviewedInvoice {
    invoice: Invoice,
}

impl DraftInvoice {
    pub fn new(invoice: Invoice, hits: Vec<Hit>) -> DraftInvoice {
        DraftInvoice { invoice, hits }
    }

    pub fn invoice(&self) -> &Invoice {
        &self.invoice
    }

    pub fn hits(&self) -> &[Hit] {
        &self.hits
    }

    pub fn hard_stop(&self) -> bool {
        self.hits.iter().any(|h| h.check.hard_stop())
    }

    /// No check found anything: cleared without a person.
    pub fn pass(self) -> Result<ReviewedInvoice, Box<DraftInvoice>> {
        if self.hits.is_empty() { Ok(ReviewedInvoice { invoice: self.invoice }) } else { Err(Box::new(self)) }
    }

    /// A person clears a flagged draft. It is dated, and its terms run from, the release date.
    pub fn release(mut self, by: &str, reason: &str, on: NaiveDate, terms: PaymentTerms) -> Result<ReviewedInvoice, (Box<DraftInvoice>, String)> {
        if self.hard_stop() {
            let what: Vec<_> = self.hits.iter().filter(|h| h.check.hard_stop()).map(|h| format!("{}: {}", h.check.name(), h.detail)).collect();
            return Err((Box::new(self), format!("hard stop, correct it instead ({})", what.join("; "))));
        }
        if by.trim().is_empty() || reason.trim().is_empty() {
            return Err((Box::new(self), "a release needs a name and a reason".into()));
        }
        self.invoice.redate(on, terms);
        Ok(ReviewedInvoice { invoice: self.invoice })
    }
}

impl ReviewedInvoice {
    /// Scheduled invoices, and usage invoices when the scenario does not use pre-bill review.
    pub(crate) fn outside_review(invoice: Invoice) -> ReviewedInvoice {
        ReviewedInvoice { invoice }
    }

    pub fn invoice(&self) -> &Invoice {
        &self.invoice
    }

    pub fn into_invoice(self) -> Invoice {
        self.invoice
    }
}

/// One draft's trip through the review.
#[derive(Debug, Clone)]
pub struct ReviewRow {
    pub id: String,
    pub contract: String,
    pub line: String,
    pub customer: String,
    pub period: String,
    pub drafted_on: NaiveDate,
    /// Amount when first drafted, and now (or when it was resolved).
    pub first_amount: Money,
    pub amount: Money,
    /// Month charges before credits, and the same for the month before.
    pub charges: Money,
    pub prior: Option<Money>,
    /// What the checks found when it was first drafted.
    pub first_hits: Vec<Hit>,
    /// What still stands in the way.
    pub hits: Vec<Hit>,
    /// in review, issued clean, released, corrected, voided
    pub status: &'static str,
    pub by: String,
    pub reason: String,
    pub root_cause: String,
    pub resolved_on: Option<NaiveDate>,
}

impl ReviewRow {
    pub fn flagged(&self) -> bool {
        !self.first_hits.is_empty()
    }

    pub fn days_held(&self, as_of: NaiveDate) -> i64 {
        (self.resolved_on.unwrap_or(as_of) - self.drafted_on).num_days()
    }

    pub fn hard_stop(&self) -> bool {
        self.hits.iter().any(|h| h.check.hard_stop())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(p: Decimal) -> Pricing {
        Pricing::Flat { unit_price: p }
    }

    fn facts<'a>(at: &'a Pricing, force: &'a Pricing, qty: u64, charges: &str, prior: &[(u64, &str)]) -> Facts<'a> {
        let c = Money::parse(charges);
        Facts {
            billed_at: at,
            in_force: Some(force),
            duplicate: false,
            month_end: true,
            quantity: qty,
            charges: c,
            prior: prior.iter().map(|(q, m)| (*q, Money::parse(m))).collect(),
            incomplete: vec![],
            paid_credits: Money::ZERO,
            all_credits: Money::ZERO,
            draft_charges: c,
        }
    }

    fn names(f: &Facts) -> Vec<Check> {
        run_checks(&PrebillPolicy::builtin_default(), f).into_iter().map(|h| h.check).collect()
    }

    #[test]
    fn a_steady_month_is_clean() {
        let p = flat(dec!(0.01));
        assert!(names(&facts(&p, &p, 110, "1.10", &[(100, "1.00"), (100, "1.00")])).is_empty());
        // exactly 50% is inside the band, exactly 3x is not a spike
        assert!(names(&facts(&p, &p, 150, "1.50", &[(100, "1.00")])).is_empty());
        assert_eq!(names(&facts(&p, &p, 300, "3.00", &[(100, "1.00"), (100, "1.00")])), [Check::Band]);
    }

    #[test]
    fn each_check_fires_on_its_own_problem() {
        let (p, q) = (flat(dec!(0.01)), flat(dec!(0.02)));
        assert_eq!(names(&facts(&q, &p, 100, "2.00", &[])), [Check::Rate]);
        assert_eq!(names(&facts(&p, &p, 400, "4.00", &[(900, "3.90"), (100, "3.90"), (100, "3.90"), (100, "3.90")])), [Check::Spike], "only the last three periods count");
        assert_eq!(names(&facts(&p, &p, 400, "1.00", &[(100, "1.00")])), [], "one prior period is not enough for a spike");
        assert_eq!(names(&facts(&p, &p, 0, "0.00", &[(100, "1.00")])), [Check::Band, Check::Quiet]);
        let mut f = facts(&p, &p, 100, "1.00", &[]);
        (f.paid_credits, f.all_credits) = (Money::parse("0.60"), Money::parse("0.60"));
        assert_eq!(names(&f), [Check::Balance]);
        let mut f = facts(&p, &p, 100, "1.00", &[]);
        (f.duplicate, f.incomplete) = (true, vec!["4 readings held".into()]);
        assert_eq!(names(&f), [Check::Duplicate, Check::Incomplete]);
        f.month_end = false;
        assert_eq!(names(&f), [Check::Duplicate]);
    }
}
