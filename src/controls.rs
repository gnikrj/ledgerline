//! SOX controls: the RCM loader, the automated control tests run against every scenario, and
//! the evaluation of each scenario's `expected` checks.
//!
//! A control row is `Pass` when the control worked, including when it correctly caught bad
//! input (that is counted as an exception caught). It is `Exception` only when the engine let
//! something bad through, and that fails the run.

use crate::collections;
use crate::engine::{Pool, Run};
use crate::ledger::{Account, Side};
use crate::money::Money;
use crate::scenario::{Expected, Scenario};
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
        let rated = usage::rate_quantities(&u.pricing, u.quantity, u.peak_day);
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
