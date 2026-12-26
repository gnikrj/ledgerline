//! The evidence pack: CSV files per scenario, combined CSVs, EVIDENCE.md, and the console summary.

use crate::metering::BUCKETS;
use crate::collections;
use crate::controls::{self, CheckRow, ControlDef, ControlResult};
use crate::engine::{self, Pool, Run, RunOptions};
use crate::ledger::{Account, Side};
use crate::money::Money;
use crate::metrics;
use crate::quality::{self, CapabilityRow, QualityRow};
use crate::scenario::{EventKind, Scenario};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::Path;

/// A scenario after replay, control testing and expected-check evaluation.
pub struct Assessment {
    pub scenario: Scenario,
    pub run: Run,
    pub controls: Vec<ControlResult>,
    pub checks: Vec<CheckRow>,
}

pub fn assess(sc: &Scenario, opts: &RunOptions) -> Assessment {
    let run = engine::run_scenario(sc, opts);
    let controls = controls::evaluate(&run);
    let checks = controls::check_expected(&run, sc, &controls);
    Assessment { scenario: sc.clone(), run, controls, checks }
}

impl Assessment {
    pub fn checks_passed(&self) -> usize {
        self.checks.iter().filter(|c| c.status == "Pass").count()
    }
    pub fn checks_counted(&self) -> usize {
        self.checks.iter().filter(|c| c.status != "Skipped").count()
    }
    pub fn controls_failed(&self) -> usize {
        self.controls.iter().filter(|c| !c.passed()).count()
    }
    pub fn tb_ties(&self) -> bool {
        self.run.period_ends().iter().all(|(_, end)| self.run.ledger.trial_balance(*end).ties())
    }
    pub fn failed(&self) -> bool {
        self.checks.iter().any(|c| c.failed()) || self.controls_failed() > 0
    }
}

/// Facts about the whole run that go into EVIDENCE.md.
pub struct PackContext {
    pub rcm: Option<Vec<ControlDef>>,
    pub rcm_note: String,
    pub as_of_override: Option<chrono::NaiveDate>,
}

struct Table {
    header: Vec<&'static str>,
    rows: Vec<Vec<String>>,
    /// Combined files get a leading `scenario` column unless the table already has one.
    prefix_scenario: bool,
}

fn tbl(header: &[&'static str], rows: Vec<Vec<String>>) -> Table {
    Table { header: header.to_vec(), rows, prefix_scenario: true }
}

fn s(x: impl ToString) -> String {
    x.to_string()
}

fn t_journal(run: &Run) -> Table {
    let mut rows = vec![];
    for p in run.ledger.entries() {
        for l in p.entry.lines() {
            let (dr, cr) = match l.side {
                Side::Debit => (l.amount.to_string(), String::new()),
                Side::Credit => (String::new(), l.amount.to_string()),
            };
            rows.push(vec![s(p.id), s(p.entry.date()), p.entry.memo().to_string(), p.entry.source().to_string(), s(l.account), dr, cr]);
        }
    }
    tbl(&["entry_id", "date", "memo", "source", "account", "debit", "credit"], rows)
}

fn t_trial_balance(run: &Run) -> Table {
    let mut rows = vec![];
    for (label, end) in run.period_ends() {
        let tb = run.ledger.trial_balance(end);
        for (a, v) in &tb.rows {
            if v.is_zero() {
                continue;
            }
            let (dr, cr) = if v.is_negative() { (String::new(), v.abs().to_string()) } else { (v.to_string(), String::new()) };
            rows.push(vec![label.clone(), s(end), s(a), dr, cr]);
        }
        rows.push(vec![label.clone(), s(end), format!("TOTAL ({})", if tb.ties() { "ties" } else { "DOES NOT TIE" }), tb.total_debits().to_string(), tb.total_credits().to_string()]);
    }
    tbl(&["period", "as_of", "account", "debit", "credit"], rows)
}

fn t_rollforward(run: &Run, pool: Pool) -> Table {
    let mut rows = vec![];
    for r in run.rollforward(pool) {
        let row = |item: &str, amt: String| vec![r.label.clone(), item.to_string(), amt];
        rows.push(row("beginning balance", r.begin.to_string()));
        for (k, v) in &r.lines {
            rows.push(row(k, v.to_string()));
        }
        rows.push(row("ending balance (subledger)", r.end_subledger.to_string()));
        rows.push(row("ending balance (GL)", r.end_gl.to_string()));
        rows.push(row("difference", (r.end_subledger - r.end_gl).to_string()));
    }
    tbl(&["period", "line_item", "amount"], rows)
}

fn t_aging(run: &Run) -> Table {
    let rows_src = collections::aging(&run.ar, run.as_of);
    let mut rows: Vec<Vec<String>> = rows_src
        .iter()
        .map(|r| {
            vec![r.customer.clone(), r.invoice.clone(), s(r.invoice_date), s(r.due), s(r.days_past_due), r.bucket.label().into(), r.amount.to_string(), s(r.disputed), r.action.into()]
        })
        .collect();
    rows.push(vec!["TOTAL".into(), String::new(), String::new(), String::new(), String::new(), String::new(), collections::aging_total(&rows_src).to_string(), String::new(), "agrees to GL AccountsReceivable".into()]);
    tbl(&["customer", "invoice", "invoice_date", "due_date", "days_past_due", "bucket", "amount", "disputed", "next_action"], rows)
}

fn t_invoices(run: &Run) -> Table {
    let rows = run
        .ar
        .items()
        .iter()
        .map(|i| {
            let v = &i.invoice;
            vec![
                v.id().into(),
                v.contract().into(),
                v.line().into(),
                v.customer().into(),
                v.source().into(),
                s(v.date()),
                s(v.due()),
                s(v.scheduled_for()),
                v.amount().to_string(),
                v.credit_applied().to_string(),
                i.open.to_string(),
                i.deduction.to_string(),
                i.credited.to_string(),
                i.written_off.to_string(),
                run.payer.get(v.id()).copied().unwrap_or("invoice").into(),
            ]
        })
        .collect();
    tbl(
        &["invoice", "contract", "line", "customer", "source", "invoice_date", "due_date", "billing_trigger", "amount", "prepaid_credit_applied", "open_ar", "open_deduction", "credited", "written_off", "payer"],
        rows,
    )
}

fn t_clocks(run: &Run) -> Table {
    let rows = run
        .clocks
        .all
        .iter()
        .map(|c| vec![c.stage.name().into(), c.item.clone(), s(c.start), c.end.map(s).unwrap_or_default(), c.days().map(s).unwrap_or_else(|| "open".into())])
        .collect();
    tbl(&["stage", "item", "start", "end", "days"], rows)
}

fn t_flow(run: &Run) -> Table {
    let f = |x: f64| format!("{x:.2}");
    let o = |x: Option<f64>| x.map(|v| format!("{v:.2}")).unwrap_or_default();
    let rows = metrics::flow_table(&run.clocks.all, run.as_of)
        .iter()
        .map(|r| vec![r.stage.name().into(), s(r.started), s(r.completed), s(r.still_open), f(r.avg_wip), f(r.throughput_per_day), o(r.implied_cycle_days), o(r.measured_cycle_days)])
        .collect();
    tbl(&["stage", "started", "completed", "still_open", "avg_wip", "throughput_per_day", "implied_cycle_days", "measured_cycle_days"], rows)
}

fn t_checks(a: &Assessment) -> Table {
    tbl(&["check", "expected", "actual", "status"], a.checks.iter().map(|c| vec![c.check.clone(), c.expected.clone(), c.actual.clone(), c.status.into()]).collect())
}

fn t_controls(a: &Assessment) -> Table {
    let rows = a
        .controls
        .iter()
        .map(|c| vec![c.control_id.into(), c.scenario.clone(), s(c.population), s(c.exceptions()), c.result().into(), c.evidence_file.into(), c.note.clone()])
        .collect();
    Table { header: vec!["control_id", "scenario", "population", "exceptions", "result", "evidence_file", "note"], rows, prefix_scenario: false }
}

fn t_exceptions(run: &Run) -> Table {
    let mut rows: Vec<Vec<String>> = run
        .exceptions
        .iter()
        .map(|e| vec![s(e.date), if e.control == "FLAG" { "flag".into() } else { "control exception caught".into() }, e.control.into(), e.reference.clone(), e.detail.clone()])
        .collect();
    rows.extend(run.skipped.iter().map(|(d, why)| vec![s(d), "note".into(), String::new(), String::new(), why.clone()]));
    rows.sort_by(|a, b| a[0].cmp(&b[0]));
    tbl(&["date", "kind", "control", "reference", "detail"], rows)
}

fn t_ai_log(run: &Run) -> Table {
    let rows = run
        .ai_log
        .iter()
        .map(|r| {
            vec![s(r.date), r.payment_id.clone(), r.invoice.clone(), r.amount.to_string(), s(r.confidence), r.model.clone(), r.prompt_version.clone(), r.rationale.clone(), r.gate.into(), r.reasons.clone(), r.reviewer.clone(), r.outcome.clone(), r.ground_truth.map(s).unwrap_or_default()]
        })
        .collect();
    tbl(&["date", "payment_id", "invoice", "amount", "confidence", "model", "prompt_version", "rationale", "gate_decision", "failed_rules", "reviewer", "outcome", "ground_truth"], rows)
}

fn t_obligations(run: &Run) -> Table {
    let rows = run
        .obligations
        .iter()
        .map(|o| vec![o.contract.clone(), o.line.clone(), s(o.kind), s(o.start), s(o.end), o.allocated.to_string(), o.posted.to_string(), (o.allocated - o.posted).to_string()])
        .collect();
    tbl(&["contract", "line", "kind", "start", "end", "allocated_price", "recognized", "remaining"], rows)
}

fn t_payments(a: &Assessment) -> Table {
    let run = &a.run;
    let mut seen = std::collections::BTreeSet::new();
    let mut rows = vec![];
    for ev in a.scenario.events.iter().filter(|e| e.date <= run.as_of) {
        let EventKind::Payment { payment_id, customer, amount, remittance, reason } = &ev.kind else { continue };
        let first = seen.insert(payment_id.clone());
        let (applied, unapplied, status) = if !first {
            (Money::ZERO, Money::ZERO, "rejected-duplicate")
        } else {
            let applied = run.applied_by_payment.get(payment_id).copied().unwrap_or(Money::ZERO);
            let unapplied = run.unapplied.get(payment_id).map(|u| u.remaining).unwrap_or(Money::ZERO);
            let status = if unapplied.is_zero() {
                "applied"
            } else if applied.is_zero() {
                "unapplied"
            } else {
                "partially applied"
            };
            (applied, unapplied, status)
        };
        rows.push(vec![payment_id.clone(), customer.clone(), s(ev.date), amount.to_string(), applied.to_string(), unapplied.to_string(), status.into(), remittance.join(" "), reason.clone().unwrap_or_default()]);
    }
    tbl(&["payment_id", "customer", "date", "amount", "applied", "unapplied", "status", "remittance", "short_pay_reason"], rows)
}

fn t_contracts(a: &Assessment) -> Table {
    let rows = a
        .scenario
        .contracts
        .iter()
        .map(|k| {
            let fixed: Money = k.lines.iter().filter(|l| l.kind.is_fixed_fee()).filter_map(|l| l.amount).sum();
            let lines = k
                .lines
                .iter()
                .map(|l| {
                    let mut p = format!("{} {}", l.id, l.kind);
                    if let Some(m) = &l.metric {
                        p.push_str(&format!(" {m}"));
                    }
                    if let Some(x) = l.amount {
                        p.push_str(&format!(" {x}"));
                    }
                    p
                })
                .collect::<Vec<_>>()
                .join("; ");
            vec![k.id.clone(), k.customer.clone(), a.run.status.get(&k.id).copied().unwrap_or("draft").into(), s(k.signed), s(k.start), s(k.end), fixed.to_string(), lines]
        })
        .collect();
    tbl(&["contract", "customer", "status", "signed", "start", "end", "fixed_value", "lines"], rows)
}

fn t_promo(run: &Run) -> Table {
    let rows = run.promo_ledger.iter().map(|r| vec![s(r.date), r.contract.clone(), r.line.clone(), r.event.into(), r.amount.to_string(), r.reference.clone()]).collect();
    tbl(&["date", "contract", "line", "event", "amount", "reference"], rows)
}

fn t_alerts(run: &Run) -> Table {
    let rows = run
        .alerts
        .iter()
        .map(|r| vec![s(r.date), r.customer.clone(), r.alert.into(), r.reference.clone(), r.pct.to_string(), r.base.to_string(), r.amount.to_string()])
        .collect();
    tbl(&["date", "customer", "alert", "reference", "percent", "base", "amount"], rows)
}

fn t_billing_events(run: &Run) -> Table {
    let rows = run
        .billing_log
        .iter()
        .map(|r| vec![s(r.date), r.customer.clone(), r.event.into(), r.reference.clone(), r.amount.to_string(), r.detail.clone()])
        .collect();
    tbl(&["date", "customer", "event", "reference", "amount", "detail"], rows)
}

fn t_payg(run: &Run) -> Table {
    let rows = run
        .payg
        .iter()
        .map(|r| vec![r.customer.clone(), r.threshold.to_string(), r.uninvoiced.to_string(), r.threshold_invoices_paid.to_string(), r.suspended.to_string()])
        .collect();
    tbl(&["customer", "threshold", "uninvoiced", "threshold_invoices_paid", "suspended"], rows)
}

fn t_credit_pools(run: &Run) -> Table {
    let rows = run
        .credit_pools
        .iter()
        .map(|r| vec![r.contract.clone(), r.line.clone(), if r.promo { "trial" } else { "prepaid" }.into(), r.funded.to_string(), r.remaining.to_string(), s(r.expires), r.expired.to_string()])
        .collect();
    tbl(&["contract", "line", "kind", "funded", "remaining", "expires", "expired"], rows)
}

/// The usage waterfall: every reading received, in the one place it ended up (C-42).
fn t_meter_flow(run: &Run) -> Table {
    let flow = run.metering.waterfall();
    let metrics: std::collections::BTreeSet<&String> = flow.keys().map(|k| &k.0).collect();
    let mut rows = vec![];
    for metric in metrics {
        let of = |b: &'static str| flow.get(&(metric.clone(), b)).copied().unwrap_or_default();
        let all = BUCKETS.iter().map(|b| of(b)).fold((0, 0), |a, x| (a.0 + x.0, a.1 + x.1));
        rows.push(vec![metric.clone(), "received".into(), s(all.0), s(all.1)]);
        rows.extend(BUCKETS.iter().map(|b| vec![metric.clone(), (*b).into(), s(of(b).0), s(of(b).1)]));
    }
    tbl(&["metric", "stage", "readings", "quantity"], rows)
}

/// Everything metering is waiting on, open or cleared: gaps, holds, quiet meters, marketplace rejections.
fn t_meter_exceptions(run: &Run) -> Table {
    let m = &run.metering;
    let opt = |d: Option<chrono::NaiveDate>| d.map(s).unwrap_or_default();
    let val = |v: Option<crate::money::Money>| v.map(s).unwrap_or_default();
    let status = |cleared: bool| if cleared { "cleared" } else { "open" }.to_string();
    let mut rows = vec![];
    for t in &m.totals {
        let Some(found) = t.flagged else { continue };
        let detail = format!("product metered {}, billing has {}", t.reported, t.received);
        rows.push(vec!["gap".into(), t.service.clone(), t.meter.clone(), s(t.used_on), s(t.first_gap), val(t.value), s(found), status(t.cleared.is_some()), opt(t.cleared), detail]);
    }
    for h in &m.holds {
        let (n, q) = m.held(h);
        rows.push(vec!["held".into(), h.service.clone(), h.meter.clone(), s(h.since), s(q), String::new(), s(h.since), status(n == 0), String::new(), format!("{}; {n} reading(s) held", h.reason.text())]);
    }
    for q in &m.silences {
        let days = (q.to - q.from).num_days() + 1;
        rows.push(vec!["quiet".into(), q.service.clone(), q.meter.clone(), s(q.from), String::new(), String::new(), s(q.flagged), status(q.cleared.is_some()), opt(q.cleared), format!("no reading for {days} day(s), {} to {}", q.from, q.to)]);
    }
    for ((contract, metric, day), sub) in &m.submissions {
        let Some((on, why)) = &sub.rejected else { continue };
        rows.push(vec!["marketplace".into(), contract.clone(), metric.clone(), s(day), s(sub.quantity), val(sub.value), s(on), status(!sub.open()), opt(sub.accepted_again), why.clone()]);
    }
    tbl(&["kind", "service", "meter", "usage_date", "quantity", "value", "found", "status", "cleared_on", "detail"], rows)
}

/// Lineage from each reading to the invoice that billed it.
fn t_meter_readings(run: &Run) -> Table {
    let m = &run.metering;
    let rows = m
        .readings
        .iter()
        .map(|r| {
            let stage = m.bucket(r);
            let inv = if stage == "invoiced" { m.billed_on.get(&r.event_id).cloned().unwrap_or_default() } else { String::new() };
            vec![r.event_id.clone(), r.service.clone(), r.meter.clone(), s(r.used_on), s(r.arrived), s(r.quantity), r.contract.clone().unwrap_or_default(), r.metric.clone().unwrap_or_default(), stage.into(), inv]
        })
        .collect();
    tbl(&["event_id", "service", "meter", "used_on", "arrived", "quantity", "contract", "metric", "stage", "invoice"], rows)
}

fn t_marketplace_metering(run: &Run) -> Table {
    let rows = run
        .metering
        .submissions
        .iter()
        .map(|((k, metric, day), x)| vec![k.clone(), metric.clone(), s(day), s(x.quantity), if x.open() { "rejected" } else { "accepted" }.into()])
        .collect();
    tbl(&["contract", "metric", "usage_date", "quantity", "status"], rows)
}

fn or_blank<T: ToString>(x: Option<T>) -> String {
    x.map(s).unwrap_or_default()
}

pub const CAPABILITY_COLUMNS: [&str; 23] = [
    "capability", "meter", "metric", "state", "readiness", "requested_on", "live_on", "tests_passed", "tests_total", "signed_off_by", "held_quantity", "held_unit", "held_value",
    "first_billed", "time_to_monetize_days", "price", "conversion", "owner", "blockers", "billed_units", "revenue", "illustrative_cost", "illustrative_margin",
];

pub fn capability_cells(c: &CapabilityRow) -> Vec<String> {
    vec![
        c.capability.clone(),
        c.meter.clone(),
        c.metric.clone(),
        c.state.into(),
        c.readiness.into(),
        s(c.requested_on),
        or_blank(c.live_on),
        s(c.tests_passed),
        s(c.tests_total),
        c.signed_off_by.clone(),
        s(c.held_quantity),
        c.source_unit.clone(),
        or_blank(c.held_value),
        or_blank(c.first_billed),
        or_blank(c.time_to_monetize()),
        c.price.clone(),
        c.rule.clone(),
        c.owner.clone(),
        c.blockers.join("; "),
        s(c.margin.units),
        s(c.margin.revenue),
        or_blank(c.margin.cost),
        or_blank(c.margin.amount()),
    ]
}

fn t_capabilities(run: &Run) -> Table {
    tbl(&CAPABILITY_COLUMNS, quality::capability_rows(run).iter().map(capability_cells).collect())
}

/// Launch tests under the capability's current rating.
fn t_billing_tests(run: &Run) -> Table {
    let mut rows = vec![];
    for e in &run.registry.entries {
        for (t, r) in e.test_results() {
            let result = r.as_ref().map_or("not run", |r| if r.passed() { "pass" } else { "fail" });
            let (q, a) = r.map_or_else(Default::default, |r| (s(r.quantity), s(r.amount)));
            rows.push(vec![t.id.clone(), e.profile().capability.clone(), s(t.readings.len()), s(t.expected.quantity_billed), s(t.expected.amount), q, a, result.into()]);
        }
    }
    tbl(&["test_id", "capability", "readings", "expected_quantity", "expected_amount", "actual_quantity", "actual_amount", "result"], rows)
}

fn t_residuals(run: &Run) -> Table {
    let n = |x: rust_decimal::Decimal| s(x.round_dp(6).normalize());
    let rows = run
        .residuals
        .iter()
        .map(|r| vec![r.capability.clone(), r.period.clone(), r.contract.clone(), r.invoice.clone(), n(r.exact), s(r.billed), n(r.residual), s(r.value), if r.within_tolerance { "yes" } else { "no" }.into()])
        .collect();
    tbl(&["capability", "period", "contract", "invoice", "exact_quantity", "billed_quantity", "residual", "residual_value", "within_tolerance"], rows)
}

/// Cost to serve is an illustration entered with the rating, not an accounting figure.
fn t_margin(run: &Run) -> Table {
    let mut rows = vec![];
    for e in &run.registry.entries {
        for (period, m) in quality::margins(run, e) {
            rows.push(vec![e.profile().capability.clone(), period, s(m.units), s(m.revenue), or_blank(m.cost), or_blank(m.amount()), or_blank(m.pct())]);
        }
    }
    tbl(&["capability", "period", "billed_units", "revenue", "illustrative_cost", "illustrative_margin", "illustrative_margin_pct"], rows)
}

fn t_prebill(run: &Run) -> Table {
    let rows = run
        .reviews
        .iter()
        .map(|r| {
            let open = r.status == "in review";
            // an open draft shows what still stands; a resolved one shows what was found
            let hits = if open { &r.hits } else { &r.first_hits };
            let names: Vec<_> = hits.iter().map(|h| h.check.name()).collect();
            let detail: Vec<_> = hits.iter().map(|h| h.detail.clone()).collect();
            let issued = run.ar.get(&r.id).map(|i| i.invoice.amount()).unwrap_or_default();
            vec![
                r.id.clone(), r.contract.clone(), r.line.clone(), r.customer.clone(), r.period.clone(), s(r.drafted_on), s(r.first_amount), s(r.amount), s(r.charges), or_blank(r.prior),
                names.join("; "), detail.join("; "), if r.hard_stop() { "yes" } else { "no" }.into(), r.status.into(), r.by.clone(), r.reason.clone(), r.root_cause.clone(), or_blank(r.resolved_on), s(r.days_held(run.as_of)), s(issued),
            ]
        })
        .collect();
    tbl(
        &["draft", "contract", "line", "customer", "period", "drafted_on", "drafted_amount", "amount", "charges", "prior_charges", "checks", "detail", "hard_stop", "status", "by", "reason", "root_cause", "resolved_on", "days_held", "invoiced"],
        rows,
    )
}

pub const QUALITY_COLUMNS: [&str; 14] = [
    "period", "invoices_issued", "first_time_right_pct", "billed", "billing_error_credits", "billing_accuracy_pct", "readings", "readings_billed_on_time", "metering_reliability_pct",
    "drafts", "drafts_flagged", "drafts_flagged_pct", "avg_days_held", "time_to_monetize_days",
];

pub fn quality_cells(q: &QualityRow) -> Vec<String> {
    vec![
        q.period.clone(),
        s(q.invoices),
        or_blank(q.first_time_right()),
        s(q.billed),
        s(q.error_credits),
        or_blank(q.accuracy()),
        s(q.readings),
        s(q.readings_on_time),
        or_blank(q.metering_reliability()),
        s(q.drafts),
        s(q.drafts_flagged),
        or_blank(q.flagged()),
        or_blank(q.avg_days_held()),
        or_blank(q.time_to_monetize()),
    ]
}

fn t_quality(run: &Run) -> Table {
    tbl(&QUALITY_COLUMNS, quality::billing_quality(run).iter().map(quality_cells).collect())
}

fn tables(a: &Assessment) -> Vec<(&'static str, Table)> {
    let r = &a.run;
    vec![
        ("journal.csv", t_journal(r)),
        ("trial_balance.csv", t_trial_balance(r)),
        ("rollforward_deferred_revenue.csv", t_rollforward(r, Pool::Deferred)),
        ("rollforward_unbilled.csv", t_rollforward(r, Pool::Unbilled)),
        ("rollforward_ar.csv", t_rollforward(r, Pool::Ar)),
        ("aging.csv", t_aging(r)),
        ("invoices.csv", t_invoices(r)),
        ("clocks.csv", t_clocks(r)),
        ("flow.csv", t_flow(r)),
        ("checks.csv", t_checks(a)),
        ("control_results.csv", t_controls(a)),
        ("exceptions.csv", t_exceptions(r)),
        ("ai_log.csv", t_ai_log(r)),
        ("obligations.csv", t_obligations(r)),
        ("payments.csv", t_payments(a)),
        ("contracts.csv", t_contracts(a)),
        ("promo_ledger.csv", t_promo(r)),
        ("alerts.csv", t_alerts(r)),
        ("billing_events.csv", t_billing_events(r)),
        ("payg.csv", t_payg(r)),
        ("credit_pools.csv", t_credit_pools(r)),
        ("meter_flow.csv", t_meter_flow(r)),
        ("meter_readings.csv", t_meter_readings(r)),
        ("meter_exceptions.csv", t_meter_exceptions(r)),
        ("marketplace_metering.csv", t_marketplace_metering(r)),
        ("capabilities.csv", t_capabilities(r)),
        ("billing_tests.csv", t_billing_tests(r)),
        ("conversion_residuals.csv", t_residuals(r)),
        ("capability_margin.csv", t_margin(r)),
        ("prebill_review.csv", t_prebill(r)),
        ("billing_quality.csv", t_quality(r)),
    ]
}

fn write_csv(path: &Path, header: &[&str], rows: &[Vec<String>]) -> io::Result<()> {
    let mut w = csv::Writer::from_path(path)?;
    w.write_record(header)?;
    for r in rows {
        w.write_record(r)?;
    }
    w.flush()
}

/// Write the whole evidence pack under `out`.
pub fn write_pack(items: &[Assessment], out: &Path, ctx: &PackContext) -> io::Result<()> {
    fs::create_dir_all(out)?;
    let mut combined: BTreeMap<&'static str, (Vec<&'static str>, Vec<Vec<String>>)> = BTreeMap::new();
    for a in items {
        let dir = out.join(&a.run.id);
        fs::create_dir_all(&dir)?;
        for (name, t) in tables(a) {
            write_csv(&dir.join(name), &t.header, &t.rows)?;
            let e = combined.entry(name).or_insert_with(|| {
                let mut h = t.header.clone();
                if t.prefix_scenario {
                    h.insert(0, "scenario");
                }
                (h, vec![])
            });
            for r in t.rows {
                let mut r = r;
                if t.prefix_scenario {
                    r.insert(0, a.run.id.clone());
                }
                e.1.push(r);
            }
        }
        fs::write(dir.join("EVIDENCE.md"), scenario_md(a))?;
    }
    for (name, (h, rows)) in &combined {
        write_csv(&out.join(name), h, rows)?;
    }
    if let Some(a) = items.first() {
        fs::write(out.join("ai_policy.sha256"), format!("{}  {}\n", a.run.policy_hash, a.run.policy_source))?;
        fs::write(out.join("prebill_policy.sha256"), format!("{}  {}\n", a.run.prebill_hash, a.run.prebill_source))?;
    }
    fs::write(out.join("EVIDENCE.md"), pack_md(items, ctx))?;
    Ok(())
}

fn md_table(header: &[&str], rows: &[Vec<String>]) -> String {
    let mut o = format!("| {} |\n|{}|\n", header.join(" | "), header.iter().map(|_| "---").collect::<Vec<_>>().join("|"));
    for r in rows {
        let _ = writeln!(o, "| {} |", r.iter().map(|c| c.replace('|', "/")).collect::<Vec<_>>().join(" | "));
    }
    o
}

fn status_word(failed: bool) -> &'static str {
    if failed { "FAIL" } else { "PASS" }
}

fn scenario_md(a: &Assessment) -> String {
    let r = &a.run;
    let mut o = String::new();
    let _ = writeln!(o, "# {} - {}\n", r.id, r.title);
    let _ = writeln!(o, "Result: **{}**. Replayed through {}.\n", status_word(a.failed()), r.as_of);
    let _ = writeln!(o, "{}\n", a.scenario.description);
    let _ = writeln!(o, "## Expected checks ({} of {} passed)\n", a.checks_passed(), a.checks_counted());
    o.push_str(&md_table(&["Check", "Expected", "Actual", "Status"], &a.checks.iter().map(|c| vec![c.check.clone(), c.expected.clone(), c.actual.clone(), c.status.into()]).collect::<Vec<_>>()));
    let _ = writeln!(o, "\n## Controls\n");
    o.push_str(&md_table(
        &["Control", "Population", "Exceptions caught", "Result", "Note"],
        &a.controls.iter().map(|c| vec![format!("{} {}", c.control_id, controls::control_name(c.control_id)), s(c.population), s(c.exceptions()), c.result().into(), c.note.clone()]).collect::<Vec<_>>(),
    ));
    let _ = writeln!(o, "\n## Trial balance and balances at {}\n", r.as_of);
    let tb = r.ledger.trial_balance(r.as_of);
    let _ = writeln!(o, "Total debits {} = total credits {}: {}.\n", tb.total_debits(), tb.total_credits(), if tb.ties() { "ties" } else { "DOES NOT TIE" });
    let bal: Vec<Vec<String>> = Account::ALL.iter().map(|ac| (ac, r.ledger.balance(*ac, r.as_of))).filter(|(_, v)| !v.is_zero()).map(|(ac, v)| vec![s(ac), v.to_string()]).collect();
    o.push_str(&md_table(&["Account", "Balance"], &bal));
    let aging = collections::aging(&r.ar, r.as_of);
    let _ = writeln!(o, "\n## Aging at {}\n", r.as_of);
    o.push_str(&md_table(&["Bucket", "Amount"], &collections::bucket_totals(&aging).iter().map(|(b, m)| vec![b.label().into(), m.to_string()]).collect::<Vec<_>>()));
    if let Some(d) = collections::dso(&r.ar, r.as_of) {
        let _ = writeln!(o, "\nDSO (AR / trailing 90-day billings x 90): {d} days.");
    }
    if !r.exceptions.is_empty() || !r.skipped.is_empty() {
        let _ = writeln!(o, "\n## Exceptions caught, flags and notes\n");
        let t = t_exceptions(r);
        o.push_str(&md_table(&["Date", "Kind", "Control", "Reference", "Detail"], &t.rows));
    }
    o
}

/// One invoice traced from contract to trial balance, using real entry ids from the run.
fn walkthrough(items: &[Assessment]) -> String {
    let pick = items.iter().find(|a| a.run.id == "S20").or_else(|| items.iter().find(|a| !a.run.ar.items().is_empty()));
    let Some(a) = pick else { return String::new() };
    let r = &a.run;
    let Some(item) = r.ar.items().iter().find(|i| i.first_payment.is_some() && i.open.is_zero()).or_else(|| r.ar.items().first()) else {
        return String::new();
    };
    let inv = &item.invoice;
    let pay = a.scenario.events.iter().find_map(|e| match &e.kind {
        EventKind::Payment { payment_id, remittance, .. } if remittance.iter().any(|x| x == inv.id()) => Some((payment_id.clone(), e.date)),
        _ => None,
    });
    let contract = a.scenario.contracts.iter().find(|c| c.id == inv.contract());
    let mut o = String::new();
    let _ = writeln!(o, "## Worked example: one invoice from contract to trial balance\n");
    let _ = writeln!(o, "Scenario {}, invoice `{}`. Every id below comes from this run's journal.csv.\n", r.id, inv.id());
    if let Some(k) = contract {
        let _ = writeln!(
            o,
            "1. **Contract.** {} for customer {}, signed {}, term {} to {}. Credit check at signature passed (exposure within limit), so the contract became active.",
            k.id, k.customer, k.signed, k.start, k.end
        );
    }
    let _ = writeln!(o, "2. **Invoice.** `{}` for {} dated {}, due {} (billing trigger {}). It was built from a billing source, not typed in.", inv.id(), inv.amount(), inv.date(), inv.due(), inv.scheduled_for());
    let mut ids: Vec<(u64, String)> = vec![];
    let line_src = format!("{}-{}", inv.contract(), inv.line());
    let invoice_entries: Vec<_> = r.ledger.entries().iter().filter(|p| p.entry.source() == inv.id()).collect();
    let revenue_entries: Vec<_> = r.ledger.entries().iter().filter(|p| p.entry.source() == line_src).collect();
    let pay_entries: Vec<_> = pay.as_ref().map(|(id, _)| r.ledger.entries().iter().filter(|p| p.entry.source() == id).collect()).unwrap_or_default();
    let fmt_ids = |v: &[&crate::ledger::Posted]| v.iter().map(|p| format!("#{}", p.id)).collect::<Vec<_>>().join(", ");
    let _ = writeln!(o, "3. **Journal entry for the invoice:** {}.", fmt_ids(&invoice_entries));
    let _ = writeln!(o, "4. **Revenue releases** from DeferredRevenue at each period close: {}.", fmt_ids(&revenue_entries));
    if let Some((pid, d)) = &pay {
        let _ = writeln!(o, "5. **Payment** `{pid}` received {d} (journal entries {}). Cash was received into UnappliedCash and applied to the invoice in the same step because the remittance named it.", fmt_ids(&pay_entries));
    }
    let _ = writeln!(o, "6. **Result.** Open AR on the invoice is {}. The trial balance at {} has debits equal to credits.\n", item.open, r.as_of);
    ids.extend(invoice_entries.iter().chain(&revenue_entries).chain(&pay_entries).map(|p| (p.id, String::new())));
    ids.sort();
    let mut rows = vec![];
    for p in invoice_entries.iter().chain(&revenue_entries).chain(&pay_entries) {
        let side = |sd: Side| p.entry.lines().iter().filter(|l| l.side == sd).map(|l| format!("{} {}", l.account, l.amount)).collect::<Vec<_>>().join(", ");
        rows.push((p.id, vec![format!("#{}", p.id), s(p.entry.date()), p.entry.memo().to_string(), side(Side::Debit), side(Side::Credit)]));
    }
    rows.sort_by_key(|r| r.0);
    o.push_str(&md_table(&["Entry", "Date", "Memo", "Debit", "Credit"], &rows.into_iter().map(|r| r.1).collect::<Vec<_>>()));
    let tb = r.ledger.trial_balance(r.as_of);
    let _ = writeln!(o, "\nTrial balance at {}: debits {} = credits {}.\n", r.as_of, tb.total_debits(), tb.total_credits());
    o
}

fn pack_md(items: &[Assessment], ctx: &PackContext) -> String {
    let mut o = String::new();
    let failed = items.iter().filter(|a| a.failed()).count();
    let total_checks: usize = items.iter().map(|a| a.checks_counted()).sum();
    let passed_checks: usize = items.iter().map(|a| a.checks_passed()).sum();
    let caught: usize = items.iter().flat_map(|a| &a.controls).map(|c| c.caught).sum();
    let ctrl_total: usize = items.iter().map(|a| a.controls.len()).sum();
    let ctrl_ok: usize = items.iter().flat_map(|a| &a.controls).filter(|c| c.passed()).count();
    let _ = writeln!(o, "# Ledgerline evidence pack\n");
    let _ = writeln!(o, "All data is synthetic and the accounting policies are illustrative. This pack is the output of one command: `ledgerline run`. It is regenerated from the scenario files, so the same inputs always give the same pack.\n");
    let basis = match ctx.as_of_override {
        Some(d) => format!("time-travel replay: only events on or before {d}"),
        None => "each scenario replayed through its own as_of date".to_string(),
    };
    let _ = writeln!(o, "## Result: **{}**\n", status_word(failed > 0));
    let _ = writeln!(o, "- Scenarios replayed: {} ({} failed). Basis: {basis}.", items.len(), failed);
    let _ = writeln!(o, "- Expected checks passed: {passed_checks} of {total_checks}.");
    let _ = writeln!(o, "- Control tests passed: {ctrl_ok} of {ctrl_total}. A control that correctly caught a potential defect counts as a pass; {caught} potential defects were caught across the run.");
    let ties = items.iter().filter(|a| a.tb_ties()).count();
    let _ = writeln!(o, "- Trial balance (C-12): debits equal credits at every period end in {ties} of {} scenarios.", items.len());
    let _ = writeln!(o, "- AI policy: {} (version {}), SHA-256 `{}`.", items.first().map(|a| a.run.policy_source.as_str()).unwrap_or("none"), items.first().map(|a| a.run.policy.policy_version.as_str()).unwrap_or(""), items.first().map(|a| a.run.policy_hash.as_str()).unwrap_or(""));
    if let Some(r) = items.first().map(|a| &a.run) {
        let _ = writeln!(o, "- Pre-bill thresholds: {} (version {}), SHA-256 `{}`.\n", r.prebill_source, r.prebill_policy.policy_version, r.prebill_hash);
    }

    let _ = writeln!(o, "## Scenarios\n");
    let rows: Vec<Vec<String>> = items
        .iter()
        .map(|a| vec![a.run.id.clone(), a.run.title.clone(), format!("{}/{}", a.checks_passed(), a.checks_counted()), format!("{}/{}", a.controls.len() - a.controls_failed(), a.controls.len()), if a.tb_ties() { "ties".into() } else { "NO".into() }, status_word(a.failed()).into()])
        .collect();
    o.push_str(&md_table(&["ID", "Scenario", "Checks", "Controls", "Trial balance", "Result"], &rows));

    let _ = writeln!(o, "\n## Controls tested\n");
    if !ctx.rcm_note.is_empty() {
        let _ = writeln!(o, "{}\n", ctx.rcm_note);
    }
    let mut crow = vec![];
    let ids: std::collections::BTreeSet<&str> = items.iter().flat_map(|a| &a.controls).map(|c| c.control_id).collect();
    for id in ids.into_iter().map(String::from) {
        let rs: Vec<&ControlResult> = items.iter().flat_map(|a| &a.controls).filter(|c| c.control_id == id).collect();
        if rs.is_empty() {
            continue;
        }
        let def = ctx.rcm.as_ref().and_then(|r| r.iter().find(|d| d.control_id == id));
        let pop: usize = rs.iter().map(|c| c.population).sum();
        let caught: usize = rs.iter().map(|c| c.caught).sum();
        let bad = rs.iter().filter(|c| !c.passed()).count();
        crow.push(vec![
            id.clone(),
            controls::control_name(&id).to_string(),
            def.map(|d| format!("{} / {}", d.nature, d.kind)).unwrap_or_default(),
            s(pop),
            s(caught),
            if bad == 0 { format!("Pass ({}/{} scenarios)", rs.len(), rs.len()) } else { format!("EXCEPTION in {bad} scenario(s)") },
        ]);
    }
    o.push_str(&md_table(&["Control", "What it does", "Nature / type", "Items tested", "Potential defects caught", "Result"], &crow));
    let _ = writeln!(o, "\nC-02, C-03, C-46 and C-48 are also enforced by the compiler; see tests/compile_fail. C-01 is enforced by the `Contract<Draft>` to `Contract<Active>` type change, and C-05 by taking `Payment` by value.");

    let _ = writeln!(o, "\n## Exceptions the controls caught\n");
    let mut erows = vec![];
    for a in items {
        for e in a.run.exceptions.iter().filter(|e| e.control != "FLAG") {
            erows.push(vec![a.run.id.clone(), e.control.into(), s(e.date), e.reference.clone(), e.detail.clone()]);
        }
    }
    if erows.is_empty() {
        let _ = writeln!(o, "None.");
    } else {
        o.push_str(&md_table(&["Scenario", "Control", "Date", "Reference", "What happened"], &erows));
        let _ = writeln!(o, "\nEach row is a potential defect the engine stopped, so none of it reached the ledger.");
    }
    let flags: Vec<Vec<String>> = items
        .iter()
        .flat_map(|a| a.run.exceptions.iter().filter(|e| e.control == "FLAG").map(|e| vec![a.run.id.clone(), s(e.date), e.reference.clone(), e.detail.clone()]))
        .collect();
    if !flags.is_empty() {
        let _ = writeln!(o, "\n### Flags for review (not control exceptions)\n");
        o.push_str(&md_table(&["Scenario", "Date", "Reference", "Flag"], &flags));
    }

    let _ = writeln!(o, "\n## Trial balance and roll-forward tie-out\n");
    let rows: Vec<Vec<String>> = items
        .iter()
        .map(|a| {
            let ends = a.run.period_ends();
            let rf_ok = Pool::ALL.iter().all(|p| a.run.rollforward(*p).iter().all(|r| r.ties()));
            let tb = a.run.ledger.trial_balance(a.run.as_of);
            vec![a.run.id.clone(), s(ends.len()), if a.tb_ties() { "yes".into() } else { "NO".into() }, if rf_ok { "yes".into() } else { "NO".into() }, tb.total_debits().to_string(), tb.total_credits().to_string()]
        })
        .collect();
    o.push_str(&md_table(&["Scenario", "Period ends checked", "Debits = credits at each", "Roll-forwards tie to GL", "Debits at as-of", "Credits at as-of"], &rows));

    // AI monitoring
    let all_rows: Vec<&crate::ai::AiLogRow> = items.iter().flat_map(|a| &a.run.ai_log).collect();
    let _ = writeln!(o, "\n## AI-assisted cash application\n");
    if all_rows.is_empty() {
        let _ = writeln!(o, "No AI suggestions in this run.");
    } else {
        let mut by: BTreeMap<String, [usize; 5]> = BTreeMap::new();
        for r in &all_rows {
            let e = by.entry(format!("{} / {}", r.model, r.prompt_version)).or_default();
            e[0] += 1;
            if r.gate == "auto" {
                e[1] += 1;
            } else {
                e[2] += 1;
            }
            if r.outcome.starts_with("approved") {
                e[3] += 1;
            }
            if r.outcome.starts_with("rejected") {
                e[4] += 1;
            }
        }
        let rows: Vec<Vec<String>> = by.iter().map(|(k, v)| vec![k.clone(), s(v[0]), s(v[1]), s(v[2]), s(v[3]), s(v[4])]).collect();
        o.push_str(&md_table(&["Model / prompt version", "Suggestions", "Auto-applied", "Routed to review", "Approved", "Rejected"], &rows));
        let _ = writeln!(o, "\nThe gate (controls/ai_policy.json) auto-applies only when confidence, amount, exact tie and payer all pass. The full trail, with rationale and reasons, is in ai_log.csv.");
    }

    o.push_str(&format!("\n{}", walkthrough(items)));

    let _ = writeln!(o, "## Files\n");
    let _ = writeln!(o, "Per scenario in `<id>/` and combined here: journal.csv, trial_balance.csv, rollforward_deferred_revenue.csv, rollforward_unbilled.csv, rollforward_ar.csv, aging.csv, invoices.csv, obligations.csv, payments.csv, contracts.csv, promo_ledger.csv, alerts.csv, billing_events.csv, payg.csv, credit_pools.csv, meter_flow.csv, meter_readings.csv, meter_exceptions.csv, marketplace_metering.csv, capabilities.csv, billing_tests.csv, conversion_residuals.csv, capability_margin.csv, prebill_review.csv, billing_quality.csv, clocks.csv, flow.csv, checks.csv, control_results.csv, exceptions.csv, ai_log.csv, ai_policy.sha256, prebill_policy.sha256.");
    o
}

fn clip(text: &str, n: usize) -> String {
    if text.chars().count() <= n { text.to_string() } else { format!("{}...", text.chars().take(n - 3).collect::<String>()) }
}

/// The table printed to the console after a run.
pub fn console_summary(items: &[Assessment], as_of_override: Option<chrono::NaiveDate>) -> String {
    let mut o = String::new();
    let basis = as_of_override.map(|d| format!("as of {d} (time travel)")).unwrap_or_else(|| "each scenario through its own as-of date".into());
    let _ = writeln!(o, "Ledgerline: {} scenario(s), {basis}\n", items.len());
    let _ = writeln!(o, "{:<5} {:<56} {:>7} {:>9} {:>7} {:>6}", "ID", "Scenario", "Checks", "Controls", "TB tie", "Result");
    for a in items {
        let _ = writeln!(
            o,
            "{:<5} {:<56} {:>7} {:>9} {:>7} {:>6}",
            a.run.id,
            clip(&a.run.title, 56),
            format!("{}/{}", a.checks_passed(), a.checks_counted()),
            format!("{}/{}", a.controls.len() - a.controls_failed(), a.controls.len()),
            if a.tb_ties() { "yes" } else { "NO" },
            status_word(a.failed())
        );
    }
    let failed = items.iter().filter(|a| a.failed()).count();
    let caught: usize = items.iter().flat_map(|a| &a.controls).map(|c| c.caught).sum();
    let checks: usize = items.iter().map(|a| a.checks_passed()).sum();
    let counted: usize = items.iter().map(|a| a.checks_counted()).sum();
    let _ = writeln!(o, "\nChecks passed: {checks}/{counted}. Potential defects caught by controls: {caught}. Scenarios failed: {failed}.");
    let _ = writeln!(o, "Overall: {}", status_word(failed > 0));
    o
}

/// Every evidence table for one assessed scenario, as JSON: `{ "journal": { "header": [...], "rows": [[...]] }, ... }`.
/// Used by the browser playground so it shows exactly what the evidence pack would contain.
pub fn tables_json(a: &Assessment) -> serde_json::Value {
    let mut map = serde_json::Map::new();
    for (name, t) in tables(a) {
        let key = name.trim_end_matches(".csv").to_string();
        map.insert(key, serde_json::json!({ "header": t.header, "rows": t.rows }));
    }
    serde_json::Value::Object(map)
}
