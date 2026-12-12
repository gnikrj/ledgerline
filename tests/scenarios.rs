//! Runs every scenarios/*.json (plus the fixture copy of S01) through the engine and asserts
//! the expected checks, the trial balance tie (C-12), roll-forward ties (C-08), and that no
//! control has a real failure.

use chrono::NaiveDate;
use ledgerline::ai::AiPolicy;
use ledgerline::engine::{Pool, RunOptions};
use ledgerline::money::Money;
use ledgerline::report::{self, Assessment};
use ledgerline::scenario::{EventKind, Scenario};
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn d(s: &str) -> NaiveDate {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
}

fn options() -> RunOptions {
    let mut o = RunOptions::with_default_policy();
    let path = root().join("controls").join("ai_policy.json");
    if path.exists() {
        let (p, h) = AiPolicy::load(&path).expect("policy loads");
        o.policy = p;
        o.policy_hash = h;
        o.policy_source = "controls/ai_policy.json".into();
    }
    o
}

fn all_scenarios() -> Vec<Scenario> {
    let mut v = Scenario::load_dir(&root().join("scenarios")).expect("scenarios load");
    v.push(Scenario::load(&root().join("tests/fixtures/S01.json")).expect("fixture loads"));
    v
}

fn inline(json: &str) -> Scenario {
    Scenario::from_json(json).expect("inline scenario is valid")
}

fn assert_sound(a: &Assessment) {
    let id = &a.run.id;
    for c in &a.checks {
        assert!(!c.failed(), "{id}: check '{}' expected {} but got {}", c.check, c.expected, c.actual);
    }
    for c in &a.controls {
        assert!(c.passed(), "{id}: control {} failed: {}", c.control_id, c.note);
    }
    for (label, end) in a.run.period_ends() {
        assert!(a.run.ledger.trial_balance(end).ties(), "{id}: trial balance does not tie at {label}");
    }
    for pool in Pool::ALL {
        for row in a.run.rollforward(pool) {
            assert!(row.ties(), "{id}: {} roll-forward {} does not tie", pool.name(), row.label);
        }
    }
}

#[test]
fn every_scenario_passes_all_checks_and_controls() {
    let opts = options();
    let scenarios = all_scenarios();
    assert!(scenarios.len() >= 2);
    for sc in &scenarios {
        let a = report::assess(sc, &opts);
        assert!(!a.checks.is_empty(), "{} has no expected checks", sc.id);
        assert_sound(&a);
        assert!(!a.failed());
    }
}

#[test]
fn ratable_schedules_sum_exactly_to_contract_value() {
    let opts = options();
    for sc in all_scenarios() {
        let a = report::assess(&sc, &opts);
        let last_close = a.run.closed.iter().map(|p| p.end).max();
        for o in a.run.obligations.iter().filter(|o| o.is_ratable()) {
            assert!(o.posted <= o.allocated, "{}-{} over-recognized", o.contract, o.line);
            if last_close.is_some_and(|c| c >= o.end) {
                assert_eq!(o.posted, o.allocated, "{}: {}-{} drifted", sc.id, o.contract, o.line);
            }
        }
    }
}

#[test]
fn allocations_never_exceed_what_was_billed_in_total() {
    // SSP reallocation changes revenue allocation only; total allocated equals total fixed price.
    let a = report::assess(&Scenario::load(&root().join("scenarios/S15.json")).unwrap(), &options());
    let allocated: Money = a.run.obligations.iter().map(|o| o.allocated).sum();
    assert_eq!(allocated, Money::parse("120000.00"));
}

#[test]
fn ai_log_has_one_row_per_suggestion_with_audit_fields() {
    let opts = options();
    for id in ["S18", "S19"] {
        let sc = Scenario::load(&root().join(format!("scenarios/{id}.json"))).unwrap();
        let suggestions = sc.events.iter().filter(|e| matches!(e.kind, EventKind::AiSuggestion { .. })).count();
        let a = report::assess(&sc, &opts);
        assert_eq!(a.run.ai_log.len(), suggestions, "{id}");
        for r in &a.run.ai_log {
            assert!(!r.model.is_empty() && !r.prompt_version.is_empty() && !r.rationale.is_empty() && !r.outcome.is_empty());
            if r.gate == "review" {
                assert!(!r.reasons.is_empty(), "{id}: routed suggestion needs reasons");
            }
        }
    }
}

#[test]
fn time_travel_replays_only_events_up_to_the_date() {
    let sc = Scenario::load(&root().join("tests/fixtures/S01.json")).unwrap();
    let mut opts = options();
    opts.as_of = Some(d("2026-01-31"));
    let a = report::assess(&sc, &opts);
    let bal = |acct, on| a.run.ledger.balance(acct, d(on));
    use ledgerline::ledger::Account::*;
    assert_eq!(bal(DeferredRevenue, "2026-01-31"), Money::parse("114410.96"));
    assert_eq!(bal(Cash, "2026-01-31"), Money::ZERO);
    assert_eq!(a.run.ledger.balance(Cash, d("2026-12-31")), Money::ZERO, "the February payment was not replayed");
    assert_eq!(bal(AccountsReceivable, "2026-01-31"), Money::parse("120000.00"));
    // checks dated after the replay date are skipped, not failed
    assert!(a.checks.iter().any(|c| c.status == "Skipped"));
    assert!(!a.failed());
}

#[test]
fn credit_approval_releases_a_held_contract_and_bills_catch_up() {
    let sc = inline(
        r#"{ "id": "T1", "title": "t", "as_of": "2026-02-28",
          "customers": [{ "id": "C1", "name": "A", "credit_limit": "1000.00", "terms": "net 30" }],
          "contracts": [{ "id": "K1", "customer": "C1", "signed": "2026-01-05", "start": "2026-01-05", "end": "2027-01-04",
            "lines": [{ "id": "L1", "kind": "subscription", "amount": "5000.00", "billing": "annual_in_advance" }] }],
          "events": [
            { "date": "2026-01-10", "type": "provision", "contract": "K1" },
            { "date": "2026-02-10", "type": "credit_approve", "contract": "K1", "approved_by": "CFO" },
            { "date": "2026-02-28", "type": "close_period", "period": "2026-02" } ],
          "expected": [
            { "check": "contract_status", "contract": "K1", "value": "active" },
            { "check": "invoice_total", "invoice": "K1-L1-2026-01", "value": "5000.00" },
            { "check": "control_exceptions", "control": "C-01", "value": 1 } ] }"#,
    );
    let a = report::assess(&sc, &options());
    assert_sound(&a);
    // the held contract's provision event was skipped and logged
    assert!(a.run.skipped.iter().any(|(_, w)| w.contains("credit hold")));
    // billed on the approval date, with the billing lag visible in the clock
    let inv = a.run.ar.get("K1-L1-2026-01").unwrap();
    assert_eq!(inv.invoice.date(), d("2026-02-10"));
    assert_eq!(inv.invoice.scheduled_for(), d("2026-01-05"));
}

#[test]
fn usage_anomaly_is_flagged_after_two_prior_periods_but_still_invoiced() {
    let ev = |id: &str, date: &str, q: u64| format!(r#"{{ "date": "{date}", "type": "usage", "event_id": "{id}", "contract": "K1", "metric": "m", "quantity": {q} }}"#);
    let close = |date: &str, p: &str| format!(r#"{{ "date": "{date}", "type": "close_period", "period": "{p}" }}"#);
    let events = [
        ev("a", "2026-01-10", 100),
        close("2026-01-31", "2026-01"),
        ev("b", "2026-02-10", 100),
        close("2026-02-28", "2026-02"),
        ev("c", "2026-03-10", 1000),
        close("2026-03-31", "2026-03"),
    ]
    .join(",");
    let json = format!(
        r#"{{ "id": "T2", "title": "t", "as_of": "2026-03-31",
          "customers": [{{ "id": "C1", "name": "A", "credit_limit": "100000.00", "terms": "net 30" }}],
          "contracts": [{{ "id": "K1", "customer": "C1", "signed": "2026-01-01", "start": "2026-01-01", "end": "2026-12-31",
            "lines": [{{ "id": "L1", "kind": "usage", "metric": "m", "pricing": {{ "type": "flat", "unit_price": "1.00" }} }}] }}],
          "events": [{events}],
          "expected": [{{ "check": "invoice_total", "invoice": "K1-L1-2026-03", "value": "1000.00" }}] }}"#
    );
    let a = report::assess(&inline(&json), &options());
    assert_sound(&a);
    let flags: Vec<_> = a.run.exceptions.iter().filter(|e| e.control == "FLAG").collect();
    assert_eq!(flags.len(), 1, "{flags:?}");
    assert!(flags[0].reference.ends_with("2026-03"));
}

#[test]
fn a_policy_author_cannot_review_ai_decisions() {
    let sc = Scenario::load(&root().join("scenarios/S19.json")).unwrap();
    let mut opts = options();
    opts.policy.change_log.push(ledgerline::ai::PolicyChange {
        version: "x".into(),
        date: None,
        changed_by: "R. Lindqvist".into(),
        approved_by: Some("Controller".into()),
        change: String::new(),
    });
    let a = report::assess(&sc, &opts);
    assert_eq!(a.run.exceptions_for("C-17"), 1);
    // the refused approval leaves P-4001 unapplied, so the checks for S19 change; the control still passes
    assert!(a.controls.iter().find(|c| c.control_id == "C-17").unwrap().passed());
}

#[test]
fn monthly_modification_changes_only_unbilled_installments() {
    let sc = inline(
        r#"{ "id": "T3", "title": "t", "as_of": "2026-06-30",
          "customers": [{ "id": "C1", "name": "A", "credit_limit": "100000.00", "terms": "net 30" }],
          "contracts": [{ "id": "K1", "customer": "C1", "signed": "2026-01-01", "start": "2026-01-01", "end": "2026-06-30",
            "lines": [{ "id": "L1", "kind": "subscription", "amount": "6000.00", "billing": "monthly_in_advance" }] }],
          "events": [
            { "date": "2026-03-15", "type": "modify", "contract": "K1", "line": "L1", "new_amount": "7200.00", "effective": "2026-04-01" },
            { "date": "2026-03-31", "type": "close_period", "period": "2026-03" },
            { "date": "2026-06-30", "type": "close_period", "period": "2026-06" } ],
          "expected": [
            { "check": "invoice_total", "invoice": "K1-L1-2026-03", "value": "1000.00" },
            { "check": "invoice_total", "invoice": "K1-L1-2026-04", "value": "1200.00" },
            { "check": "invoice_total", "invoice": "K1-L1-2026-06", "value": "1200.00" },
            { "check": "account_balance", "account": "SubscriptionRevenue", "as_of": "2026-06-30", "value": "6600.00" },
            { "check": "account_balance", "account": "DeferredRevenue", "as_of": "2026-06-30", "value": "0.00" } ] }"#,
    );
    assert_sound(&report::assess(&sc, &options()));
}
