//! SOX controls: the RCM loader, the automated control tests run against every scenario, and
//! the evaluation of each scenario's `expected` checks.
//!
//! A control row is `Pass` when the control worked, including when it correctly caught bad
//! input (that is counted as an exception caught). It is `Exception` only when the engine let
//! something bad through, and that fails the run.

use crate::collections;
use crate::engine::{self, Pool, Run};
use rust_decimal::Decimal;
use crate::ledger::{Account, Side};
use crate::metering::{HoldReason, ReadState};
use crate::money::Money;
use crate::report;
use crate::quality;
use crate::scenario::{Expected, Granularity, RootCause, Scenario};
use crate::usage;
use serde::Deserialize;
use std::collections::{BTreeMap, HashSet};
use std::path::Path;

#[derive(Debug, Clone, Deserialize)]
pub struct ControlDef {
    pub control_id: String,
    pub process: String,
    pub risk: String,
    pub assertion: String,
    pub control: String,
    pub nature: String,
    pub frequency: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub test: String,
}

/// Load controls/rcm.csv.
pub fn load_rcm(path: &Path) -> Result<Vec<ControlDef>, String> {
    let mut rdr = csv::Reader::from_path(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    rdr.deserialize().collect::<Result<Vec<ControlDef>, _>>().map_err(|e| format!("{}: {e}", path.display()))
}

/// Short names, used when no RCM file is available.
pub fn control_name(id: &str) -> &'static str {
    match id {
        "C-01" => "Credit check before activation",
        "C-02" => "Invoices only from schedule or closed usage",
        "C-03" => "Every journal entry balances",
        "C-04" => "Usage deduplicated by event_id",
        "C-05" => "Bank lines deduplicated; payment applied once",
        "C-06" => "Usage rating recomputed",
        "C-07" => "Usage cutoff",
        "C-08" => "Roll-forwards tie to the GL",
        "C-09" => "Write-off segregation of duties",
        "C-10" => "Report completeness and accuracy (IPE)",
        "C-11" => "Ratable schedules sum to contract value",
        "C-12" => "Trial balance ties at period end",
        "C-13" => "AI auto-apply gate",
        "C-14" => "AI audit trail",
        "C-15" => "AI policy change management",
        "C-16" => "AI accuracy monitoring",
        "C-17" => "AI policy segregation of duties",
        "C-37" => "Threshold invoicing completeness",
        "C-38" => "Marketplace disbursement reconciliation",
        "C-39" => "Trial credits: no invoice, revenue or breakage",
        "C-40" => "Card dunning within the grace period",
        "C-41" => "Plan changes are prospective",
        "C-42" => "Metering completeness, product to invoice",
        "C-43" => "Unbillable usage held, never dropped",
        "C-44" => "Daily meters never go quiet unnoticed",
        "C-45" => "Marketplace metering records accepted",
        "C-46" => "Launch readiness before anything new bills",
        "C-47" => "Unit conversion and rounding",
        "C-48" => "Pre-bill review of usage invoices",
        "C-49" => "Billing accuracy monitoring",
        _ => "Control",
    }
}

#[derive(Debug, Clone)]
pub struct ControlResult {
    pub control_id: &'static str,
    pub scenario: String,
    pub population: usize,
    /// Potential defects the control caught (or, for tie-out controls, the number of differences found).
    pub caught: usize,
    /// Cases where a defect got through. Any entry here makes the result `Exception`.
    pub failures: Vec<String>,
    pub evidence_file: &'static str,
    pub note: String,
}

impl ControlResult {
    pub fn passed(&self) -> bool {
        self.failures.is_empty()
    }
    pub fn result(&self) -> &'static str {
        if self.passed() { "Pass" } else { "Exception" }
    }
    pub fn exceptions(&self) -> usize {
        self.caught + self.failures.len()
    }
}

fn mk(
    id: &'static str,
    run: &Run,
    population: usize,
    caught: usize,
    failures: Vec<String>,
    evidence_file: &'static str,
    note: impl Into<String>,
) -> ControlResult {
    let mut note: String = note.into();
    if !failures.is_empty() {
        note = format!("FAILED: {}", failures.join("; "));
    }
    ControlResult { control_id: id, scenario: run.id.clone(), population, caught, failures, evidence_file, note }
}

/// Run every control against a finished scenario.
pub fn evaluate(run: &Run) -> Vec<ControlResult> {
    vec![
        c01(run),
        c02(run),
        c03(run),
        c04(run),
        c05(run),
        c06(run),
        c07(run),
        c08(run),
        c09(run),
        c10(run),
        c11(run),
        c12(run),
        c13(run),
        c14(run),
        c15(run),
        c16(run),
        c17(run),
        c37(run),
        c38(run),
        c39(run),
        c40(run),
        c41(run),
        c42(run),
        c43(run),
        c44(run),
        c45(run),
        c46(run),
        c47(run),
        c48(run),
        c49(run),
    ]
}

fn c01(run: &Run) -> ControlResult {
    let held = run.exceptions_for("C-01");
    let mut f = vec![];
    for d in &run.credit_decisions {
        if !d.held && d.override_by.is_none() && d.exposure > d.limit {
            f.push(format!("{} went active with exposure {} over limit {}", d.contract, d.exposure, d.limit));
        }
    }
    let note = if held > 0 {
        format!("{held} contract(s) held for credit; events skipped and logged until a credit_approve")
    } else {
        "all contracts were within credit limit at signature".into()
    };
    mk("C-01", run, run.credit_decisions.len(), held, f, "exceptions.csv", note)
}

fn c02(run: &Run) -> ControlResult {
    let mut f = vec![];
    for i in run.ar.items() {
        let inv = &i.invoice;
        match inv.source() {
            "schedule" => {}
            "usage" if run.usage_facts.iter().any(|u| u.invoice == inv.id()) => {}
            other => f.push(format!("invoice {} has no valid billing source ({other})", inv.id())),
        }
    }
    mk(
        "C-02",
        run,
        run.ar.items().len(),
        0,
        f,
        "invoices.csv",
        "every invoice traces to a schedule line or a closed usage period (also enforced by the compiler)",
    )
}

fn c03(run: &Run) -> ControlResult {
    let mut f = vec![];
    for p in run.ledger.entries() {
        let sum = |s: Side| -> Money { p.entry.lines().iter().filter(|l| l.side == s).map(|l| l.amount).sum() };
        if sum(Side::Debit) != sum(Side::Credit) {
            f.push(format!("entry {} does not balance", p.id));
        }
    }
    mk("C-03", run, run.ledger.entries().len(), 0, f, "journal.csv", "debits equal credits on every posted entry")
}

fn c04(run: &Run) -> ControlResult {
    let caught = run.exceptions_for("C-04");
    let mut seen = HashSet::new();
    let f: Vec<String> =
        run.usage_log.iter().filter(|u| !seen.insert(u.event_id.clone())).map(|u| format!("event_id {} metered twice", u.event_id)).collect();
    let note = if caught > 0 { format!("{caught} duplicate event_id(s) ignored") } else { "no duplicate event_ids".into() };
    mk("C-04", run, run.usage_events_seen, caught, f, "exceptions.csv", note)
}

fn c05(run: &Run) -> ControlResult {
    let caught = run.bank_duplicates.len();
    let mut f = vec![];
    let mut seen = HashSet::new();
    for (id, amt) in &run.bank_received {
        if !seen.insert(id.clone()) {
            f.push(format!("payment {id} received twice"));
        }
        let applied = run.applied_by_payment.get(id).copied().unwrap_or(Money::ZERO);
        if applied > *amt {
            f.push(format!("payment {id} applied {applied}, more than received {amt}"));
        }
    }
    let note = if caught > 0 { format!("{caught} duplicate bank line(s) rejected on payment_id") } else { "no duplicate bank lines".into() };
    mk("C-05", run, run.bank_received.len() + caught, caught, f, "exceptions.csv", note)
}

fn c06(run: &Run) -> ControlResult {
    let mut f = vec![];
    for u in &run.usage_facts {
        let rated = usage::rate_quantities(&u.pricing, u.quantity, u.peak_day, u.month_days);
        let gross = u.commit_minimum.map_or(rated, |m| rated.max(m));
        let expect = gross - u.credit_applied;
        if expect != u.invoice_amount {
            f.push(format!("invoice {} is {} but recompute gives {}", u.invoice, u.invoice_amount, expect));
        }
    }
    mk("C-06", run, run.usage_facts.len(), 0, f, "invoices.csv", "each usage and commit invoice recomputed from contract pricing")
}

fn c07(run: &Run) -> ControlResult {
    let caught = run.exceptions_for("C-07");
    let f: Vec<String> = run
        .usage_log
        .iter()
        .filter(|u| u.booked_into_closed_period)
        .map(|u| format!("usage {} booked into closed period {}", u.event_id, u.booked_period))
        .collect();
    let note = if caught > 0 { format!("{caught} late usage event(s) flagged and booked to the next open period") } else { "no usage arrived after its period closed".into() };
    mk("C-07", run, run.usage_log.len(), caught, f, "exceptions.csv", note)
}

fn c08(run: &Run) -> ControlResult {
    let mut f = vec![];
    let mut n = 0;
    for pool in Pool::ALL {
        for row in run.rollforward(pool) {
            n += 1;
            if !row.ties() {
                f.push(format!("{} roll-forward {}: subledger {} vs GL {}", pool.name(), row.label, row.end_subledger, row.end_gl));
            }
        }
    }
    mk("C-08", run, n, 0, f, "rollforward_deferred_revenue.csv", "beginning + additions - releases = ending, and ending = GL, for DeferredRevenue, UnbilledReceivable and AR")
}

fn c09(run: &Run) -> ControlResult {
    let caught = run.exceptions_for("C-09");
    let f: Vec<String> = run
        .writeoffs
        .iter()
        .filter(|w| w.applied && w.posted_by.eq_ignore_ascii_case(&w.approved_by))
        .map(|w| format!("write-off of {} posted and approved by {}", w.invoice, w.posted_by))
        .collect();
    let applied = run.writeoffs.iter().filter(|w| w.applied).count();
    let note = format!("{caught} same-person write-off(s) rejected; {applied} valid write-off(s) posted");
    mk("C-09", run, run.writeoffs.len(), caught, f, "exceptions.csv", note)
}

fn c10(run: &Run) -> ControlResult {
    let aging = collections::aging(&run.ar, run.as_of);
    let gl = |a| run.ledger.balance(a, run.as_of);
    let mut f = vec![];
    let mut tie = |name: &str, report: Money, ledger: Money| {
        if report != ledger {
            f.push(format!("{name}: report {report} vs GL {ledger}"));
        }
    };
    tie("aging total", collections::aging_total(&aging), gl(Account::AccountsReceivable));
    tie("deductions report", run.ar.total_deductions(), gl(Account::DeductionsReceivable));
    tie("unapplied cash report", run.unapplied.values().map(|u| u.remaining).sum(), gl(Account::UnappliedCash));
    let invoiced: Money = run.movements.iter().filter(|m| m.pool == Pool::Ar && m.kind == "invoiced").map(|m| m.amount).sum();
    tie("invoice register", run.ar.items().iter().map(|i| i.invoice.amount()).sum(), invoiced);
    mk("C-10", run, 4, 0, f, "aging.csv", "aging, deductions, unapplied cash and invoice register each agree to the GL")
}

fn c11(run: &Run) -> ControlResult {
    let mut f = vec![];
    let last_close = run.closed.iter().map(|p| p.end).max();
    let mut n = 0;
    for o in &run.obligations {
        n += 1;
        if o.posted > o.allocated {
            f.push(format!("{}-{} recognized {} of {}", o.contract, o.line, o.posted, o.allocated));
        }
        let complete = if o.is_ratable() { last_close.is_some_and(|c| c >= o.end) } else { o.is_satisfied() };
        if complete && o.posted != o.allocated {
            f.push(format!("{}-{} schedule sums to {} not {}", o.contract, o.line, o.posted, o.allocated));
        }
    }
    mk("C-11", run, n, 0, f, "obligations.csv", "cumulative method: schedules never exceed, and finish exactly at, the allocated price")
}

fn c12(run: &Run) -> ControlResult {
    let mut f = vec![];
    let ends = run.period_ends();
    for (label, end) in &ends {
        let tb = run.ledger.trial_balance(*end);
        if !tb.ties() {
            f.push(format!("{label}: debits {} vs credits {}", tb.total_debits(), tb.total_credits()));
        }
    }
    mk("C-12", run, ends.len(), 0, f, "trial_balance.csv", "total debits equal total credits at every period end")
}

fn ai_rows(run: &Run) -> usize {
    run.ai_log.len()
}

fn c13(run: &Run) -> ControlResult {
    let caught = run.ai_log.iter().filter(|r| r.gate == "review").count();
    let mut f = vec![];
    for r in run.ai_log.iter().filter(|r| r.gate == "auto") {
        if r.confidence < run.policy.min_confidence {
            f.push(format!("{} auto-applied at confidence {}", r.payment_id, r.confidence));
        }
        if r.amount > run.policy.max_auto_amount {
            f.push(format!("{} auto-applied at {} over the limit", r.payment_id, r.amount));
        }
        if !r.outcome.starts_with(&format!("auto-applied {}", r.amount)) {
            f.push(format!("{} auto-applied amount differs from the suggestion ({})", r.payment_id, r.outcome));
        }
    }
    mk("C-13", run, ai_rows(run), caught, f, "ai_log.csv", format!("{caught} suggestion(s) routed to human review; only in-policy suggestions auto-applied"))
}

fn c14(run: &Run) -> ControlResult {
    let f: Vec<String> = run
        .ai_log
        .iter()
        .filter(|r| r.model.is_empty() || r.prompt_version.is_empty() || r.rationale.is_empty() || r.outcome.is_empty())
        .map(|r| format!("log row for {} is missing model, prompt version, rationale or outcome", r.payment_id))
        .collect();
    mk("C-14", run, ai_rows(run), 0, f, "ai_log.csv", "every suggestion logged with model, prompt version, confidence, rationale, gate result and outcome")
}

fn c15(run: &Run) -> ControlResult {
    let mut f = run.policy.change_log_problems();
    if run.policy_hash.is_empty() {
        f.push("policy hash not recorded".into());
    }
    let note = format!("policy {} ({}); SHA-256 {}", run.policy.policy_version, run.policy_source, run.policy_hash);
    mk("C-15", run, run.policy.change_log.len(), 0, f, "EVIDENCE.md", note)
}

/// Ground truth for a suggestion: the scenario's own flag if present, otherwise whether the
/// suggested invoice belonged to the payer and the amount equalled the invoice total.
fn truth(run: &Run, r: &crate::ai::AiLogRow) -> bool {
    r.ground_truth.unwrap_or_else(|| {
        let payer = run.unapplied.get(&r.payment_id).map(|u| u.customer.as_str());
        run.ar.get(&r.invoice).is_some_and(|i| Some(i.invoice.customer()) == payer && i.invoice.amount() == r.amount)
    })
}

fn c16(run: &Run) -> ControlResult {
    let autos: Vec<_> = run.ai_log.iter().filter(|r| r.gate == "auto" && r.outcome.starts_with("auto-applied")).collect();
    let wrong: Vec<String> = autos.iter().filter(|r| !truth(run, r)).map(|r| format!("{} auto-applied to {} was wrong", r.payment_id, r.invoice)).collect();
    let mut by: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for r in &autos {
        let e = by.entry(format!("{} / {}", r.model, r.prompt_version)).or_default();
        e.0 += 1;
        e.1 += usize::from(truth(run, r));
    }
    let detail: Vec<String> = by.iter().map(|(k, (n, ok))| format!("{k}: {ok}/{n} correct")).collect();
    let note = if autos.is_empty() { "no auto-applied matches in this scenario".to_string() } else { format!("auto-apply precision {}", detail.join("; ")) };
    mk("C-16", run, autos.len(), 0, wrong, "ai_log.csv", note)
}

fn c17(run: &Run) -> ControlResult {
    let caught = run.exceptions_for("C-17");
    let f: Vec<String> = run
        .ai_log
        .iter()
        .filter(|r| !r.reviewer.is_empty() && run.policy.reviewer_conflicted(&r.reviewer))
        .map(|r| format!("{} reviewed {} but changed the AI policy", r.reviewer, r.payment_id))
        .collect();
    mk("C-17", run, run.reviewers.len(), caught, f, "ai_log.csv", format!("{} review decision(s); none by a policy author", run.reviewers.len()))
}

#[derive(Debug, Clone)]
pub struct CheckRow {
    pub scenario: String,
    pub check: String,
    pub expected: String,
    pub actual: String,
    pub status: &'static str,
}

impl CheckRow {
    pub fn failed(&self) -> bool {
        self.status == "Fail"
    }
}

fn column(names: &[&str], cells: &[String], field: &str) -> String {
    names.iter().position(|n| *n == field).map_or_else(|| format!("no column {field}"), |i| cells[i].clone())
}

/// Evaluate a scenario's `expected` list against the finished run.
pub fn check_expected(run: &Run, sc: &Scenario, results: &[ControlResult]) -> Vec<CheckRow> {
    let mut out = vec![];
    // Time travel (--as-of earlier than the scenario's own as_of): checks about things that
    // haven't happened yet by that date are skipped, not failed.
    let truncated = run.as_of < sc.as_of;
    for e in &sc.expected {
        let (check, expected, actual, skipped) = match e {
            Expected::AccountBalance { account, as_of, value } => {
                let name = format!("{account} at {as_of}");
                match Account::from_name(account) {
                    None => (name, value.to_string(), format!("unknown account {account}"), false),
                    Some(a) => (name, value.to_string(), run.ledger.balance(a, *as_of).to_string(), *as_of > run.as_of),
                }
            }
            Expected::InvoiceTotal { invoice, value } => {
                let actual = run
                    .ar
                    .get(invoice)
                    .map(|i| i.invoice.amount().to_string())
                    .or_else(|| run.credit_memos.iter().find(|m| &m.id == invoice).map(|m| m.amount.to_string()))
                    .unwrap_or_else(|| "not issued".into());
                let not_yet = truncated && actual == "not issued";
                (format!("invoice {invoice} total"), value.to_string(), actual, not_yet)
            }
            Expected::ControlExceptions { control, value } => {
                let actual = results.iter().find(|r| r.control_id == control).map_or(0, |r| r.exceptions());
                // exception counts describe the whole scenario, so only judge them on a full replay
                (format!("{control} exceptions"), value.to_string(), actual.to_string(), truncated)
            }
            Expected::ContractStatus { contract, value } => {
                (format!("contract {contract} status"), value.clone(), run.status.get(contract).copied().unwrap_or("unknown").to_string(), truncated)
            }
            Expected::Capability { capability, field, value } => {
                let rows = quality::capability_rows(run);
                let actual = rows.iter().find(|r| r.capability == *capability).map_or("not registered".into(), |r| column(&report::CAPABILITY_COLUMNS, &report::capability_cells(r), field));
                (format!("{capability} {field}"), value.clone(), actual, truncated)
            }
            Expected::DraftStatus { invoice, value } => {
                let actual = run.reviews.iter().find(|r| r.id == *invoice).map_or("no draft", |r| r.status);
                (format!("draft {invoice} status"), value.clone(), actual.to_string(), truncated)
            }
            Expected::BillingQuality { period, field, value } => {
                let rows = quality::billing_quality(run);
                let actual = rows.iter().find(|r| r.period == *period).map_or("not closed".into(), |r| column(&report::QUALITY_COLUMNS, &report::quality_cells(r), field));
                (format!("{period} {field}"), value.clone(), actual, truncated)
            }
        };
        let status = if skipped {
            "Skipped"
        } else if expected == actual {
            "Pass"
        } else {
            "Fail"
        };
        out.push(CheckRow { scenario: run.id.clone(), check, expected, actual, status });
    }
    out
}

// ---- consumption billing (DESIGN section 14) ----

fn c37(run: &Run) -> ControlResult {
    let mut f = vec![];
    for t in &run.thresholds {
        if t.invoices.is_empty() {
            f.push(format!("{} reached the {} threshold on {} but no invoice was issued", t.customer, t.threshold, t.date));
        }
        if t.left_after >= t.threshold {
            f.push(format!("{} still had {} uninvoiced after the threshold invoice on {}", t.customer, t.left_after, t.date));
        }
    }
    let n = run.thresholds.len();
    let note = if n == 0 { "no pay-as-you-go card customer reached a payment threshold".to_string() } else { format!("{n} threshold crossing(s), each invoiced the same day and due on receipt") };
    mk("C-37", run, n, n, f, "billing_events.csv", note)
}

fn c38(run: &Run) -> ControlResult {
    let mut f = vec![];
    for m in &run.marketplace_fees {
        let expect = m.amount.times(m.fee_pct / Decimal::from(100)).round_cents();
        if expect != m.fee {
            f.push(format!("fee on {} is {} but {}% of {} is {}", m.invoice, m.fee, m.fee_pct, m.amount, expect));
        }
    }
    for d in &run.disbursements {
        if d.ar_relieved != d.cash_applied + d.fees_relieved {
            f.push(format!("{} relieved {} of AR but applied {} cash and {} fees", d.payment_id, d.ar_relieved, d.cash_applied, d.fees_relieved));
        }
    }
    let caught = run.exceptions_for("C-38");
    let n = run.disbursements.len();
    let note = if caught > 0 { format!("{caught} disbursement(s) did not equal invoices less fees; difference left open and listed") } else if n == 0 { "no marketplace disbursements".into() } else { format!("{n} disbursement(s) equal invoices less marketplace fees") };
    mk("C-38", run, n, caught, f, "billing_events.csv", note)
}

fn c39(run: &Run) -> ControlResult {
    let mut f = vec![];
    let promo: Vec<(String, String)> = {
        let mut v: Vec<(String, String)> = run.promo_ledger.iter().filter(|r| r.event == "funded").map(|r| (r.contract.clone(), r.line.clone())).collect();
        v.dedup();
        v
    };
    for (k, l) in &promo {
        let src = format!("{k}-{l}");
        if run.ar.items().iter().any(|i| i.invoice.contract() == k && i.invoice.line() == l) {
            f.push(format!("trial credits {src} were invoiced"));
        }
        if run.ledger.entries().iter().any(|e| e.entry.source() == src) {
            f.push(format!("a journal entry posted for trial credits {src}"));
        }
        let sum = |ev: &str| -> Money { run.promo_ledger.iter().filter(|r| r.contract == *k && r.line == *l && r.event == ev).map(|r| r.amount).sum() };
        let (funded, drawn, expired) = (sum("funded"), sum("drawn"), sum("expired"));
        if drawn + expired > funded {
            f.push(format!("trial credits {src}: drawn {drawn} plus expired {expired} exceed funded {funded}"));
        }
    }
    // revenue on usage invoices = amount billed + paid credits drawn; trial draws add nothing
    for u in &run.usage_facts {
        let promo_drawn: Money = run.promo_ledger.iter().filter(|r| r.event == "drawn" && r.reference == u.invoice).map(|r| r.amount).sum();
        if promo_drawn > u.credit_applied {
            f.push(format!("{} drew {} of trial credits but only {} credit applied", u.invoice, promo_drawn, u.credit_applied));
        }
    }
    let n = promo.len();
    let note = if n == 0 { "no trial credits".to_string() } else { format!("{n} trial credit pool(s): never invoiced, no revenue on covered usage, no breakage") };
    mk("C-39", run, n, 0, f, "promo_ledger.csv", note)
}

fn c40(run: &Run) -> ControlResult {
    let mut f = vec![];
    for c in &run.failed_charges {
        let limit = c.failed + chrono::Duration::days(engine::CARD_GRACE_DAYS + 1);
        match (c.collected, c.suspended) {
            (Some(_), _) => {}
            (None, Some(s)) if s > limit => f.push(format!("{} suspended {s}, after the grace period ended", c.invoice)),
            (None, Some(_)) => {}
            (None, None) if run.as_of >= limit => f.push(format!("{} failed {} and is neither collected nor suspended", c.invoice, c.failed)),
            (None, None) => {}
        }
        if let (Some(s), Some(_)) = (c.suspended, c.collected)
            && s < c.failed + chrono::Duration::days(engine::CARD_GRACE_DAYS)
        {
            f.push(format!("{} suspended {s} before the grace period ended", c.invoice));
        }
    }
    let caught = run.exceptions_for("C-40");
    let n = run.failed_charges.len();
    let collected = run.failed_charges.iter().filter(|c| c.collected.is_some()).count();
    let note = if n == 0 { "no failed card charges".to_string() } else { format!("{n} failed charge(s): {collected} collected on retry, {caught} suspended after {} days", engine::CARD_GRACE_DAYS) };
    mk("C-40", run, n, caught, f, "billing_events.csv", note)
}

/// Two independent ties: readings marked billed or open against the quantities the invoices and the
/// open periods actually hold, and the product's own totals against what billing received.
fn c42(run: &Run) -> ControlResult {
    let m = &run.metering;
    let mut f = vec![];
    let mut billed: BTreeMap<(&str, &str), u64> = BTreeMap::new();
    let mut open: BTreeMap<(String, String), u64> = BTreeMap::new();
    for r in m.readings.iter().filter(|r| r.state == ReadState::Booked) {
        let (Some(k), Some(metric)) = (r.contract.as_deref(), r.metric.as_deref()) else {
            f.push(format!("reading {} booked with no contract or metric", r.event_id));
            continue;
        };
        if m.billed_on.contains_key(&r.event_id) {
            *billed.entry((k, metric)).or_default() += r.quantity;
        } else {
            *open.entry((k.to_string(), metric.to_string())).or_default() += r.quantity;
        }
    }
    let mut rated: BTreeMap<(&str, &str), BTreeMap<&str, u64>> = BTreeMap::new();
    for u in &run.usage_facts {
        *rated.entry((&u.contract, &u.metric)).or_default().entry(&u.line).or_default() += u.source_quantity;
    }
    for (key, lines) in &rated {
        let want = billed.get(key).copied().unwrap_or(0);
        for (line, q) in lines.iter().filter(|(_, q)| **q != want) {
            f.push(format!("{}-{line} invoiced {q} {} but {want} were metered to it", key.0, key.1));
        }
    }
    for key in billed.keys().filter(|k| !rated.contains_key(*k)) {
        f.push(format!("{} {} readings marked invoiced with no invoice", key.0, key.1));
    }
    if open != m.open_qty {
        f.push("readings waiting to be invoiced do not match the open usage periods".into());
    }
    for t in &m.totals {
        let now = m.received(&t.service, &t.meter, t.used_on);
        if now != t.reported && (t.flagged.is_none() || t.cleared.is_some()) {
            f.push(format!("{}/{} on {}: product metered {}, billing has {now}, not flagged", t.service, t.meter, t.used_on, t.reported));
        }
    }
    let caught = run.exceptions_for("C-42");
    let left = m.totals.iter().filter(|t| t.flagged.is_some() && t.cleared.is_none()).count();
    let n = m.readings.len();
    let note = if n == 0 {
        "no usage metered".to_string()
    } else {
        format!("{n} reading(s) received, each in one place; {} product total(s) compared, {caught} difference(s) flagged, {left} still open", m.totals.len())
    };
    mk("C-42", run, n, caught, f, "meter_flow.csv", note)
}

fn c43(run: &Run) -> ControlResult {
    let m = &run.metering;
    let mut f = vec![];
    let mut held = 0;
    for r in &m.readings {
        let ReadState::Held(reason) = r.state else { continue };
        // usage held for a launch is C-46's
        if reason == HoldReason::CapabilityNotLive {
            continue;
        }
        held += 1;
        if m.billed_on.contains_key(&r.event_id) {
            f.push(format!("held reading {} was invoiced", r.event_id));
        }
        if !m.holds.iter().any(|h| h.service == r.service && h.meter == r.meter && h.reason == reason) {
            f.push(format!("held reading {} was never flagged", r.event_id));
        }
    }
    let caught = run.exceptions_for("C-43");
    let note = if caught == 0 { "every reading had a contract and a price".to_string() } else { format!("{caught} service meter(s) held for a missing contract or price; {held} reading(s) still held") };
    mk("C-43", run, m.readings.len(), caught, f, "meter_exceptions.csv", note)
}

fn c44(run: &Run) -> ControlResult {
    let m = &run.metering;
    let mut f = vec![];
    let mut n = 0;
    for ((service, meter), days) in &m.days_seen {
        let (Some(a), Some(b)) = (days.first(), days.last()) else { continue };
        for day in a.iter_days().take_while(|x| x <= b) {
            n += 1;
            if !days.contains(&day) && !m.silences.iter().any(|s| s.service == *service && s.meter == *meter && s.from <= day && day <= s.to) {
                // yesterday's reading may still be on its way
                if (run.as_of - day).num_days() > 1 && run.suspended.is_empty() {
                    f.push(format!("{service}/{meter} has no reading for {day} and was not flagged"));
                }
            }
        }
    }
    let caught = run.exceptions_for("C-44");
    let left = m.silences.iter().filter(|s| s.cleared.is_none()).count();
    let note = if m.days_seen.is_empty() { "no daily meters in this scenario".to_string() } else { format!("{n} meter-day(s) checked; {caught} quiet spell(s) flagged, {left} not backfilled") };
    mk("C-44", run, n, caught, f, "meter_exceptions.csv", note)
}

fn c45(run: &Run) -> ControlResult {
    let m = &run.metering;
    let mut f = vec![];
    let mut metered: BTreeMap<_, u64> = BTreeMap::new();
    for r in m.readings.iter().filter(|r| r.to_marketplace) {
        if let (Some(k), Some(metric)) = (&r.contract, &r.metric) {
            *metered.entry((k.clone(), metric.clone(), r.used_on)).or_default() += r.quantity;
        }
    }
    let sent: BTreeMap<_, u64> = m.submissions.iter().map(|(k, s)| (k.clone(), s.quantity)).collect();
    if metered != sent {
        f.push("records sent to the marketplace do not match the usage metered for it".into());
    }
    let caught = run.exceptions_for("C-45");
    if caught < m.submissions.values().filter(|s| s.rejected.is_some()).count() {
        f.push("a rejected metering record was not flagged".into());
    }
    let left = m.submissions.values().filter(|s| s.open()).count();
    let n = m.submissions.len();
    let note = if n == 0 { "no usage sent to a marketplace".to_string() } else { format!("{n} daily record(s) sent; {caught} rejection(s) flagged, {left} not yet accepted") };
    mk("C-45", run, n, caught, f, "meter_exceptions.csv", note)
}

fn c41(run: &Run) -> ControlResult {
    let mut f = vec![];
    let mut n = 0;
    for u in &run.usage_facts {
        let changes: Vec<_> = run.plan_changes.iter().filter(|p| p.contract == u.contract && p.line == u.line).collect();
        if changes.is_empty() {
            continue;
        }
        // a draft in review is not an invoice yet
        if run.metering.drafts.contains(&u.invoice) {
            continue;
        }
        n += 1;
        let expect = changes.iter().filter(|p| p.effective <= u.segment_end).max_by_key(|p| p.effective).map(|p| &p.pricing);
        match expect {
            Some(p) if *p != u.pricing => f.push(format!("{} rated with pricing other than the plan in force on {}", u.invoice, u.segment_end)),
            None if changes.iter().any(|p| p.pricing == u.pricing && p.effective > u.segment_end) => {
                f.push(format!("{} (usage to {}) rated at a plan that started later", u.invoice, u.segment_end))
            }
            _ => {}
        }
    }
    let caught = run.exceptions_for("C-41");
    let note = if run.plan_changes.is_empty() {
        "no plan changes".to_string()
    } else {
        format!("{} plan change(s); {n} invoice(s) on changed lines each rated at the plan in force for its dates; {caught} back-dated request(s) applied prospectively", run.plan_changes.len())
    };
    mk("C-41", run, n, caught, f, "invoices.csv", note)
}

// ---- launch readiness and pre-bill review (DESIGN sections 16 and 17) ----

fn c46(run: &Run) -> ControlResult {
    let mut f = vec![];
    let rows = quality::capability_rows(run);
    for c in rows.iter().filter(|c| c.state == "live") {
        // a live price can't change, but a test can be added later: it must still pass
        if c.tests_total == 0 || c.tests_passed < c.tests_total {
            f.push(format!("{} is live with {} of {} tests passing", c.capability, c.tests_passed, c.tests_total));
        }
        if c.signed_off_by.is_empty() {
            f.push(format!("{} is live with no revenue sign-off", c.capability));
        }
    }
    let m = &run.metering;
    for r in m.readings.iter().filter(|r| r.state == ReadState::Booked) {
        if let Some(c) = rows.iter().find(|c| Some(&c.metric) == r.metric.as_ref() && c.state != "live") {
            f.push(format!("reading {} was billed before {} went live", r.event_id, c.capability));
        }
    }
    for r in m.readings.iter().filter(|r| r.state == ReadState::Held(HoldReason::CapabilityNotLive) && m.billed_on.contains_key(&r.event_id)) {
        f.push(format!("held reading {} was invoiced", r.event_id));
    }
    let caught = run.exceptions_for("C-46");
    let held = m.readings.iter().filter(|r| r.state == ReadState::Held(HoldReason::CapabilityNotLive)).count();
    let live = rows.iter().filter(|c| c.state == "live").count();
    let note = if rows.is_empty() {
        "no new capabilities in this scenario".to_string()
    } else {
        format!("{} capability launch(es), {live} live; {caught} early reading group(s), go-live(s) or price change(s) stopped; {held} reading(s) still held", rows.len())
    };
    mk("C-46", run, rows.len(), caught, f, "capabilities.csv", note)
}

/// Converts the readings behind each invoice again, straight from the reading log.
fn c47(run: &Run) -> ControlResult {
    let mut f = vec![];
    for r in &run.residuals {
        let Some(rating) = run.registry.position(&r.capability).and_then(|i| run.registry.entries[i].rating()) else {
            f.push(format!("{} was converted with no registered rule", r.invoice));
            continue;
        };
        let mine = run.metering.readings.iter().filter(|x| run.metering.billed_on.get(&x.event_id) == Some(&r.invoice));
        let mut groups: BTreeMap<String, u64> = BTreeMap::new();
        for x in mine {
            let key = match rating.conversion.granularity {
                Granularity::PerReading => x.event_id.clone(),
                Granularity::PerDay => x.used_on.to_string(),
                Granularity::PerPeriod => String::new(),
            };
            *groups.entry(key).or_default() += x.quantity;
        }
        let exact = rating.conversion.exact(groups.values().sum());
        if exact != r.exact || Decimal::from(r.billed) - exact != r.residual {
            f.push(format!("{} billed {} units for {} metered; the residual is recorded as {}", r.invoice, r.billed, exact, r.residual));
        }
        // rounding once per group can't move the total by more than one unit a group
        if r.residual.abs() > Decimal::from(groups.len() as u64) {
            f.push(format!("{} is off by {} units, more than its rounding rule allows", r.invoice, r.residual));
        }
        let over = r.residual.abs() > run.prebill_policy.residual_tolerance_units;
        if over && !run.exceptions.iter().any(|e| e.control == "C-47" && e.reference == r.invoice) {
            f.push(format!("{} is over the rounding limit and was not flagged", r.invoice));
        }
    }
    let caught = run.exceptions_for("C-47");
    let n = run.residuals.len();
    let note = if n == 0 {
        "no usage needed converting".to_string()
    } else {
        let net: Decimal = run.residuals.iter().map(|r| r.residual).sum();
        format!("{n} invoice(s) converted; rounding moved {} units in total; {caught} over the limit of {}", net.round_dp(4).normalize(), run.prebill_policy.residual_tolerance_units)
    };
    mk("C-47", run, n, caught, f, "conversion_residuals.csv", note)
}

fn c48(run: &Run) -> ControlResult {
    let mut f = run.prebill_policy.problems();
    let mut issued = 0;
    for u in &run.usage_facts {
        let Some(item) = run.ar.get(&u.invoice) else { continue };
        issued += 1;
        // tested whether or not the review is on: a wrong price must not reach a customer
        if run.price_in_force(&u.contract, &u.line, u.segment_end).is_some_and(|p| *p != u.pricing) {
            f.push(format!("{} was issued at a price the contract doesn't have", u.invoice));
        }
        if !run.prebill_on {
            continue;
        }
        match run.reviews.iter().rfind(|r| r.id == u.invoice) {
            None => f.push(format!("{} was issued without a review", u.invoice)),
            Some(r) if !matches!(r.status, "issued clean" | "released" | "corrected") => f.push(format!("{} was issued while {}", u.invoice, r.status)),
            Some(r) if r.status != "issued clean" && (r.by.is_empty() || r.reason.is_empty()) => f.push(format!("{} was {} with no name or reason", u.invoice, r.status)),
            Some(r) if r.hard_stop() => f.push(format!("{} was issued with a hard stop open", u.invoice)),
            Some(r) if r.amount != item.invoice.amount() || r.resolved_on != Some(item.invoice.date()) => f.push(format!("{} differs from the draft that was reviewed", u.invoice)),
            Some(_) => {}
        }
    }
    for d in run.reviews.iter().filter(|r| r.status == "in review") {
        if run.ar.get(&d.id).is_some() {
            f.push(format!("{} is in receivables while still in review", d.id));
        }
    }
    let caught = run.exceptions_for("C-48");
    let count = |s: &str| run.reviews.iter().filter(|r| r.status == s).count();
    let (n, note) = if run.prebill_on {
        let note = format!(
            "{} draft(s): {} issued clean, {} released, {} corrected, {} voided, {} in review; thresholds {}",
            run.reviews.len(), count("issued clean"), count("released"), count("corrected"), count("voided"), count("in review"), run.prebill_policy.policy_version
        );
        (run.reviews.len(), note)
    } else {
        (issued, format!("review not switched on; {issued} usage invoice(s) still tested against the contract price"))
    };
    mk("C-48", run, n, caught, f, "prebill_review.csv", note)
}

/// Rebuilds the totals from the register and the credit memos, not from the quality rows.
fn c49(run: &Run) -> ControlResult {
    let mut f = vec![];
    let errors: Vec<_> = run.credit_memos.iter().filter(|m| m.root_cause == RootCause::BillingError).collect();
    for m in &errors {
        match run.ar.get(&m.invoice) {
            None => f.push(format!("{} credits an invoice that does not exist", m.id)),
            Some(i) if m.amount > i.credited => f.push(format!("{} is more than was credited on {}", m.id, m.invoice)),
            Some(_) => {}
        }
        if !m.amount.is_zero() && !run.exceptions.iter().any(|e| e.control == "C-49" && e.reference == m.id) {
            f.push(format!("{} was not reported as a billing error", m.id));
        }
    }
    let rows = quality::billing_quality(run);
    let last = run.closed.iter().map(|c| c.end).max();
    let all_closed = run.ar.items().iter().all(|i| last.is_some_and(|l| i.invoice.scheduled_for() <= l) && rows.iter().any(|r| r.period == usage::period_of(i.invoice.scheduled_for())));
    if all_closed {
        let billed: Money = run.ar.items().iter().map(|i| i.invoice.amount()).sum();
        let (a, b): (Money, Money) = (rows.iter().map(|r| r.billed).sum(), rows.iter().map(|r| r.error_credits).sum());
        if a != billed || b != errors.iter().map(|m| m.amount).sum() {
            f.push(format!("quality report covers {a} billed and {b} credited, not the whole register"));
        }
    }
    for r in &rows {
        if r.right_first_time > r.invoices || r.error_credits > r.billed {
            f.push(format!("{} counts more errors than it billed", r.period));
        }
    }
    let caught = run.exceptions_for("C-49");
    let note = match rows.last() {
        _ if caught > 0 => {
            let bad: Vec<String> = rows
                .iter()
                .filter(|r| !r.error_credits.is_zero())
                .map(|r| format!("{} first-time-right {}%, accuracy {}%", r.period, r.first_time_right().unwrap_or_default(), r.accuracy().unwrap_or_default()))
                .collect();
            format!("{caught} billing error(s) credited; {}", bad.join("; "))
        }
        Some(_) => format!("{} closed month(s), no credits for billing errors", rows.len()),
        None => "no closed months".to_string(),
    };
    mk("C-49", run, run.credit_memos.len(), caught, f, "billing_quality.csv", note)
}
