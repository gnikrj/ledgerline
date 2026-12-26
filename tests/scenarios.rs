//! Runs every scenarios/*.json (plus the fixture copy of S01) through the engine and asserts
//! the expected checks, the trial balance tie (C-12), roll-forward ties (C-08), and that no
//! control has a real failure.

use chrono::NaiveDate;
use ledgerline::ai::AiPolicy;
use ledgerline::engine::{Pool, RunOptions};
use ledgerline::money::Money;
use ledgerline::prebill::PrebillPolicy;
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
    (o.prebill, o.prebill_hash) = PrebillPolicy::load(&root().join("controls/prebill_policy.json")).expect("thresholds load");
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

// ---- consumption billing (DESIGN section 14) ----

fn run_id(id: &str) -> Assessment {
    let sc = Scenario::load(&root().join("scenarios").join(format!("{id}.json"))).expect("scenario loads");
    let a = report::assess(&sc, &options());
    assert_sound(&a);
    a
}

#[test]
fn trial_credits_post_nothing_and_stop_at_expiry() {
    let a = run_id("S21");
    let r = &a.run;
    // nothing in the GL came from the trial pool, and no invoice was issued for March
    assert!(r.ledger.entries().iter().all(|e| e.entry.source() != "K1-L1"));
    assert!(r.ar.get("K1-L2-2026-03").is_none());
    let drawn: Money = r.promo_ledger.iter().filter(|p| p.event == "drawn").map(|p| p.amount).sum();
    assert_eq!(drawn, Money::parse("300.00"));
    // usage after the expiry date drew nothing
    assert_eq!(r.ar.get("K1-L2-2026-04").unwrap().invoice.credit_applied(), Money::ZERO);
}

#[test]
fn thresholds_rise_after_each_paid_threshold_invoice() {
    let a = run_id("S23");
    let t: Vec<_> = a.run.thresholds.iter().map(|t| (t.date, t.threshold)).collect();
    assert_eq!(t, vec![(d("2026-09-05"), Money::parse("1000.00")), (d("2026-09-18"), Money::parse("5000.00"))]);
    for id in ["K1-L1-2026-09-S1", "K1-L1-2026-09-S2"] {
        let i = &a.run.ar.get(id).unwrap().invoice;
        assert_eq!(i.due(), i.date(), "card invoices are due on receipt");
    }
}

#[test]
fn failed_charge_suspends_after_grace_and_refuses_usage() {
    let a = run_id("S24");
    assert_eq!(a.run.suspended.get("C2"), Some(&d("2026-11-16")));
    let refused = a.run.skipped.iter().filter(|(_, why)| why.contains("suspended for non-payment")).count();
    assert_eq!(refused, 5);
    let k1 = a.run.failed_charges.iter().find(|f| f.invoice == "K1-L1-2026-10").unwrap();
    assert_eq!((k1.collected, k1.suspended), (Some(d("2026-11-06")), None));
}

#[test]
fn marketplace_short_payment_stays_in_ar_with_its_fee() {
    let a = run_id("S25");
    let r = &a.run;
    assert_eq!(r.ar.get("K1-L3-2026-03").unwrap().open, Money::parse("97.40"));
    assert_eq!(r.ar.get("K1-L2-2026-03").unwrap().open, Money::ZERO);
    let fee = r.marketplace_fees.iter().find(|f| f.invoice == "K1-L3-2026-03").unwrap();
    assert!(!fee.settled);
    // the end customer's 10,000 credit limit did not hold a 24,000 marketplace commit
    assert_eq!(r.status["K1"], "active");
}

#[test]
fn payer_switch_splits_the_month_between_payers() {
    let a = run_id("S26");
    let payer = |i: &str| a.run.payer[i];
    assert_eq!((payer("K1-L1-2026-07-S1"), payer("K1-L1-2026-07")), ("marketplace", "card"));
}

#[test]
fn spend_alerts_fire_once_per_level_and_never_cap_usage() {
    let a = run_id("S27");
    let spend: Vec<_> = a.run.alerts.iter().filter(|x| x.alert == "spend").map(|x| (x.date, x.pct)).collect();
    assert_eq!(
        spend,
        vec![
            (d("2026-10-17"), 50),
            (d("2026-10-26"), 75),
            (d("2026-10-31"), 90),
            (d("2026-11-17"), 50),
            (d("2026-11-26"), 75),
            (d("2026-11-28"), 90),
            (d("2026-11-29"), 100)
        ]
    );
    let credits: Vec<_> = a.run.alerts.iter().filter(|x| x.alert == "committed credits").map(|x| (x.date, x.pct)).collect();
    assert_eq!(credits, vec![(d("2026-10-26"), 50), (d("2026-11-08"), 75), (d("2026-11-15"), 90)]);
    // usage after the 100% alert was still accepted and billed
    assert!(a.run.usage_log.iter().any(|u| u.date == d("2026-11-30")));
}

#[test]
fn back_dated_plan_change_is_applied_prospectively() {
    let sc = inline(
        r#"{ "id": "T41", "title": "back-dated plan change", "as_of": "2026-03-01",
          "customers": [{ "id": "C1", "name": "Test", "credit_limit": "1000.00", "terms": "net 30" }],
          "contracts": [{ "id": "K1", "customer": "C1", "signed": "2026-02-01", "start": "2026-02-01", "end": "2026-12-31",
            "lines": [{ "id": "L1", "kind": "usage", "metric": "m", "pricing": { "type": "flat", "unit_price": "1.00" } }] }],
          "events": [
            { "date": "2026-02-05", "type": "usage", "event_id": "u1", "contract": "K1", "metric": "m", "quantity": 10 },
            { "date": "2026-02-10", "type": "change_plan", "contract": "K1", "line": "L1", "effective": "2026-02-01", "plan": "Pro", "pricing": { "type": "flat", "unit_price": "2.00" } },
            { "date": "2026-02-20", "type": "usage", "event_id": "u2", "contract": "K1", "metric": "m", "quantity": 10 },
            { "date": "2026-03-01", "type": "close_period", "period": "2026-02" } ],
          "expected": [
            { "check": "invoice_total", "invoice": "K1-L1-2026-02-S1", "value": "10.00" },
            { "check": "invoice_total", "invoice": "K1-L1-2026-02", "value": "20.00" },
            { "check": "control_exceptions", "control": "C-41", "value": 1 } ] }"#,
    );
    assert_sound(&report::assess(&sc, &options()));
}

#[test]
fn customer_sets_their_own_spend_alert_and_levels_restart() {
    let sc = inline(
        r#"{ "id": "T42", "title": "customer changes spend alert", "as_of": "2026-03-01",
          "customers": [{ "id": "C1", "name": "Test", "credit_limit": "0.00", "terms": "net 30", "payment_method": "card", "spend_alert": "100.00" }],
          "contracts": [{ "id": "K1", "customer": "C1", "signed": "2026-02-01", "start": "2026-02-01", "end": "2026-12-31",
            "lines": [{ "id": "L1", "kind": "usage", "metric": "m", "pricing": { "type": "flat", "unit_price": "1.00" } }] }],
          "events": [
            { "date": "2026-02-05", "type": "usage", "event_id": "u1", "contract": "K1", "metric": "m", "quantity": 60 },
            { "date": "2026-02-10", "type": "set_spend_alert", "customer": "C1", "amount": "400.00" },
            { "date": "2026-02-20", "type": "usage", "event_id": "u2", "contract": "K1", "metric": "m", "quantity": 250 },
            { "date": "2026-02-25", "type": "set_spend_alert", "customer": "C1", "amount": "0" },
            { "date": "2026-02-26", "type": "usage", "event_id": "u3", "contract": "K1", "metric": "m", "quantity": 500 },
            { "date": "2026-03-01", "type": "close_period", "period": "2026-02" } ],
          "expected": [
            { "check": "invoice_total", "invoice": "K1-L1-2026-02", "value": "810.00" } ] }"#,
    );
    let a = report::assess(&sc, &options());
    assert_sound(&a);
    let spend: Vec<_> = a.run.alerts.iter().map(|x| (x.date, x.pct, x.base.to_string())).collect();
    // $60 trips 50% of $100; the new $400 line starts fresh: $310 trips 50% and 75%; once turned off, nothing more fires
    assert_eq!(
        spend,
        vec![(d("2026-02-05"), 50, "100.00".to_string()), (d("2026-02-20"), 50, "400.00".to_string()), (d("2026-02-20"), 75, "400.00".to_string())]
    );
    assert_eq!(a.run.billing_log.iter().filter(|b| b.event == "spend alert set").count(), 2);
}

#[test]
fn held_usage_released_after_the_close_bills_in_the_next_period() {
    let sc = inline(
        r#"{ "id": "T43", "title": "service registered after its month closed", "as_of": "2026-04-01",
          "customers": [{ "id": "C1", "name": "Test", "credit_limit": "1000.00", "terms": "net 30" }],
          "meters": [{ "meter": "cpu", "metric": "m" }],
          "contracts": [{ "id": "K1", "customer": "C1", "signed": "2026-02-01", "start": "2026-02-01", "end": "2026-12-31",
            "lines": [{ "id": "L1", "kind": "usage", "metric": "m", "pricing": { "type": "flat", "unit_price": "1.00" } }] }],
          "events": [
            { "date": "2026-01-20", "type": "meter_read", "event_id": "r0", "service": "svc", "meter": "cpu", "quantity": 5 },
            { "date": "2026-02-10", "type": "meter_read", "event_id": "r1", "service": "svc", "meter": "cpu", "quantity": 40 },
            { "date": "2026-02-28", "type": "close_period", "period": "2026-02" },
            { "date": "2026-03-05", "type": "register_service", "service": "svc", "contract": "K1" },
            { "date": "2026-03-06", "type": "meter_read", "event_id": "r1", "service": "svc", "meter": "cpu", "quantity": 40 },
            { "date": "2026-03-31", "type": "close_period", "period": "2026-03" } ],
          "expected": [
            { "check": "invoice_total", "invoice": "K1-L1-2026-03", "value": "40.00" },
            { "check": "control_exceptions", "control": "C-07", "value": 1 },
            { "check": "control_exceptions", "control": "C-04", "value": 1 } ] }"#,
    );
    let a = report::assess(&sc, &options());
    assert_sound(&a);
    // the reading from before the contract started is still held, never billed
    let m = &a.run.metering;
    let stage = |id: &str| m.readings.iter().filter(|r| r.event_id == id).map(|r| m.bucket(r)).collect::<Vec<_>>();
    assert_eq!(stage("r0"), ["held"]);
    assert_eq!(stage("r1"), ["invoiced", "duplicate"]);
}

#[test]
fn usage_the_product_metered_but_never_sent_stays_open() {
    let sc = inline(
        r#"{ "id": "T44", "title": "gap never filled", "as_of": "2026-03-01",
          "customers": [{ "id": "C1", "name": "Test", "credit_limit": "1000.00", "terms": "net 30" }],
          "contracts": [{ "id": "K1", "customer": "C1", "signed": "2026-02-01", "start": "2026-02-01", "end": "2026-12-31",
            "lines": [{ "id": "L1", "kind": "usage", "metric": "m", "pricing": { "type": "flat", "unit_price": "2.00" } }] }],
          "events": [
            { "date": "2026-02-10", "type": "usage", "event_id": "u1", "contract": "K1", "metric": "m", "quantity": 60 },
            { "date": "2026-02-11", "type": "source_total", "service": "K1", "meter": "m", "used_on": "2026-02-10", "quantity": 100 },
            { "date": "2026-03-01", "type": "close_period", "period": "2026-02" } ],
          "expected": [
            { "check": "invoice_total", "invoice": "K1-L1-2026-02", "value": "120.00" },
            { "check": "control_exceptions", "control": "C-42", "value": 1 } ] }"#,
    );
    let a = report::assess(&sc, &options());
    assert_sound(&a);
    let t = &a.run.metering.totals[0];
    assert_eq!((t.first_gap, t.value.unwrap().to_string(), t.cleared), (40, "80.00".to_string(), None));
}

#[test]
fn switching_to_a_marketplace_sends_it_the_uninvoiced_usage() {
    let sc = inline(
        r#"{ "id": "T45", "title": "card to marketplace", "as_of": "2026-03-01",
          "customers": [{ "id": "C1", "name": "Test", "credit_limit": "0.00", "terms": "net 30", "payment_method": "card",
            "marketplace": { "name": "AWS", "fee_pct": "3.0", "disbursement_day": 5 } }],
          "contracts": [{ "id": "K1", "customer": "C1", "signed": "2026-02-01", "start": "2026-02-01", "end": "2026-12-31",
            "lines": [{ "id": "L1", "kind": "usage", "metric": "m", "pricing": { "type": "flat", "unit_price": "1.00" } }] }],
          "events": [
            { "date": "2026-02-05", "type": "usage", "event_id": "u1", "contract": "K1", "metric": "m", "quantity": 30 },
            { "date": "2026-02-10", "type": "change_payment_method", "customer": "C1", "to": "marketplace", "effective": "2026-02-10" },
            { "date": "2026-02-12", "type": "usage", "event_id": "u2", "contract": "K1", "metric": "m", "quantity": 20 },
            { "date": "2026-02-13", "type": "metering_rejected", "contract": "K1", "metric": "m", "used_on": "2026-02-05", "reason": "test" },
            { "date": "2026-03-01", "type": "close_period", "period": "2026-02" } ],
          "expected": [
            { "check": "invoice_total", "invoice": "K1-L1-2026-02", "value": "50.00" },
            { "check": "control_exceptions", "control": "C-45", "value": 1 } ] }"#,
    );
    let a = report::assess(&sc, &options());
    assert_sound(&a);
    let sent: Vec<_> = a.run.metering.submissions.iter().map(|(k, s)| (k.2, s.quantity, s.open())).collect();
    assert_eq!(sent, vec![(d("2026-02-05"), 30, true), (d("2026-02-12"), 20, false)]);
}

// ---- launch kit and pre-bill review (DESIGN sections 16 and 17) ----

fn assert_controls(a: &Assessment, what: &str) {
    for c in &a.controls {
        assert!(c.passed(), "{} {what}: control {} failed: {}", a.run.id, c.control_id, c.note);
    }
    for pool in Pool::ALL {
        assert!(a.run.rollforward(pool).iter().all(|r| r.ties()), "{} {what}: {} roll-forward does not tie", a.run.id, pool.name());
    }
}

#[test]
fn controls_hold_with_review_switched_on_for_every_scenario() {
    for mut sc in all_scenarios() {
        sc.prebill_review = true;
        assert_controls(&report::assess(&sc, &options()), "with review on");
    }
}

#[test]
fn controls_hold_on_every_day_of_the_launch_and_the_bill_run() {
    for sc in all_scenarios().iter().filter(|s| s.id == "S29" || s.id == "S30") {
        for day in d("2026-01-01").iter_days().take_while(|x| *x <= sc.as_of) {
            let mut o = options();
            o.as_of = Some(day);
            assert_controls(&report::assess(sc, &o), &format!("as of {day}"));
        }
    }
}

fn run_id_as_of(id: &str, day: &str) -> Assessment {
    let mut o = options();
    o.as_of = Some(d(day));
    report::assess(all_scenarios().iter().find(|s| s.id == id).unwrap(), &o)
}

#[test]
fn a_capability_waits_with_its_usage_held_and_valued() {
    let rows = |day: &str| ledgerline::quality::capability_rows(&run_id_as_of("S29", day).run);
    let c = &rows("2026-03-07")[0];
    assert_eq!((c.state, c.readiness, c.held_quantity, c.held_value), ("requested", "red", 3 * 1810, None));
    let c = &rows("2026-03-10")[0];
    // rounded up on each reading: 6 days x 31 minutes x 0.20
    assert_eq!((c.state, c.readiness, c.held_value, c.tests_passed), ("priced", "red", Some(Money::parse("37.20")), 1));
    let c = &rows("2026-03-13")[0];
    // 9 days x 1,810 s = 271.5 minutes, billed as 272
    assert_eq!((c.state, c.readiness, c.held_value), ("signed off", "yellow", Some(Money::parse("54.40"))));
    assert!(c.blockers.is_empty());
    assert_eq!(rows("2026-03-14")[0].held_quantity, 0);
}

#[test]
fn a_draft_is_not_a_receivable_until_it_is_released() {
    let a = run_id_as_of("S30", "2026-04-01");
    assert!(a.run.ar.get("K3-L1-2026-03").is_none());
    let flow = a.run.metering.waterfall();
    assert_eq!(flow[&("compute_minutes".to_string(), "open")].1, 400_000 + 40_000 + 280_000 + 120_000, "usage on drafts is still waiting to be invoiced");
    let a = run_id("S30");
    let k3 = a.run.ar.get("K3-L1-2026-03").unwrap();
    assert_eq!((k3.invoice.date(), k3.invoice.due()), (d("2026-04-02"), d("2026-05-02")), "terms run from the release");
    // the closed month's revenue was not touched by the corrections
    let rev = |day: &str| a.run.ledger.balance(ledgerline::ledger::Account::UsageRevenue, d(day));
    assert_eq!(rev("2026-03-31"), run_id_as_of("S30", "2026-03-31").run.ledger.balance(ledgerline::ledger::Account::UsageRevenue, d("2026-03-31")));
}

/// One contract at 0.01 a unit with a flagged March draft, plus whatever the test adds.
fn flagged_march(review: bool, extra_lines: &str, march: u64, events: &str) -> Assessment {
    let json = format!(
        r#"{{ "id": "T9", "title": "t", "as_of": "2026-04-30", "prebill_review": {review},
          "customers": [{{ "id": "C1", "name": "A", "credit_limit": "50000.00", "terms": "net 30" }}],
          "contracts": [{{ "id": "K1", "customer": "C1", "signed": "2026-01-01", "start": "2026-01-01", "end": "2026-12-31",
            "lines": [{{ "id": "L1", "kind": "usage", "metric": "m", "pricing": {{ "type": "flat", "unit_price": "0.01" }} }} {extra_lines}] }}],
          "events": [
            {{ "date": "2026-01-10", "type": "usage", "event_id": "a", "contract": "K1", "metric": "m", "quantity": 10000 }},
            {{ "date": "2026-01-31", "type": "close_period", "period": "2026-01" }},
            {{ "date": "2026-02-10", "type": "usage", "event_id": "b", "contract": "K1", "metric": "m", "quantity": 10000 }},
            {{ "date": "2026-02-28", "type": "close_period", "period": "2026-02" }},
            {{ "date": "2026-03-10", "type": "usage", "event_id": "c", "contract": "K1", "metric": "m", "quantity": {march} }},
            {{ "date": "2026-03-31", "type": "close_period", "period": "2026-03" }} {events} ] }}"#
    );
    report::assess(&inline(&json), &options())
}

#[test]
fn voiding_a_draft_reverses_its_accrual_and_refuses_its_usage() {
    let a = flagged_march(true, "", 90000, r#", { "date": "2026-04-02", "type": "void_draft", "invoice": "K1-L1-2026-03", "by": "BM", "reason": "Test traffic" }"#);
    assert_controls(&a, "void");
    use ledgerline::ledger::Account::{UnbilledReceivable, UsageRevenue};
    let bal = |acc, day: &str| a.run.ledger.balance(acc, d(day));
    assert_eq!((bal(UsageRevenue, "2026-03-31"), bal(UsageRevenue, "2026-04-30")), (Money::parse("1100.00"), Money::parse("200.00")));
    assert_eq!(bal(UnbilledReceivable, "2026-04-30"), Money::ZERO);
    assert_eq!(a.run.metering.waterfall()[&("m".to_string(), "refused")], (1, 90000));
    assert_eq!(a.run.reviews.last().unwrap().status, "voided");
}

#[test]
fn a_release_or_correction_needs_a_name_and_a_reason() {
    let a = flagged_march(true, "", 90000, r#", { "date": "2026-04-02", "type": "release_draft", "invoice": "K1-L1-2026-03", "by": "BM", "reason": " " },
        { "date": "2026-04-02", "type": "correct_draft", "invoice": "K1-L1-2026-03", "by": "BM", "root_cause": "", "reason": "x" }"#);
    assert_controls(&a, "no reason");
    assert_eq!(a.run.exceptions_for("C-48"), 3, "one hold, two refusals");
    assert_eq!(a.run.reviews.last().unwrap().status, "in review");
}

#[test]
fn correcting_without_fixing_the_cause_leaves_the_draft_held() {
    let a = flagged_march(true, "", 90000, r#", { "date": "2026-04-02", "type": "correct_draft", "invoice": "K1-L1-2026-03", "by": "BM", "root_cause": "unknown", "reason": "try again" }"#);
    assert_controls(&a, "nothing fixed");
    assert_eq!(a.run.reviews.last().unwrap().status, "in review");
    assert!(a.run.ar.get("K1-L1-2026-03").is_none());
}

#[test]
fn credits_given_back_after_they_expire_become_breakage() {
    // 400.00 of credits expire Mar 31. January and February draw 200.00 and March's draft the other
    // 200.00. Voiding it in April gives those back to a pool that has lapsed, so they become breakage.
    let pool = r#", { "id": "L2", "kind": "prepaid_credits", "amount": "400.00", "expires": "2026-03-31" }"#;
    let fix = r#", { "date": "2026-04-03", "type": "void_draft", "invoice": "K1-L1-2026-03", "by": "BM", "reason": "Test traffic" }"#;
    let a = flagged_march(true, pool, 90000, fix);
    assert_controls(&a, "expired credits");
    use ledgerline::ledger::Account::{BreakageRevenue, DeferredRevenue, UsageRevenue};
    let bal = |acc| a.run.ledger.balance(acc, d("2026-04-30"));
    assert_eq!((bal(UsageRevenue), bal(BreakageRevenue), bal(DeferredRevenue)), (Money::parse("200.00"), Money::parse("200.00"), Money::ZERO));
}

#[test]
fn without_review_a_wrong_price_reaches_the_customer_and_the_control_says_so() {
    // the same mistake with review on is held (see S30)
    let sc = |review| {
        let mut s = all_scenarios().into_iter().find(|s| s.id == "S30").unwrap();
        s.prebill_review = review;
        s.as_of = d("2026-03-31");
        report::assess(&s, &options())
    };
    let c48 = |a: &Assessment| a.controls.iter().find(|c| c.control_id == "C-48").unwrap().passed();
    assert!(c48(&sc(true)));
    assert!(!c48(&sc(false)));
}

#[test]
fn usage_the_product_counted_but_never_sent_holds_the_draft_and_joins_it_later() {
    let json = r#"{ "id": "T10", "title": "t", "as_of": "2026-02-28", "prebill_review": true,
      "customers": [{ "id": "C1", "name": "A", "credit_limit": "50000.00", "terms": "net 30" }],
      "meters": [{ "meter": "x", "metric": "m" }], "services": [{ "service": "s", "contract": "K1" }],
      "contracts": [{ "id": "K1", "customer": "C1", "signed": "2026-01-01", "start": "2026-01-01", "end": "2026-12-31",
        "lines": [{ "id": "L1", "kind": "usage", "metric": "m", "pricing": { "type": "flat", "unit_price": "0.01" } }] }],
      "events": [
        { "date": "2026-01-10", "type": "meter_read", "event_id": "a", "service": "s", "meter": "x", "quantity": 6000 },
        { "date": "2026-01-11", "type": "source_total", "service": "s", "meter": "x", "used_on": "2026-01-10", "quantity": 10000 },
        { "date": "2026-01-31", "type": "close_period", "period": "2026-01" },
        { "date": "2026-02-02", "type": "meter_read", "event_id": "b", "service": "s", "meter": "x", "quantity": 4000, "used_on": "2026-01-10" },
        { "date": "2026-02-02", "type": "correct_draft", "invoice": "K1-L1-2026-01", "by": "BM", "root_cause": "late readings", "reason": "Backfilled" } ],
      "expected": [ { "check": "invoice_total", "invoice": "K1-L1-2026-01", "value": "100.00" },
        { "check": "draft_status", "invoice": "K1-L1-2026-01", "value": "corrected" } ] }"#;
    let a = report::assess(&inline(json), &options());
    assert_sound(&a);
    assert_eq!(a.run.reviews[0].first_hits[0].check.name(), "incomplete usage");
}

#[test]
fn a_correction_after_the_credits_expired_still_uses_them_and_lapses_the_rest() {
    // 200.00 of credits are left for March, which used 15,000 units. At a mistyped 0.02 the draft is
    // 300.00; at the contract's 0.01 it is 150.00, all from credits, and the other 50.00 lapses.
    let pool = r#", { "id": "L2", "kind": "prepaid_credits", "amount": "400.00", "expires": "2026-03-31" }"#;
    let load = |on: &str, p: &str| format!(r#", {{ "date": "{on}", "type": "load_price", "contract": "K1", "line": "L1", "effective": "2026-03-01", "pricing": {{ "type": "flat", "unit_price": "{p}" }}, "by": "BA" }}"#);
    let fix = r#", { "date": "2026-04-03", "type": "correct_draft", "invoice": "K1-L1-2026-03", "by": "BM", "root_cause": "wrong price loaded", "reason": "Typing error" }"#;
    let a = flagged_march(true, pool, 15000, &(load("2026-03-25", "0.02") + &load("2026-04-03", "0.01") + fix));
    assert_controls(&a, "corrected after expiry");
    use ledgerline::ledger::Account::{AccountsReceivable, BreakageRevenue, DeferredRevenue, UsageRevenue};
    let bal = |acc| a.run.ledger.balance(acc, d("2026-04-30"));
    let m = Money::parse;
    assert_eq!((bal(UsageRevenue), bal(BreakageRevenue), bal(DeferredRevenue)), (m("350.00"), m("50.00"), Money::ZERO));
    assert_eq!(a.run.reviews.last().unwrap().status, "corrected");
    assert_eq!(bal(AccountsReceivable), m("400.00"), "only the credit purchase: credits covered all three months");
}

#[test]
fn months_before_a_first_use_are_not_history() {
    // L2 sat unused in January and February. March is its first month, so April is not a spike.
    let line = r#", { "id": "L2", "kind": "usage", "metric": "n", "pricing": { "type": "flat", "unit_price": "0.01" } }"#;
    let used = r#", { "date": "2026-04-10", "type": "usage", "event_id": "y", "contract": "K1", "metric": "n", "quantity": 120 },
        { "date": "2026-04-30", "type": "close_period", "period": "2026-04" }, { "date": "2026-03-11", "type": "usage", "event_id": "x", "contract": "K1", "metric": "n", "quantity": 100 }"#;
    let a = flagged_march(true, line, 10000, used);
    let row = |id: &str| a.run.reviews.iter().find(|r| r.id == id).unwrap();
    assert_eq!((row("K1-L2-2026-03").prior, row("K1-L2-2026-03").status), (None, "issued clean"));
    assert_eq!((row("K1-L2-2026-04").prior, row("K1-L2-2026-04").status), (Some(Money::parse("1.00")), "issued clean"));
}

#[test]
fn a_draft_in_review_does_not_count_against_metering() {
    let a = run_id_as_of("S30", "2026-03-31");
    let q = ledgerline::quality::billing_quality(&a.run);
    let march = q.iter().find(|r| r.period == "2026-03").unwrap();
    // 8 readings: two are on a service nobody registered, the rest reached the bill run
    assert_eq!((march.readings, march.readings_on_time, march.drafts_flagged), (8, 6, 4));
}
