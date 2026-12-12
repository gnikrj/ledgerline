//! The engine replays one scenario's events in date order and wires every module together.
//! One append-only ledger and one receivables register feed every report, so everything ties
//! by construction. `--as-of` time travel simply stops the replay at that date.

use crate::ai::{self, AiLogRow, AiPolicy, AiSuggestion, GateDecision, GateFacts, MatchContext, ReplaySuggester, Suggester};
use crate::billing::{self, Basis, BillingSource, Invoice, IssueContext, PaymentTerms, Receivables, ScheduleLine};
use crate::cash::{self, BankFeed, BankLine, Unapplied};
use crate::collections;
use crate::contract::{Active, Contract, CreditCheck, Draft};
use crate::ledger::{Account, BalancedEntry, Ledger, Line};
use crate::metrics::{Clocks, Stage};
use crate::money::Money;
use crate::revenue::{self, CreditPool, Obligation};
use crate::scenario::{Decision, Event, EventKind, LineKind, Outcome, Pricing, Scenario};
use crate::usage::{self, UsageMeter, UsagePeriod, UsageRecord};
use chrono::NaiveDate;
use rust_decimal::Decimal;
use std::collections::{BTreeMap, BTreeSet, HashMap};

pub struct RunOptions {
    /// Replay only events up to this date (time travel). Default: the scenario's own as_of.
    pub as_of: Option<NaiveDate>,
    pub policy: AiPolicy,
    pub policy_hash: String,
    pub policy_source: String,
}

impl RunOptions {
    pub fn with_default_policy() -> RunOptions {
        RunOptions {
            as_of: None,
            policy: AiPolicy::builtin_default(),
            policy_hash: ai::sha256_hex(b"builtin-default"),
            policy_source: "built-in default (no policy file)".into(),
        }
    }
}

/// The three balances that get roll-forwards (C-08).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Pool {
    Ar,
    Deferred,
    Unbilled,
}

impl Pool {
    pub const ALL: [Pool; 3] = [Pool::Deferred, Pool::Unbilled, Pool::Ar];

    pub fn account(self) -> Account {
        match self {
            Pool::Ar => Account::AccountsReceivable,
            Pool::Deferred => Account::DeferredRevenue,
            Pool::Unbilled => Account::UnbilledReceivable,
        }
    }
    pub fn name(self) -> &'static str {
        self.account().name()
    }
}

/// Subledger activity, tallied beside the GL postings so the two can be compared.
/// Positive = increases the balance in its natural sign.
#[derive(Debug, Clone)]
pub struct Movement {
    pub date: NaiveDate,
    pub pool: Pool,
    pub kind: &'static str,
    pub amount: Money,
}

#[derive(Debug, Clone)]
pub struct ExceptionRow {
    pub date: NaiveDate,
    pub control: &'static str,
    pub reference: String,
    pub detail: String,
}

#[derive(Debug, Clone)]
pub struct CreditDecision {
    pub contract: String,
    pub customer: String,
    pub date: NaiveDate,
    pub exposure: Money,
    pub limit: Money,
    pub held: bool,
    pub override_by: Option<String>,
}

#[derive(Debug, Clone)]
pub struct UsageLog {
    pub event_id: String,
    pub contract: String,
    pub date: NaiveDate,
    pub booked_period: String,
    pub quantity: u64,
    pub cutoff: bool,
    pub booked_into_closed_period: bool,
}

/// Everything needed to recompute a usage invoice independently (C-06).
#[derive(Debug, Clone)]
pub struct UsageFact {
    pub invoice: String,
    pub metric: String,
    pub quantity: u64,
    pub peak_day: u64,
    pub pricing: Pricing,
    pub commit_minimum: Option<Money>,
    pub credit_applied: Money,
    pub invoice_amount: Money,
}

#[derive(Debug, Clone)]
pub struct WriteOffLog {
    pub date: NaiveDate,
    pub invoice: String,
    pub amount: Money,
    pub posted_by: String,
    pub approved_by: String,
    pub applied: bool,
}

#[derive(Debug, Clone)]
pub struct CreditMemo {
    pub id: String,
    pub invoice: String,
    pub date: NaiveDate,
    pub amount: Money,
}

#[derive(Debug, Clone)]
pub struct ClosedPeriod {
    pub label: String,
    pub end: NaiveDate,
}

/// The finished state of one scenario run. Reports, controls and tests all read this.
pub struct Run {
    pub id: String,
    pub title: String,
    pub as_of: NaiveDate,
    pub ledger: Ledger,
    pub ar: Receivables,
    pub unapplied: BTreeMap<String, Unapplied>,
    pub credit_memos: Vec<CreditMemo>,
    pub clocks: Clocks,
    pub movements: Vec<Movement>,
    pub closed: Vec<ClosedPeriod>,
    pub status: BTreeMap<String, &'static str>,
    pub credit_decisions: Vec<CreditDecision>,
    pub obligations: Vec<Obligation>,
    pub exceptions: Vec<ExceptionRow>,
    /// Events that were skipped or noted, with the reason (not control exceptions by themselves).
    pub skipped: Vec<(NaiveDate, String)>,
    pub usage_log: Vec<UsageLog>,
    pub usage_events_seen: usize,
    pub usage_facts: Vec<UsageFact>,
    pub bank_received: Vec<(String, Money)>,
    pub bank_duplicates: Vec<String>,
    pub applied_by_payment: BTreeMap<String, Money>,
    pub writeoffs: Vec<WriteOffLog>,
    pub ai_log: Vec<AiLogRow>,
    pub policy: AiPolicy,
    pub policy_hash: String,
    pub policy_source: String,
    pub reviewers: Vec<String>,
}

pub struct RollRow {
    pub label: String,
    pub begin: Money,
    pub lines: Vec<(&'static str, Money)>,
    pub end_subledger: Money,
    pub end_gl: Money,
}

impl RollRow {
    pub fn ties(&self) -> bool {
        self.begin + self.lines.iter().map(|l| l.1).sum::<Money>() == self.end_subledger && self.end_subledger == self.end_gl
    }
}

impl Run {
    /// Period ends used for roll-forwards and trial balance ties: each closed period, plus the
    /// as-of date if activity continues past the last close.
    pub fn period_ends(&self) -> Vec<(String, NaiveDate)> {
        let mut v: Vec<(String, NaiveDate)> = self.closed.iter().map(|p| (p.label.clone(), p.end)).collect();
        v.sort_by_key(|p| p.1);
        if v.last().is_none_or(|l| l.1 < self.as_of) {
            v.push((format!("to {}", self.as_of), self.as_of));
        }
        v
    }

    pub fn rollforward(&self, pool: Pool) -> Vec<RollRow> {
        let mut rows = Vec::new();
        let mut prev: Option<NaiveDate> = None;
        for (label, end) in self.period_ends() {
            let begin: Money = self.movements.iter().filter(|m| m.pool == pool && prev.is_some_and(|p| m.date <= p)).map(|m| m.amount).sum();
            let mut kinds: BTreeMap<&'static str, Money> = BTreeMap::new();
            for m in self.movements.iter().filter(|m| m.pool == pool && m.date <= end && prev.is_none_or(|p| m.date > p)) {
                *kinds.entry(m.kind).or_default() += m.amount;
            }
            let lines: Vec<_> = kinds.into_iter().collect();
            let end_sub = begin + lines.iter().map(|l| l.1).sum::<Money>();
            rows.push(RollRow { label, begin, lines, end_subledger: end_sub, end_gl: self.ledger.balance(pool.account(), end) });
            prev = Some(end);
        }
        rows
    }

    pub fn exceptions_for(&self, control: &str) -> usize {
        self.exceptions.iter().filter(|e| e.control == control).count()
    }
}

struct SchedItem {
    line: ScheduleLine,
    billed: bool,
}

struct CState {
    contract: Contract<Active>,
    sched: Vec<SchedItem>,
    amounts: HashMap<String, Money>,
    periods: BTreeMap<String, UsagePeriod>,
    pools: Vec<CreditPool>,
    history: HashMap<String, Vec<u64>>,
    delivered: BTreeSet<String>,
}

struct PendingReview {
    log_index: usize,
    payment_id: String,
    invoice: String,
}

struct Engine<'a> {
    sc: &'a Scenario,
    opts: &'a RunOptions,
    run: Run,
    cstates: BTreeMap<String, CState>,
    held: BTreeMap<String, Contract<Draft>>,
    feed: BankFeed,
    meter: UsageMeter,
    replay: ReplaySuggester,
    pending: Vec<PendingReview>,
    provision_tracked: BTreeSet<String>,
    provisioned: BTreeSet<String>,
}

pub fn run_scenario(sc: &Scenario, opts: &RunOptions) -> Run {
    let as_of = opts.as_of.unwrap_or(sc.as_of);
    let mut replay = ReplaySuggester::default();
    for (seq, ev) in sc.events.iter().enumerate() {
        if let EventKind::AiSuggestion { payment_id, invoice, amount, confidence, model, prompt_version, rationale, correct } = &ev.kind {
            replay.record(
                seq,
                AiSuggestion {
                    payment_id: payment_id.clone(),
                    invoice: invoice.clone(),
                    amount: *amount,
                    confidence: *confidence,
                    model: model.clone(),
                    prompt_version: prompt_version.clone(),
                    rationale: rationale.clone(),
                    ground_truth: *correct,
                },
            );
        }
    }
    let provision_tracked = sc
        .events
        .iter()
        .filter_map(|e| match &e.kind {
            EventKind::Provision { contract } => Some(contract.clone()),
            _ => None,
        })
        .collect();
    let run = Run {
        id: sc.id.clone(),
        title: sc.title.clone(),
        as_of,
        ledger: Ledger::new(),
        ar: Receivables::default(),
        unapplied: BTreeMap::new(),
        credit_memos: vec![],
        clocks: Clocks::default(),
        movements: vec![],
        closed: vec![],
        status: sc.contracts.iter().map(|c| (c.id.clone(), "draft")).collect(),
        credit_decisions: vec![],
        obligations: vec![],
        exceptions: vec![],
        skipped: vec![],
        usage_log: vec![],
        usage_events_seen: 0,
        usage_facts: vec![],
        bank_received: vec![],
        bank_duplicates: vec![],
        applied_by_payment: BTreeMap::new(),
        writeoffs: vec![],
        ai_log: vec![],
        policy: opts.policy.clone(),
        policy_hash: opts.policy_hash.clone(),
        policy_source: opts.policy_source.clone(),
        reviewers: vec![],
    };
    let mut e = Engine {
        sc,
        opts,
        run,
        cstates: BTreeMap::new(),
        held: BTreeMap::new(),
        feed: BankFeed::new(),
        meter: UsageMeter::default(),
        replay,
        pending: vec![],
        provision_tracked,
        provisioned: BTreeSet::new(),
    };
    e.replay_events(as_of);
    e.finish()
}

impl Engine<'_> {
    fn replay_events(&mut self, as_of: NaiveDate) {
        let first = self.sc.contracts.iter().map(|c| c.signed).chain(self.sc.events.iter().map(|e| e.date)).min();
        let Some(first) = first else { return };
        let mut by_date: BTreeMap<NaiveDate, Vec<usize>> = BTreeMap::new();
        for (i, ev) in self.sc.events.iter().enumerate().filter(|(_, e)| e.date <= as_of) {
            by_date.entry(ev.date).or_default().push(i);
        }
        let mut day = first;
        while day <= as_of {
            self.sign_contracts(day);
            self.bill_due(day);
            if let Some(idxs) = by_date.get(&day) {
                for &i in idxs {
                    let ev = &self.sc.events[i];
                    self.handle(i, ev);
                }
            }
            // second pass so invoices triggered by today's events (e.g. a modification) are dated today
            self.bill_due(day);
            let Some(next) = day.succ_opt() else { break };
            day = next;
        }
    }

    fn finish(mut self) -> Run {
        for id in self.cstates.keys() {
            self.run.status.insert(id.clone(), "active");
        }
        for id in self.held.keys() {
            self.run.status.insert(id.clone(), "credit_hold");
        }
        self.run
    }

    // ---- posting helpers: every posting goes through BalancedEntry ----

    fn post(&mut self, date: NaiveDate, memo: &str, source: &str, lines: Vec<Line>) {
        let entry = BalancedEntry::new(date, memo, source, lines).expect("engine built an invalid entry");
        self.run.ledger.post(entry);
    }

    fn post2(&mut self, date: NaiveDate, memo: &str, source: &str, dr: Account, cr: Account, amount: Money) {
        if amount.is_zero() {
            return;
        }
        let entry = BalancedEntry::simple(date, memo, source, dr, cr, amount).expect("engine built an invalid entry");
        self.run.ledger.post(entry);
    }

    fn mv(&mut self, date: NaiveDate, pool: Pool, kind: &'static str, amount: Money) {
        if !amount.is_zero() {
            self.run.movements.push(Movement { date, pool, kind, amount });
        }
    }

    fn skip(&mut self, date: NaiveDate, why: String) {
        self.run.skipped.push((date, why));
    }

    fn except(&mut self, date: NaiveDate, control: &'static str, reference: impl Into<String>, detail: impl Into<String>) {
        self.run.exceptions.push(ExceptionRow { date, control, reference: reference.into(), detail: detail.into() });
    }

    fn terms(&self, customer: &str) -> PaymentTerms {
        self.sc
            .customers
            .iter()
            .find(|c| c.id == customer)
            .and_then(|c| PaymentTerms::parse(&c.terms))
            .unwrap_or(PaymentTerms::net(30))
    }

    // ---- contracts ----

    fn sign_contracts(&mut self, day: NaiveDate) {
        for def in self.sc.contracts.iter().filter(|c| c.signed == day) {
            let draft = Contract::<Draft>::from_def(def);
            let Some(cust) = self.sc.customers.iter().find(|c| c.id == def.customer) else { continue };
            let check = CreditCheck::new(cust.credit_limit, self.run.ar.customer_exposure(&def.customer), draft.fixed_value());
            let decision = |held: bool| CreditDecision {
                contract: def.id.clone(),
                customer: def.customer.clone(),
                date: day,
                exposure: check.exposure(),
                limit: check.limit,
                held,
                override_by: None,
            };
            match draft.confirm(&check) {
                Ok(active) => {
                    self.run.credit_decisions.push(decision(false));
                    self.activate(active);
                }
                Err(hold) => {
                    self.run.credit_decisions.push(decision(true));
                    self.except(day, "C-01", &def.id, format!("credit hold: exposure {} exceeds limit {}", hold.exposure, hold.limit));
                    self.held.insert(def.id.clone(), *hold.draft);
                }
            }
        }
    }

    fn activate(&mut self, contract: Contract<Active>) {
        let alloc = revenue::allocate(&contract);
        for l in contract.lines() {
            let allocated = alloc[&l.id];
            let stream = billing::stream_for(l.kind);
            let (c, s, e) = (contract.id(), contract.start(), contract.end());
            match l.kind {
                LineKind::Subscription | LineKind::DataAccess => {
                    self.run.obligations.push(Obligation::ratable(c, &l.id, l.kind, stream, s, e, allocated))
                }
                LineKind::Services | LineKind::DataLicense => {
                    self.run.obligations.push(Obligation::point_in_time(c, &l.id, l.kind, stream, s, e, allocated))
                }
                _ => {}
            }
        }
        if self.provision_tracked.contains(contract.id()) {
            self.run.clocks.open(Stage::Provisioning, contract.id(), contract.signed());
        }
        let sched = billing::schedule(&contract).into_iter().map(|line| SchedItem { line, billed: false }).collect();
        let amounts = contract.lines().iter().map(|l| (l.id.clone(), l.amount)).collect();
        self.cstates.insert(
            contract.id().to_string(),
            CState {
                contract,
                sched,
                amounts,
                periods: BTreeMap::new(),
                pools: vec![],
                history: HashMap::new(),
                delivered: BTreeSet::new(),
            },
        );
    }

    // ---- billing ----

    fn bill_due(&mut self, day: NaiveDate) {
        let ids: Vec<String> = self.cstates.keys().cloned().collect();
        for id in ids {
            let Some(mut cs) = self.cstates.remove(&id) else { continue };
            let due: Vec<usize> = cs.sched.iter().enumerate().filter(|(_, s)| !s.billed && s.line.date() <= day).map(|(i, _)| i).collect();
            for i in due {
                cs.sched[i].billed = true;
                let line = cs.sched[i].line.clone();
                self.bill_scheduled(&mut cs, line, day);
            }
            self.cstates.insert(id, cs);
        }
    }

    fn bill_scheduled(&mut self, cs: &mut CState, line: ScheduleLine, day: NaiveDate) {
        let kind = line.kind();
        let line_id = line.line().to_string();
        let customer = cs.contract.customer().to_string();
        let ctx = IssueContext { customer: &customer, terms: self.terms(&customer), date: day, usage: None };
        let inv = Invoice::issue(BillingSource::Scheduled(line), &ctx).expect("scheduled invoices need no usage terms");
        if kind == LineKind::PrepaidCredits
            && !inv.id().contains("-MOD-")
            && let Some(l) = cs.contract.line(&line_id)
        {
            cs.pools.push(CreditPool {
                line: line_id,
                funded: inv.amount(),
                balance: inv.amount(),
                expires: l.expires.unwrap_or(cs.contract.end()),
                expired: false,
            });
        }
        self.book_invoice(inv);
    }

    fn book_invoice(&mut self, inv: Invoice) {
        if inv.amount().is_zero() {
            return;
        }
        let date = inv.date();
        let (cr, kind, pool) = match inv.basis() {
            Basis::Advance => (Account::DeferredRevenue, "billed in advance", Pool::Deferred),
            Basis::Arrears => (Account::UnbilledReceivable, "invoiced (accrual relieved)", Pool::Unbilled),
        };
        self.post2(date, &format!("Invoice {}", inv.id()), inv.id(), Account::AccountsReceivable, cr, inv.amount());
        self.mv(date, Pool::Ar, "invoiced", inv.amount());
        self.mv(date, pool, kind, if pool == Pool::Deferred { inv.amount() } else { -inv.amount() });
        self.run.clocks.complete(Stage::Billing, inv.id(), inv.scheduled_for(), date);
        self.run.clocks.open(Stage::DaysToPay, inv.id(), date);
        self.run.ar.add(inv);
    }

    // ---- events ----

    fn handle(&mut self, seq: usize, ev: &Event) {
        let d = ev.date;
        match &ev.kind {
            EventKind::Provision { contract } => self.on_provision(d, contract),
            EventKind::Usage { event_id, contract, metric, quantity } => self.on_usage(d, event_id, contract, metric, *quantity),
            EventKind::ClosePeriod { period } => self.on_close_period(d, period),
            EventKind::ServicesComplete { contract, line } => self.on_services_complete(d, contract, line),
            EventKind::DeliverData { contract, line } => self.on_deliver_data(d, contract, line),
            EventKind::Modify { contract, line, new_amount, effective } => self.on_modify(d, contract, line, *new_amount, *effective),
            EventKind::Payment { payment_id, customer, amount, remittance, reason } => {
                self.on_payment(d, payment_id, customer, *amount, remittance, reason.clone())
            }
            EventKind::Match { payment_id, invoice } => self.on_match(d, payment_id, invoice),
            EventKind::Dispute { invoice, reason } => self.on_dispute(d, invoice, reason),
            EventKind::ResolveDispute { invoice, outcome, amount } => self.on_resolve(d, invoice, *outcome, *amount),
            EventKind::ProvisionAllowance { amount } => {
                self.post2(d, "Provision for credit losses", "allowance", Account::BadDebtExpense, Account::AllowanceForCreditLoss, *amount)
            }
            EventKind::WriteOff { invoice, amount, posted_by, approved_by } => self.on_write_off(d, invoice, *amount, posted_by, approved_by),
            EventKind::CreditApprove { contract, approved_by } => self.on_credit_approve(d, contract, approved_by),
            EventKind::Sign { .. } => {}
            EventKind::AiSuggestion { payment_id, .. } => self.on_ai_suggestion(seq, d, payment_id),
            EventKind::Review { payment_id, invoice, decision, reviewer } => {
                self.on_review(d, payment_id, invoice, *decision == Decision::Approve, reviewer)
            }
        }
    }

    fn require_active(&mut self, d: NaiveDate, contract: &str, what: &str) -> bool {
        if self.cstates.contains_key(contract) {
            return true;
        }
        let why = if self.held.contains_key(contract) { "contract is on credit hold" } else { "contract is not active" };
        self.skip(d, format!("{what} for {contract} skipped: {why}"));
        false
    }

    fn on_provision(&mut self, d: NaiveDate, contract: &str) {
        if !self.require_active(d, contract, "provision") {
            return;
        }
        if self.provisioned.insert(contract.to_string()) {
            self.run.clocks.close(Stage::Provisioning, contract, d);
        }
    }

    fn on_credit_approve(&mut self, d: NaiveDate, contract: &str, approved_by: &str) {
        let Some(draft) = self.held.remove(contract) else {
            self.skip(d, format!("credit_approve for {contract} ignored: contract is not on hold"));
            return;
        };
        let limit = self.sc.customers.iter().find(|c| c.id == draft.customer()).map(|c| c.credit_limit).unwrap_or(Money::ZERO);
        let check = CreditCheck::new(limit, self.run.ar.customer_exposure(draft.customer()), draft.fixed_value()).with_override(approved_by);
        self.run.credit_decisions.push(CreditDecision {
            contract: contract.to_string(),
            customer: draft.customer().to_string(),
            date: d,
            exposure: check.exposure(),
            limit: check.limit,
            held: false,
            override_by: Some(approved_by.to_string()),
        });
        match draft.confirm(&check) {
            Ok(active) => self.activate(active),
            Err(h) => {
                self.held.insert(contract.to_string(), *h.draft);
            }
        }
    }

    fn on_usage(&mut self, d: NaiveDate, event_id: &str, contract: &str, metric: &str, quantity: u64) {
        if !self.require_active(d, contract, &format!("usage {event_id}")) {
            return;
        }
        self.run.usage_events_seen += 1;
        if !self.meter.accept(event_id) {
            self.except(d, "C-04", event_id, "duplicate usage event_id ignored");
            return;
        }
        let known = self.cstates[contract].contract.lines().iter().any(|l| l.metric.as_deref() == Some(metric));
        if !known {
            self.skip(d, format!("usage {event_id}: no line on {contract} meters {metric}"));
            return;
        }
        let natural = usage::period_of(d);
        let mut booked = natural.clone();
        while self.run.closed.iter().any(|p| p.label == booked) {
            booked = usage::next_period(&booked).expect("valid period label");
        }
        let cutoff = booked != natural;
        if cutoff {
            self.except(d, "C-07", event_id, format!("usage dated in closed period {natural}; booked to {booked}"));
        }
        let bad = self.run.closed.iter().any(|p| p.label == booked);
        self.run.usage_log.push(UsageLog {
            event_id: event_id.into(),
            contract: contract.into(),
            date: d,
            booked_period: booked.clone(),
            quantity,
            cutoff,
            booked_into_closed_period: bad,
        });
        if let Some(cs) = self.cstates.get_mut(contract) {
            cs.periods
                .entry(booked.clone())
                .or_insert_with(|| UsagePeriod::new(contract, booked))
                .add(UsageRecord { event_id: event_id.into(), date: d, metric: metric.into(), quantity });
        }
    }

    fn on_close_period(&mut self, d: NaiveDate, label: &str) {
        let Some((first, last)) = usage::period_bounds(label) else {
            self.skip(d, format!("close_period {label} ignored: not a YYYY-MM period"));
            return;
        };
        if self.run.closed.iter().any(|p| p.label == label) {
            self.skip(d, format!("close_period {label} ignored: already closed"));
            return;
        }
        let ids: Vec<String> = self.cstates.keys().cloned().collect();
        for id in ids {
            let Some(mut cs) = self.cstates.remove(&id) else { continue };
            self.close_contract(&mut cs, label, first, last, d);
            self.cstates.insert(id, cs);
        }
        self.run.closed.push(ClosedPeriod { label: label.to_string(), end: last });
    }

    fn close_contract(&mut self, cs: &mut CState, label: &str, first: NaiveDate, last: NaiveDate, event_date: NaiveDate) {
        let cid = cs.contract.id().to_string();
        // 1. Ratable revenue for the month, cumulative method (no rounding drift).
        let idxs: Vec<usize> =
            (0..self.run.obligations.len()).filter(|&i| self.run.obligations[i].contract == cid && self.run.obligations[i].is_ratable()).collect();
        for i in idxs {
            let due = self.run.obligations[i].due(last);
            if due.is_zero() {
                continue;
            }
            let stream = self.run.obligations[i].stream;
            let src = format!("{}-{}", cid, self.run.obligations[i].line);
            self.release_revenue(last, stream, due, &src, "released to revenue (ratable)");
            self.run.obligations[i].posted += due;
        }
        // 2. Usage and commit lines: rate the closed period and invoice in arrears.
        let (start, end) = (cs.contract.start(), cs.contract.end());
        let overlap_start = start.max(first);
        let overlap_end = end.min(last);
        let lines: Vec<_> = cs.contract.lines().iter().filter(|l| matches!(l.kind, LineKind::Usage | LineKind::Commit)).cloned().collect();
        let open = cs.periods.remove(label).unwrap_or_else(|| UsagePeriod::new(&cid, label));
        let records: Vec<UsageRecord> = open.records().to_vec();
        let closed_once = open.close(); // the period is frozen here; rating below uses frozen copies per line
        if overlap_start <= overlap_end {
            let month_days = (last - first).num_days() + 1;
            let overlap_days = (overlap_end - overlap_start).num_days() + 1;
            let mut frozen = Some(closed_once);
            for (n, l) in lines.iter().enumerate() {
                let (Some(metric), Some(pricing)) = (l.metric.as_deref(), l.pricing.as_ref()) else { continue };
                // each invoice consumes a closed period, so lines after the first get an identical frozen copy
                let cp = if n + 1 == lines.len() {
                    frozen.take().expect("closed period present")
                } else {
                    let mut p = UsagePeriod::new(&cid, label);
                    for r in &records {
                        p.add(r.clone());
                    }
                    p.close()
                };
                let qty = cp.quantity(metric);
                let peak = cp.peak_day(metric);
                let hist = cs.history.entry(metric.to_string()).or_default();
                if hist.len() >= 2 {
                    let avg = hist.iter().sum::<u64>() as f64 / hist.len() as f64;
                    if avg > 0.0 && qty as f64 > 3.0 * avg {
                        let msg = format!("{metric} usage {qty} is over 3x the trailing average {avg:.0}; review before invoicing");
                        self.except(event_date, "FLAG", format!("{cid}-{}-{label}", l.id), msg);
                    }
                }
                hist.push(qty);
                let commit_min = (l.kind == LineKind::Commit).then(|| {
                    let full = cs.amounts.get(&l.id).copied().unwrap_or(l.amount);
                    if overlap_days == month_days { full } else { full.times(Decimal::from(overlap_days) / Decimal::from(month_days)).round_cents() }
                });
                let credit_available: Money = cs.pools.iter().filter(|p| !p.expired).map(|p| p.balance).sum();
                let customer = cs.contract.customer().to_string();
                let ctx = IssueContext {
                    customer: &customer,
                    terms: self.terms(&customer),
                    date: event_date,
                    usage: Some(billing::UsageTerms { line_id: &l.id, kind: l.kind, metric, pricing, commit_minimum: commit_min, credit_available }),
                };
                let inv = Invoice::issue(BillingSource::Usage(cp), &ctx).expect("usage terms supplied");
                self.run.usage_facts.push(UsageFact {
                    invoice: inv.id().to_string(),
                    metric: metric.to_string(),
                    quantity: qty,
                    peak_day: peak,
                    pricing: pricing.clone(),
                    commit_minimum: commit_min,
                    credit_applied: inv.credit_applied(),
                    invoice_amount: inv.amount(),
                });
                // prepaid credits drawn down by usage
                let mut to_draw = inv.credit_applied();
                for p in cs.pools.iter_mut().filter(|p| !p.expired) {
                    let take = p.draw(to_draw);
                    to_draw -= take;
                    self.post2(last, &format!("Prepaid credits drawn by {}", inv.id()), inv.id(), Account::DeferredRevenue, Account::UsageRevenue, take);
                    self.mv(last, Pool::Deferred, "prepaid credits drawn down", -take);
                }
                if inv.amount() > Money::ZERO {
                    self.post2(last, &format!("Accrue usage {}", inv.id()), inv.id(), Account::UnbilledReceivable, Account::UsageRevenue, inv.amount());
                    self.mv(last, Pool::Unbilled, "usage accrued", inv.amount());
                    self.book_invoice(inv);
                }
            }
        }
        // 3. Prepaid credits that expire by month end become breakage.
        for p in cs.pools.iter_mut().filter(|p| !p.expired && p.expires <= last) {
            let at = p.expires.max(first);
            let src = format!("{}-{}", cid, p.line);
            let amt = p.expire();
            self.post2(at, &format!("Breakage on expired credits {src}"), &src, Account::DeferredRevenue, Account::BreakageRevenue, amt);
            self.mv(at, Pool::Deferred, "credits expired (breakage)", -amt);
        }
    }

    /// Move earned revenue out of DeferredRevenue. A negative amount reverses a prior release.
    fn release_revenue(&mut self, date: NaiveDate, stream: Account, amount: Money, source: &str, kind: &'static str) {
        if amount.is_negative() {
            self.post2(date, &format!("Reverse revenue {source}"), source, stream, Account::DeferredRevenue, -amount);
        } else {
            self.post2(date, &format!("Recognize revenue {source}"), source, Account::DeferredRevenue, stream, amount);
        }
        self.mv(date, Pool::Deferred, kind, -amount);
    }

    fn on_services_complete(&mut self, d: NaiveDate, contract: &str, line: &str) {
        if !self.require_active(d, contract, "services_complete") {
            return;
        }
        let Some(i) = self.run.obligations.iter().position(|o| o.contract == contract && o.line == line && o.kind == LineKind::Services) else {
            self.skip(d, format!("services_complete {contract}-{line}: no services obligation"));
            return;
        };
        self.satisfy(i, d);
    }

    fn satisfy(&mut self, i: usize, d: NaiveDate) {
        if self.run.obligations[i].is_satisfied() {
            return;
        }
        let amt = self.run.obligations[i].satisfy();
        let stream = self.run.obligations[i].stream;
        let src = format!("{}-{}", self.run.obligations[i].contract, self.run.obligations[i].line);
        self.release_revenue(d, stream, amt, &src, "released to revenue (point in time)");
        self.run.obligations[i].posted += amt;
    }

    fn on_deliver_data(&mut self, d: NaiveDate, contract: &str, line: &str) {
        if !self.require_active(d, contract, "deliver_data") {
            return;
        }
        let Some(mut cs) = self.cstates.remove(contract) else { return };
        if cs.delivered.contains(line) {
            self.skip(d, format!("deliver_data {contract}-{line}: already delivered"));
        } else if let Some(sl) = billing::delivery_invoice(&cs.contract, line, d) {
            cs.delivered.insert(line.to_string());
            self.bill_scheduled(&mut cs, sl, d);
            if let Some(i) = self.run.obligations.iter().position(|o| o.contract == contract && o.line == line) {
                self.satisfy(i, d);
            }
        } else {
            self.skip(d, format!("deliver_data {contract}-{line}: not a data_license line"));
        }
        self.cstates.insert(contract.to_string(), cs);
    }

    fn on_modify(&mut self, d: NaiveDate, contract: &str, line: &str, new_amount: Money, effective: NaiveDate) {
        if !self.require_active(d, contract, "modify") {
            return;
        }
        let Some(mut cs) = self.cstates.remove(contract) else { return };
        let is_sub = cs.contract.line(line).is_some_and(|l| l.kind == LineKind::Subscription);
        if !is_sub {
            self.skip(d, format!("modify {contract}-{line}: only subscription lines can be modified"));
            self.cstates.insert(contract.to_string(), cs);
            return;
        }
        let old = cs.amounts[line];
        let delta = new_amount - old;
        let term_days = cs.contract.term_days();
        let remaining = ((cs.contract.end() - effective).num_days() + 1).clamp(0, term_days);
        let installments = cs.sched.iter().filter(|s| s.line.line() == line && !s.line.id().contains("-MOD-")).count();
        let billed_delta = if installments <= 1 {
            // one invoice for the term (annual or multi-year): bill the prorated delta on the effective date
            let amt = delta.times(Decimal::from(remaining) / Decimal::from(term_days)).round_cents();
            if let Some(sl) = billing::modification_invoice(&cs.contract, line, effective, amt) {
                cs.sched.push(SchedItem { line: sl, billed: false });
            }
            amt
        } else {
            // installment plans: each unbilled installment from the effective date moves by delta / n
            let each = delta.times(Decimal::ONE / Decimal::from(installments as u64)).round_cents();
            let mut total = Money::ZERO;
            for s in cs.sched.iter_mut().filter(|s| s.line.line() == line && !s.billed && s.line.date() >= effective) {
                s.line.add_amount(each);
                total += each;
            }
            total
        };
        if let Some(i) = self.run.obligations.iter().position(|o| o.contract == contract && o.line == line) {
            self.run.obligations[i].modify(effective, billed_delta);
        }
        cs.amounts.insert(line.to_string(), new_amount);
        self.cstates.insert(contract.to_string(), cs);
    }

    // ---- cash ----

    fn on_payment(&mut self, d: NaiveDate, payment_id: &str, customer: &str, amount: Money, remittance: &[String], reason: Option<String>) {
        let line = BankLine { payment_id: payment_id.into(), customer: customer.into(), date: d, amount, remittance: remittance.to_vec(), reason };
        let payment = match self.feed.receive(line) {
            Ok(p) => p,
            Err(e) => {
                self.run.bank_duplicates.push(payment_id.to_string());
                self.except(d, "C-05", payment_id, e.to_string());
                return;
            }
        };
        self.run.bank_received.push((payment_id.to_string(), amount));
        self.post2(d, &format!("Cash received {payment_id}"), payment_id, Account::Cash, Account::UnappliedCash, amount);
        let applied = cash::apply(payment, &mut self.run.ar);
        for bad in &applied.rejected_remittance {
            self.skip(d, format!("payment {payment_id}: remittance {bad} is not an open invoice of {customer}"));
        }
        let applied_total: Money = applied.allocations.iter().map(|a| a.amount).sum();
        self.post2(d, &format!("Apply {payment_id}"), payment_id, Account::UnappliedCash, Account::AccountsReceivable, applied_total);
        self.mv(d, Pool::Ar, "cash applied", -applied_total);
        *self.run.applied_by_payment.entry(payment_id.to_string()).or_default() += applied_total;
        for a in &applied.allocations {
            self.run.clocks.close(Stage::DaysToPay, &a.invoice, d);
        }
        for ded in &applied.deductions {
            self.post2(d, &format!("Short-pay {}", ded.invoice), payment_id, Account::DeductionsReceivable, Account::AccountsReceivable, ded.amount);
            self.mv(d, Pool::Ar, "moved to deductions", -ded.amount);
            let code = collections::code_reason(&ded.reason);
            self.skip(d, format!("short-pay on {}: {} moved to deductions, reason {} (code {code})", ded.invoice, ded.amount, ded.reason));
        }
        match applied.unapplied {
            Some(u) => {
                self.run.clocks.open(Stage::DaysToApply, payment_id, d);
                self.run.unapplied.insert(payment_id.to_string(), u);
            }
            None => self.run.clocks.complete(Stage::DaysToApply, payment_id, d, d),
        }
    }

    /// Apply unapplied cash to an invoice and post it. Returns the amount applied.
    fn apply_unapplied(&mut self, d: NaiveDate, payment_id: &str, invoice: &str) -> Result<Money, String> {
        let u = self.run.unapplied.get_mut(payment_id).ok_or_else(|| format!("payment {payment_id} has no unapplied cash"))?;
        let amt = cash::match_unapplied(u, &mut self.run.ar, invoice, d).map_err(|e| e.to_string())?;
        let drained = u.remaining.is_zero();
        self.post2(d, &format!("Match {payment_id} to {invoice}"), payment_id, Account::UnappliedCash, Account::AccountsReceivable, amt);
        self.mv(d, Pool::Ar, "cash applied", -amt);
        *self.run.applied_by_payment.entry(payment_id.to_string()).or_default() += amt;
        self.run.clocks.close(Stage::DaysToPay, invoice, d);
        if drained {
            self.run.clocks.close(Stage::DaysToApply, payment_id, d);
        }
        Ok(amt)
    }

    fn on_match(&mut self, d: NaiveDate, payment_id: &str, invoice: &str) {
        if let Err(e) = self.apply_unapplied(d, payment_id, invoice) {
            self.skip(d, format!("match {payment_id} -> {invoice} not applied: {e}"));
        }
    }

    // ---- AI ----

    fn on_ai_suggestion(&mut self, seq: usize, d: NaiveDate, payment_id: &str) {
        let Some(u) = self.run.unapplied.get(payment_id).cloned() else {
            self.skip(d, format!("ai_suggestion for {payment_id}: no unapplied cash"));
            return;
        };
        let open_invoices = self
            .run
            .ar
            .items()
            .iter()
            .filter(|i| i.invoice.customer() == u.customer && i.open > Money::ZERO)
            .map(|i| (i.invoice.id().to_string(), i.open))
            .collect();
        let ctx = MatchContext { seq, date: d, payment_id: payment_id.into(), customer: u.customer.clone(), unapplied: u.remaining, open_invoices };
        let Some(s) = self.replay.suggest_match(&ctx) else {
            self.skip(d, format!("ai_suggestion for {payment_id}: suggester returned nothing"));
            return;
        };
        let facts = GateFacts {
            payer: u.customer.clone(),
            unapplied: u.remaining,
            invoice: self.run.ar.get(&s.invoice).map(|i| (i.invoice.customer().to_string(), i.open)),
        };
        let decision = ai::gate(&self.opts.policy, &s, &facts);
        let mut row = AiLogRow {
            date: d,
            payment_id: s.payment_id.clone(),
            invoice: s.invoice.clone(),
            amount: s.amount,
            confidence: s.confidence,
            model: s.model.clone(),
            prompt_version: s.prompt_version.clone(),
            rationale: s.rationale.clone(),
            gate: "auto",
            reasons: String::new(),
            reviewer: String::new(),
            outcome: String::new(),
            ground_truth: s.ground_truth,
        };
        match decision {
            GateDecision::AutoApply => match self.apply_unapplied(d, &s.payment_id, &s.invoice) {
                Ok(a) => row.outcome = format!("auto-applied {a}"),
                Err(e) => row.outcome = format!("auto-apply failed: {e}"),
            },
            GateDecision::Review(why) => {
                row.gate = "review";
                row.reasons = why.join("; ");
                row.outcome = "pending review".into();
                self.except(d, "C-13", format!("{}->{}", s.payment_id, s.invoice), format!("routed to review: {}", row.reasons));
                self.pending.push(PendingReview { log_index: self.run.ai_log.len(), payment_id: s.payment_id.clone(), invoice: s.invoice.clone() });
            }
        }
        self.run.ai_log.push(row);
    }

    fn on_review(&mut self, d: NaiveDate, payment_id: &str, invoice: &str, approve: bool, reviewer: &str) {
        self.run.reviewers.push(reviewer.to_string());
        let Some(pos) = self.pending.iter().position(|p| p.payment_id == payment_id && p.invoice == invoice) else {
            self.skip(d, format!("review of {payment_id}->{invoice}: nothing pending"));
            return;
        };
        let log_index = self.pending[pos].log_index;
        if self.opts.policy.reviewer_conflicted(reviewer) {
            self.except(d, "C-17", payment_id, format!("{reviewer} changed the AI policy and may not review AI decisions; review refused"));
            self.run.ai_log[log_index].outcome = format!("review by {reviewer} refused (policy author); still pending");
            return;
        }
        self.pending.remove(pos);
        let outcome = if approve {
            match self.apply_unapplied(d, payment_id, invoice) {
                Ok(a) => format!("approved by reviewer; applied {a}"),
                Err(e) => format!("approved by reviewer; not applied: {e}"),
            }
        } else {
            "rejected by reviewer; cash stays unapplied".to_string()
        };
        let row = &mut self.run.ai_log[log_index];
        row.reviewer = reviewer.to_string();
        row.outcome = outcome;
    }

    // ---- collections ----

    fn on_dispute(&mut self, d: NaiveDate, invoice: &str, reason: &str) {
        let Some(item) = self.run.ar.get_mut(invoice) else {
            self.skip(d, format!("dispute on unknown invoice {invoice}"));
            return;
        };
        item.dispute_since = Some(d);
        item.dispute_reason = Some(format!("{} ({})", reason, collections::code_reason(reason)));
        self.run.clocks.open(Stage::DisputeCycle, invoice, d);
    }

    fn on_resolve(&mut self, d: NaiveDate, invoice: &str, outcome: Outcome, amount: Option<Money>) {
        let Some(item) = self.run.ar.get_mut(invoice) else {
            self.skip(d, format!("resolve_dispute on unknown invoice {invoice}"));
            return;
        };
        let stream = item.invoice.stream();
        match outcome {
            Outcome::Credit => {
                let amt = amount.unwrap_or(item.outstanding()).min(item.outstanding());
                let from_ded = amt.min(item.deduction);
                let from_ar = amt - from_ded;
                item.deduction -= from_ded;
                item.open -= from_ar;
                item.credited += amt;
                item.dispute_since = None;
                let n = self.run.credit_memos.iter().filter(|m| m.invoice == invoice).count();
                let memo_id = if n == 0 { format!("CM-{invoice}") } else { format!("CM-{invoice}-{}", n + 1) };
                self.post(
                    d,
                    &format!("Credit memo {memo_id}"),
                    &memo_id,
                    vec![Line::debit(stream, amt), Line::credit(Account::DeductionsReceivable, from_ded), Line::credit(Account::AccountsReceivable, from_ar)],
                );
                self.mv(d, Pool::Ar, "credit memos", -from_ar);
                self.run.credit_memos.push(CreditMemo { id: memo_id, invoice: invoice.into(), date: d, amount: amt });
            }
            Outcome::Collect => {
                let amt = amount.unwrap_or(item.deduction).min(item.deduction);
                item.deduction -= amt;
                item.open += amt;
                item.dispute_since = None;
                self.post2(d, &format!("Deduction collectible {invoice}"), invoice, Account::AccountsReceivable, Account::DeductionsReceivable, amt);
                self.mv(d, Pool::Ar, "deduction returned to AR", amt);
            }
        }
        self.run.clocks.close(Stage::DisputeCycle, invoice, d);
    }

    fn on_write_off(&mut self, d: NaiveDate, invoice: &str, amount: Money, posted_by: &str, approved_by: &str) {
        let mut log = WriteOffLog { date: d, invoice: invoice.into(), amount, posted_by: posted_by.into(), approved_by: approved_by.into(), applied: false };
        if let Err(v) = collections::check_write_off_authority(posted_by, approved_by) {
            self.except(d, "C-09", invoice, format!("write-off of {amount} rejected: {v}"));
            self.run.writeoffs.push(log);
            return;
        }
        let Some(item) = self.run.ar.get_mut(invoice) else {
            self.skip(d, format!("write_off on unknown invoice {invoice}"));
            self.run.writeoffs.push(log);
            return;
        };
        let amt = amount.min(item.outstanding());
        let from_ded = amt.min(item.deduction);
        let from_ar = amt - from_ded;
        item.deduction -= from_ded;
        item.open -= from_ar;
        item.written_off += amt;
        self.post(
            d,
            &format!("Write off {invoice}"),
            invoice,
            vec![Line::debit(Account::AllowanceForCreditLoss, amt), Line::credit(Account::DeductionsReceivable, from_ded), Line::credit(Account::AccountsReceivable, from_ar)],
        );
        self.mv(d, Pool::Ar, "written off", -from_ar);
        log.amount = amt;
        log.applied = true;
        self.run.writeoffs.push(log);
    }
}
