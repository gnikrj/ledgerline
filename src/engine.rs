//! The engine replays one scenario's events in date order and wires every module together.
//! One append-only ledger and one receivables register feed every report, so everything ties
//! by construction. `--as-of` time travel simply stops the replay at that date.

use crate::ai::{self, AiLogRow, AiPolicy, AiSuggestion, GateDecision, GateFacts, MatchContext, ReplaySuggester, Suggester};
use crate::billing::{self, Basis, BillingSource, Invoice, IssueContext, PaymentTerms, Receivables, ScheduleLine};
use crate::capability::{BillingTest, Capability, Entry, Profile, Rated, Rating, Registry};
use crate::cash::{self, BankFeed, BankLine, Unapplied};
use crate::collections;
use crate::contract::{Active, Contract, CreditCheck, Draft};
use crate::ledger::{Account, BalancedEntry, Ledger, Line};
use crate::metrics::{Clocks, Stage};
use crate::money::Money;
use crate::prebill::{self, DraftInvoice, PrebillPolicy, ReviewRow, ReviewedInvoice};
use crate::revenue::{self, CreditPool, Obligation};
use crate::scenario::{Decision, Event, EventKind, LineKind, MarketplaceDef, Outcome, PaymentMethod, Pricing, RootCause, Scenario};
use crate::metering::{Hold, HoldReason, Metering, ReadState, Reading, Silence, SourceTotal, Submission};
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
    pub prebill: PrebillPolicy,
    pub prebill_hash: String,
    pub prebill_source: String,
}

impl RunOptions {
    pub fn with_default_policy() -> RunOptions {
        RunOptions {
            as_of: None,
            policy: AiPolicy::builtin_default(),
            policy_hash: ai::sha256_hex(b"builtin-default"),
            policy_source: "built-in default (no policy file)".into(),
            prebill: PrebillPolicy::builtin_default(),
            prebill_hash: ai::sha256_hex(b"builtin-default"),
            prebill_source: "built-in default (no policy file)".into(),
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
    /// The month the usage belongs to.
    pub period: String,
    /// Billing units, after any conversion.
    pub quantity: u64,
    /// Units as metered.
    pub source_quantity: u64,
    pub peak_day: u64,
    pub pricing: Pricing,
    pub commit_minimum: Option<Money>,
    pub credit_applied: Money,
    pub invoice_amount: Money,
    pub contract: String,
    pub line: String,
    pub month_days: u32,
    /// Last day of usage the invoice covers (month end, or the day before a mid-month cut).
    pub segment_end: NaiveDate,
}

/// What converting and rounding did to one invoice (section 16.3, C-47).
#[derive(Debug, Clone)]
pub struct ResidualRow {
    pub capability: String,
    pub contract: String,
    pub period: String,
    pub invoice: String,
    pub exact: Decimal,
    pub billed: u64,
    /// Billed less exact: positive means rounding added units.
    pub residual: Decimal,
    pub value: Money,
    pub within_tolerance: bool,
}

/// Trial-credit memo ledger (section 14.3). Not GL: trial credits carry no consideration.
#[derive(Debug, Clone)]
pub struct PromoRow {
    pub date: NaiveDate,
    pub contract: String,
    pub line: String,
    pub event: &'static str,
    pub amount: Money,
    pub reference: String,
}

/// A spend or credit-consumption notification (section 14.6). Alerts never cap usage.
#[derive(Debug, Clone)]
pub struct AlertRow {
    pub date: NaiveDate,
    pub customer: String,
    pub alert: &'static str,
    pub reference: String,
    pub pct: u32,
    pub base: Money,
    pub amount: Money,
}

/// Payer-side activity: card charges, failures, suspensions, thresholds, marketplace fees, plan and payer changes.
#[derive(Debug, Clone)]
pub struct BillingRow {
    pub date: NaiveDate,
    pub customer: String,
    pub event: &'static str,
    pub reference: String,
    pub amount: Money,
    pub detail: String,
}

#[derive(Debug, Clone)]
pub struct ThresholdRow {
    pub date: NaiveDate,
    pub customer: String,
    pub threshold: Money,
    pub uninvoiced: Money,
    pub invoices: Vec<String>,
    pub left_after: Money,
}

#[derive(Debug, Clone)]
pub struct PlanChange {
    pub contract: String,
    pub line: String,
    pub requested: NaiveDate,
    pub effective: NaiveDate,
    pub plan: String,
    pub pricing: Pricing,
}

#[derive(Debug, Clone)]
pub struct MarketplaceFee {
    pub invoice: String,
    pub marketplace: String,
    pub fee_pct: Decimal,
    pub amount: Money,
    pub fee: Money,
    /// Settled by a disbursement.
    pub settled: bool,
    /// Reversed because a backup card paid instead.
    pub reversed: bool,
}

#[derive(Debug, Clone)]
pub struct Disbursement {
    pub date: NaiveDate,
    pub payment_id: String,
    pub marketplace: String,
    pub net: Money,
    pub expected_net: Money,
    pub cash_applied: Money,
    pub ar_relieved: Money,
    pub fees_relieved: Money,
    pub invoices: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct FailedCharge {
    pub invoice: String,
    pub customer: String,
    pub failed: NaiveDate,
    pub collected: Option<NaiveDate>,
    pub suspended: Option<NaiveDate>,
}

/// Credit left in each pool at the as-of date, after this month's usage so far (section 14.3).
#[derive(Debug, Clone)]
pub struct CreditPoolRow {
    pub contract: String,
    pub line: String,
    pub promo: bool,
    pub funded: Money,
    pub remaining: Money,
    pub expires: NaiveDate,
    pub expired: bool,
}

/// A card customer's position against its payment threshold at the as-of date.
#[derive(Debug, Clone)]
pub struct PaygRow {
    pub customer: String,
    pub threshold: Money,
    pub uninvoiced: Money,
    pub threshold_invoices_paid: u32,
    pub suspended: bool,
}

/// Days of grace after a failed card charge before the organization is suspended.
pub const CARD_GRACE_DAYS: i64 = 14;

/// Pay-as-you-go card threshold for a customer with `paid` successful threshold payments.
pub fn card_threshold(paid: u32) -> Money {
    match paid {
        0 => Money::parse("1000.00"),
        1 => Money::parse("5000.00"),
        _ => Money::parse("10000.00"),
    }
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
    pub root_cause: RootCause,
    /// For a billing error, the pre-bill check that should have caught it, if one was named.
    pub missed_check: Option<String>,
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
    pub promo_ledger: Vec<PromoRow>,
    pub alerts: Vec<AlertRow>,
    pub billing_log: Vec<BillingRow>,
    pub thresholds: Vec<ThresholdRow>,
    pub plan_changes: Vec<PlanChange>,
    pub marketplace_fees: Vec<MarketplaceFee>,
    pub disbursements: Vec<Disbursement>,
    pub failed_charges: Vec<FailedCharge>,
    /// How each invoice was billed: invoice, card or marketplace.
    pub payer: BTreeMap<String, &'static str>,
    /// Customers suspended at the as-of date, with the suspension date.
    pub suspended: BTreeMap<String, NaiveDate>,
    /// Card customers against their payment thresholds at the as-of date.
    pub payg: Vec<PaygRow>,
    pub credit_pools: Vec<CreditPoolRow>,
    pub metering: Metering,
    pub registry: Registry,
    pub residuals: Vec<ResidualRow>,
    /// First date each capability's usage was billed (invoiced or drawn from paid credits).
    pub capability_billed: BTreeMap<String, NaiveDate>,
    pub prebill_on: bool,
    pub prebill_policy: PrebillPolicy,
    pub prebill_hash: String,
    pub prebill_source: String,
    pub reviews: Vec<ReviewRow>,
    /// Signed price of every usage and commit line, by (contract, line). Amendments are in `plan_changes`.
    pub signed_prices: BTreeMap<(String, String), (String, Pricing)>,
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

    /// The price the customer agreed to for a line on a date: the contract, then its amendments. It
    /// never looks at the billing setup, so comparing the two is a real test (section 17.3).
    pub fn price_in_force(&self, contract: &str, line: &str, on: NaiveDate) -> Option<&Pricing> {
        self.plan_changes
            .iter()
            .filter(|p| p.contract == contract && p.line == line && p.effective <= on)
            .max_by_key(|p| p.effective)
            .map(|p| &p.pricing)
            .or_else(|| self.signed_prices.get(&(contract.to_string(), line.to_string())).map(|p| &p.1))
    }

    /// The same for whichever line of a contract bills a metric.
    pub fn metric_price(&self, contract: &str, metric: &str, on: NaiveDate) -> Option<&Pricing> {
        let line = self.signed_prices.iter().find(|(k, v)| k.0 == contract && v.0 == metric).map(|(k, _)| &k.1)?;
        self.price_in_force(contract, line, on)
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
    /// Current pricing per usage line after plan changes (absent = the contract's pricing).
    pricing: HashMap<String, Pricing>,
    /// Segments cut so far per month.
    segs: HashMap<String, u32>,
    /// Gross and quantity already invoiced in earlier segments, per (line, month).
    seg_gross: HashMap<(String, String), Money>,
    seg_qty: HashMap<(String, String), u64>,
    /// Gross usage invoiced per month (spend alerts).
    billed_gross: HashMap<String, Money>,
    /// Prices put into the billing setup after signing: (line, effective, pricing), in entry order.
    price_log: Vec<(String, NaiveDate, Pricing)>,
    /// Month totals per line, for comparing one bill run with the next: month -> (quantity, charges).
    line_months: HashMap<String, BTreeMap<String, (u64, Money)>>,
}

/// Credits taken from each pool (by position) to cover a draft or an invoice.
type Takes = Vec<(usize, Money)>;

/// Everything needed to rebuild a draft after its cause is fixed (section 17.4).
#[derive(Clone)]
struct DraftBasis {
    line: String,
    kind: LineKind,
    metric: String,
    label: String,
    segment: Option<u32>,
    records: Vec<UsageRecord>,
    commit_min: Option<Money>,
    post_on: NaiveDate,
    takes: Takes,
    /// Paid and total credits available before this draft drew on them.
    paid_credits: Money,
    all_credits: Money,
}

/// Credit pools in the order usage draws them: earliest expiry first, trial before paid on a tie.
fn draw_order(pools: &[CreditPool]) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..pools.len()).filter(|&i| !pools[i].expired).collect();
    idx.sort_by_key(|&i| (pools[i].expires, !pools[i].promo));
    idx
}

/// Take credits in drawing order. Returns what came out of each pool.
fn draw_credits(pools: &mut [CreditPool], amount: Money) -> Takes {
    let mut left = amount;
    let mut takes = vec![];
    for i in draw_order(pools) {
        let take = pools[i].draw(left);
        if !take.is_zero() {
            left -= take;
            takes.push((i, take));
        }
    }
    takes
}

/// Usage rated but not yet invoiced on one contract.
struct Provisional {
    gross: Money,
    /// Part of `gross` on usage lines (the part credits can cover).
    usage_gross: Money,
    /// After available credits.
    net: Money,
}

enum Action {
    Plan { contract: String, line: String, plan: String, pricing: Pricing, requested: NaiveDate },
    Method { customer: String, to: PaymentMethod },
}

struct CustState {
    method: PaymentMethod,
    threshold_paid: u32,
    spend_alert: Option<Money>,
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
    /// meter -> (billing metric, reports daily)
    catalog: BTreeMap<String, (String, bool)>,
    /// service -> contract
    registry: BTreeMap<String, String>,
    replay: ReplaySuggester,
    pending: Vec<PendingReview>,
    provision_tracked: BTreeSet<String>,
    provisioned: BTreeSet<String>,
    actions: Vec<(NaiveDate, Action)>,
    cust: BTreeMap<String, CustState>,
    card_queue: Vec<String>,
    fail_flags: BTreeSet<String>,
    alerts_fired: BTreeSet<(String, String, u32)>,
    threshold_invoices: BTreeSet<String>,
    /// Usage invoices waiting in pre-bill review, by invoice id.
    drafts: BTreeMap<String, (DraftInvoice, DraftBasis)>,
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
        promo_ledger: vec![],
        alerts: vec![],
        billing_log: vec![],
        thresholds: vec![],
        plan_changes: vec![],
        marketplace_fees: vec![],
        disbursements: vec![],
        failed_charges: vec![],
        payer: BTreeMap::new(),
        suspended: BTreeMap::new(),
        payg: vec![],
        credit_pools: vec![],
        metering: Metering::default(),
        registry: Registry::default(),
        residuals: vec![],
        capability_billed: BTreeMap::new(),
        prebill_on: sc.prebill_review,
        prebill_policy: opts.prebill.clone(),
        prebill_hash: opts.prebill_hash.clone(),
        prebill_source: opts.prebill_source.clone(),
        reviews: vec![],
        signed_prices: sc
            .contracts
            .iter()
            .flat_map(|k| k.lines.iter().filter_map(|l| Some(((k.id.clone(), l.id.clone()), (l.metric.clone()?, l.pricing.clone()?)))))
            .collect(),
    };
    let mut e = Engine {
        sc,
        opts,
        run,
        cstates: BTreeMap::new(),
        held: BTreeMap::new(),
        feed: BankFeed::new(),
        meter: UsageMeter::default(),
        catalog: sc.meters.iter().map(|m| (m.meter.clone(), (m.metric.clone(), m.daily))).collect(),
        registry: sc.services.iter().map(|s| (s.service.clone(), s.contract.clone())).collect(),
        replay,
        pending: vec![],
        provision_tracked,
        provisioned: BTreeSet::new(),
        actions: vec![],
        cust: sc.customers.iter().map(|c| (c.id.clone(), CustState { method: c.payment_method, threshold_paid: 0, spend_alert: c.spend_alert })).collect(),
        card_queue: vec![],
        fail_flags: BTreeSet::new(),
        alerts_fired: BTreeSet::new(),
        threshold_invoices: BTreeSet::new(),
        drafts: BTreeMap::new(),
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
            self.start_of_day(day);
            self.bill_due(day);
            if let Some(idxs) = by_date.get(&day) {
                for &i in idxs {
                    let ev = &self.sc.events[i];
                    self.handle(i, ev);
                }
            }
            // second pass so invoices triggered by today's events (e.g. a modification) are dated today
            self.bill_due(day);
            self.end_of_day(day);
            let Some(next) = day.succ_opt() else { break };
            day = next;
        }
    }

    fn finish(mut self) -> Run {
        for (id, c) in self.cust.iter().filter(|(_, c)| c.method == PaymentMethod::Card) {
            let uninvoiced: Money = self.contracts_of(id).iter().map(|k| Self::provisional(&self.run.registry, &self.cstates[k], None).net).sum();
            self.run.payg.push(PaygRow {
                customer: id.clone(),
                threshold: card_threshold(c.threshold_paid),
                uninvoiced,
                threshold_invoices_paid: c.threshold_paid,
                suspended: self.run.suspended.contains_key(id),
            });
        }
        for (id, cs) in &self.cstates {
            let mut pending = Self::provisional(&self.run.registry, cs, None).usage_gross;
            let mut left: Vec<Money> = cs.pools.iter().map(|p| if p.expired { Money::ZERO } else { p.balance }).collect();
            for i in draw_order(&cs.pools) {
                let take = pending.min(left[i]);
                pending -= take;
                left[i] -= take;
            }
            for (p, remaining) in cs.pools.iter().zip(left) {
                self.run.credit_pools.push(CreditPoolRow { contract: id.clone(), line: p.line.clone(), promo: p.promo, funded: p.funded, remaining, expires: p.expires, expired: p.expired });
            }
        }
        for (id, cs) in &self.cstates {
            for u in cs.periods.values().flat_map(|p| p.records()) {
                *self.run.metering.open_qty.entry((id.clone(), u.metric.clone())).or_default() += u.quantity;
            }
        }
        for id in self.cstates.keys() {
            self.run.status.insert(id.clone(), "active");
        }
        for id in self.held.keys() {
            self.run.status.insert(id.clone(), "credit_hold");
        }
        for (id, cs) in &self.cstates {
            if self.run.suspended.contains_key(cs.contract.customer()) {
                self.run.status.insert(id.clone(), "suspended");
            }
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

    fn method(&self, customer: &str) -> PaymentMethod {
        self.cust.get(customer).map_or(PaymentMethod::Invoice, |c| c.method)
    }

    fn marketplace(&self, customer: &str) -> Option<MarketplaceDef> {
        self.sc.customers.iter().find(|c| c.id == customer).and_then(|c| c.marketplace.clone())
    }

    fn blog(&mut self, date: NaiveDate, customer: &str, event: &'static str, reference: impl Into<String>, amount: Money, detail: impl Into<String>) {
        self.run.billing_log.push(BillingRow { date, customer: customer.into(), event, reference: reference.into(), amount, detail: detail.into() });
    }

    fn terms(&self, customer: &str) -> PaymentTerms {
        // self-serve card invoices are due on receipt and charged straight away (section 14.4)
        if self.method(customer) == PaymentMethod::Card {
            return PaymentTerms::net(0);
        }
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
            let open_ar = self.run.ar.customer_exposure(&def.customer);
            let mut limit = cust.credit_limit;
            if self.method(&def.customer) == PaymentMethod::Marketplace {
                // collection risk sits with the marketplace, so the end customer's limit is not applied
                limit = limit.max(open_ar + draft.fixed_value());
                self.skip(day, format!("{}: marketplace-billed, end-customer credit limit not applied", def.id));
            }
            let check = CreditCheck::new(limit, open_ar, draft.fixed_value());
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
        let mut pools = vec![];
        for l in contract.lines().iter().filter(|l| l.kind == LineKind::PromoCredits) {
            let expires = l.expires.unwrap_or(contract.end());
            pools.push(CreditPool { line: l.id.clone(), funded: l.amount, balance: l.amount, expires, expired: false, promo: true });
            self.run.promo_ledger.push(PromoRow {
                date: contract.start(),
                contract: contract.id().into(),
                line: l.id.clone(),
                event: "funded",
                amount: l.amount,
                reference: format!("trial credits, expire {expires}"),
            });
        }
        self.cstates.insert(
            contract.id().to_string(),
            CState {
                contract,
                sched,
                amounts,
                periods: BTreeMap::new(),
                pools,
                history: HashMap::new(),
                delivered: BTreeSet::new(),
                pricing: HashMap::new(),
                segs: HashMap::new(),
                seg_gross: HashMap::new(),
                seg_qty: HashMap::new(),
                billed_gross: HashMap::new(),
                price_log: vec![],
                line_months: HashMap::new(),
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
                promo: false,
            });
        }
        self.book_invoice(ReviewedInvoice::outside_review(inv));
    }

    fn book_invoice(&mut self, reviewed: ReviewedInvoice) {
        let inv = reviewed.invoice();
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
        let (id, customer, amount) = (inv.id().to_string(), inv.customer().to_string(), inv.amount());
        self.run.ar.add(reviewed);
        let method = self.method(&customer);
        self.run.payer.insert(id.clone(), method.name());
        match method {
            PaymentMethod::Invoice => {}
            PaymentMethod::Card => self.card_queue.push(id),
            PaymentMethod::Marketplace => {
                if let Some(m) = self.marketplace(&customer) {
                    let fee = amount.times(m.fee_pct / Decimal::from(100)).round_cents();
                    self.post2(date, &format!("Marketplace fee accrued {id}"), &id, Account::MarketplaceFees, Account::AccruedMarketplaceFees, fee);
                    self.blog(date, &customer, "marketplace fee accrued", &id, fee, format!("{} fee {}% of {amount}", m.name, m.fee_pct));
                    self.run.marketplace_fees.push(MarketplaceFee { invoice: id, marketplace: m.name, fee_pct: m.fee_pct, amount, fee, settled: false, reversed: false });
                }
            }
        }
    }

    // ---- events ----

    fn handle(&mut self, seq: usize, ev: &Event) {
        let d = ev.date;
        match &ev.kind {
            EventKind::Provision { contract } => self.on_provision(d, contract),
            EventKind::Usage { event_id, contract, metric, quantity } => self.on_usage(d, event_id, contract, metric, *quantity),
            EventKind::MeterRead { event_id, service, meter, quantity, used_on } => self.on_meter_read(d, event_id, service, meter, *quantity, used_on.unwrap_or(d)),
            EventKind::SourceTotal { service, meter, used_on, quantity } => self.on_source_total(d, service, meter, *used_on, *quantity),
            EventKind::RegisterService { service, contract } => self.on_register_service(d, service, contract),
            EventKind::MapMeter { meter, metric } => self.on_map_meter(d, meter, metric),
            EventKind::MeteringRejected { contract, metric, used_on, reason } => self.on_metering_rejected(d, contract, metric, *used_on, reason),
            EventKind::MeteringAccepted { contract, metric, used_on } => self.on_metering_accepted(d, contract, metric, *used_on),
            EventKind::ClosePeriod { period } => self.on_close_period(d, period),
            EventKind::ServicesComplete { contract, line } => self.on_services_complete(d, contract, line),
            EventKind::DeliverData { contract, line } => self.on_deliver_data(d, contract, line),
            EventKind::Modify { contract, line, new_amount, effective } => self.on_modify(d, contract, line, *new_amount, *effective),
            EventKind::Payment { payment_id, customer, amount, remittance, reason } => {
                self.on_payment(d, payment_id, customer, *amount, remittance, reason.clone())
            }
            EventKind::Match { payment_id, invoice } => self.on_match(d, payment_id, invoice),
            EventKind::Dispute { invoice, reason } => self.on_dispute(d, invoice, reason),
            EventKind::ResolveDispute { invoice, outcome, amount, root_cause, missed_check } => self.on_resolve(d, invoice, *outcome, *amount, *root_cause, missed_check.clone()),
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
            EventKind::ChangePlan { contract, line, effective, plan, pricing } => self.on_change_plan(d, contract, line, *effective, plan, pricing),
            EventKind::ChargeFailed { invoice } => self.on_charge_failed(d, invoice),
            EventKind::ChargeRetry { invoice } => self.on_charge_retry(d, invoice),
            EventKind::MarketplaceDisbursement { payment_id, marketplace, amount, invoices } => {
                self.on_disbursement(d, payment_id, marketplace, *amount, invoices)
            }
            EventKind::ChangePaymentMethod { customer, to, effective } => self.on_change_method(d, customer, *to, *effective),
            EventKind::SetSpendAlert { customer, amount } => self.on_set_spend_alert(d, customer, *amount),
            EventKind::RegisterCapability { capability, meter, metric, billing_unit, source_unit, daily, owner } => {
                let profile = Profile {
                    capability: capability.clone(),
                    meter: meter.clone(),
                    metric: metric.clone(),
                    billing_unit: billing_unit.clone(),
                    source_unit: source_unit.clone().unwrap_or_else(|| billing_unit.clone()),
                    owner: owner.clone(),
                    requested_on: d,
                };
                self.on_register_capability(d, profile, *daily)
            }
            EventKind::SetCapabilityRating { capability, price_ref, credits_per_unit, conversion, cost_per_unit } => {
                let price = match (price_ref, credits_per_unit) {
                    (Some(r), None) => self.sc.rate_card.iter().find(|x| x.price_ref == *r).map(|x| (r.clone(), x.pricing.clone())).ok_or_else(|| format!("{r} is not on the rate card")),
                    (None, Some(c)) if *c > Decimal::ZERO => Ok((format!("{c} credits per unit"), Pricing::Flat { unit_price: *c })),
                    _ => Err("give a rate-card line or a number of credits, not both".to_string()),
                };
                let rating = price.map(|(price_label, list_price)| Rating { price_label, list_price, conversion: conversion.clone(), cost_per_unit: *cost_per_unit });
                self.on_capability_rating(d, capability, rating)
            }
            EventKind::AddBillingTest { test_id, capability, readings, expected } => {
                self.on_billing_test(d, capability, BillingTest { id: test_id.clone(), readings: readings.clone(), expected: expected.clone() })
            }
            EventKind::RevenueSignoff { capability, by, note } => self.on_revenue_signoff(d, capability, by, note),
            EventKind::GoLive { capability } => self.on_go_live(d, capability),
            EventKind::ReleaseDraft { invoice, by, reason } => self.on_release_draft(d, invoice, by, reason),
            EventKind::CorrectDraft { invoice, by, root_cause, reason } => self.on_correct_draft(d, invoice, by, root_cause, reason),
            EventKind::VoidDraft { invoice, by, reason } => self.on_void_draft(d, invoice, by, reason),
            EventKind::LoadPrice { contract, line, effective, pricing, by } => self.on_load_price(d, contract, line, *effective, pricing, by),
            EventKind::TopUpCredits { contract, line, amount, expires } => self.on_top_up(d, contract, line, *amount, *expires),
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

    /// Usage already totalled by contract. It goes through the same intake as raw readings.
    fn on_usage(&mut self, d: NaiveDate, event_id: &str, contract: &str, metric: &str, quantity: u64) {
        self.intake(Reading {
            event_id: event_id.into(),
            service: contract.into(),
            meter: metric.into(),
            used_on: d,
            arrived: d,
            quantity,
            contract: Some(contract.into()),
            metric: Some(metric.into()),
            state: ReadState::Booked,
            to_marketplace: false,
        });
    }

    fn on_meter_read(&mut self, d: NaiveDate, event_id: &str, service: &str, meter: &str, quantity: u64, used_on: NaiveDate) {
        if used_on > d {
            self.skip(d, format!("reading {event_id} ignored: used_on {used_on} is after it arrived"));
            return;
        }
        self.intake(Reading {
            event_id: event_id.into(),
            service: service.into(),
            meter: meter.into(),
            used_on,
            arrived: d,
            quantity,
            // readings re-sent for usage that was totalled by contract name the contract itself
            contract: self.registry.get(service).cloned().or_else(|| self.cstates.contains_key(service).then(|| service.to_string())),
            metric: self.catalog.get(meter).map(|m| m.0.clone()).or_else(|| self.cstates.contains_key(service).then(|| meter.to_string())),
            state: ReadState::Booked,
            to_marketplace: false,
        });
    }

    /// Every reading enters here and leaves with exactly one state (C-42).
    fn intake(&mut self, mut r: Reading) {
        let d = r.arrived;
        if let Some(why) = self.refusal(d, &r) {
            self.skip(d, why);
            r.state = ReadState::Refused;
            self.run.metering.readings.push(r);
            return;
        }
        self.run.usage_events_seen += 1;
        if !self.meter.accept(&r.event_id) {
            self.except(d, "C-04", &r.event_id, "duplicate usage event_id ignored");
            r.state = ReadState::Duplicate;
            self.run.metering.readings.push(r);
            return;
        }
        self.place(d, &mut r);
        let (service, meter, day) = (r.service.clone(), r.meter.clone(), r.used_on);
        self.run.metering.readings.push(r);
        self.note_arrival(d, &service, &meter, day);
    }

    /// A reading for a contract that isn't active, or a customer suspended for non-payment.
    fn refusal(&self, _d: NaiveDate, r: &Reading) -> Option<String> {
        let contract = r.contract.as_deref()?;
        let id = &r.event_id;
        let Some(cs) = self.cstates.get(contract) else {
            let why = if self.held.contains_key(contract) { "contract is on credit hold" } else { "contract is not active" };
            return Some(format!("usage {id} for {contract} skipped: {why}"));
        };
        let customer = cs.contract.customer();
        self.run.suspended.contains_key(customer).then(|| format!("usage {id} skipped: {customer} is suspended for non-payment"))
    }

    /// Book a reading to its contract's open period, or hold it with a reason (C-43).
    fn place(&mut self, d: NaiveDate, r: &mut Reading) {
        let hold = match (&r.contract, &r.metric) {
            (None, _) => Some(HoldReason::NoContract),
            (_, None) => Some(HoldReason::NoPrice),
            (Some(k), Some(m)) => match self.cstates.get(k) {
                None => Some(HoldReason::NoContract),
                Some(cs) if !cs.contract.lines().iter().any(|l| l.metric.as_deref() == Some(m)) => Some(HoldReason::NoPrice),
                // usage sent by contract id is already attributed; the term test is for raw readings
                Some(cs) if r.service != *k && (r.used_on < cs.contract.start() || r.used_on > cs.contract.end()) => Some(HoldReason::OutsideTerm),
                Some(_) if !self.run.registry.is_live(m) => Some(HoldReason::CapabilityNotLive),
                Some(_) => None,
            },
        };
        if let Some(reason) = hold {
            r.state = ReadState::Held(reason);
            if !self.run.metering.holds.iter().any(|h| h.service == r.service && h.meter == r.meter && h.reason == reason) {
                let control = if reason == HoldReason::CapabilityNotLive { "C-46" } else { "C-43" };
                self.except(d, control, format!("{}/{}", r.service, r.meter), format!("reading held, not billed: {}", reason.text()));
                self.run.metering.holds.push(Hold { service: r.service.clone(), meter: r.meter.clone(), reason, since: d });
            }
            return;
        }
        let (contract, metric) = (r.contract.clone().unwrap_or_default(), r.metric.clone().unwrap_or_default());
        r.state = ReadState::Booked;
        r.to_marketplace = self.book(d, &r.event_id, &contract, &metric, r.quantity, r.used_on);
    }

    /// Put priced usage in the open period for its date. Returns true if it was also sent to a marketplace.
    fn book(&mut self, d: NaiveDate, event_id: &str, contract: &str, metric: &str, quantity: u64, used_on: NaiveDate) -> bool {
        if self.run.plan_changes.iter().any(|p| p.contract == contract && p.effective > used_on) {
            self.skip(d, format!("usage {event_id} dated before a plan change arrived late; rated in the open segment at the current plan"));
        }
        let natural = usage::period_of(used_on);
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
            date: used_on,
            booked_period: booked.clone(),
            quantity,
            cutoff,
            booked_into_closed_period: bad,
        });
        if let Some(cs) = self.cstates.get_mut(contract) {
            cs.periods
                .entry(booked.clone())
                .or_insert_with(|| UsagePeriod::new(contract, booked))
                .add(UsageRecord { event_id: event_id.into(), date: used_on, metric: metric.into(), quantity });
        }
        let customer = self.cstates[contract].contract.customer().to_string();
        let marketplace = self.method(&customer) == PaymentMethod::Marketplace;
        if marketplace {
            self.submit(contract, metric, used_on, quantity);
        }
        marketplace
    }

    // ---- metering controls (section 15) ----

    fn submit(&mut self, contract: &str, metric: &str, day: NaiveDate, quantity: u64) {
        let key = (contract.to_string(), metric.to_string(), day);
        self.run.metering.submissions.entry(key).or_insert(Submission { quantity: 0, rejected: None, accepted_again: None, value: None }).quantity += quantity;
    }

    /// A switch to a marketplace sends it the usage not invoiced yet (section 14.4).
    fn submit_open(&mut self, customer: &str) {
        let ids = self.contracts_of(customer);
        let mut send = vec![];
        let m = &mut self.run.metering;
        for r in m.readings.iter_mut().filter(|r| r.state == ReadState::Booked && !r.to_marketplace && !m.billed_on.contains_key(&r.event_id)) {
            if let (Some(k), Some(metric)) = (&r.contract, &r.metric)
                && ids.contains(k)
            {
                r.to_marketplace = true;
                send.push((k.clone(), metric.clone(), r.used_on, r.quantity));
            }
        }
        for (k, metric, day, q) in send {
            self.submit(&k, &metric, day, q);
        }
    }

    /// Value of a quantity at the line's current price, where one unit has one price (flat, daily average).
    fn value_of(&self, contract: &str, metric: &str, quantity: u64, day: NaiveDate) -> Option<Money> {
        let cs = self.cstates.get(contract)?;
        let l = cs.contract.lines().iter().find(|l| l.metric.as_deref() == Some(metric))?;
        let p = cs.pricing.get(&l.id).or(l.pricing.as_ref())?;
        let cap = self.run.registry.live(metric)?;
        let rec = UsageRecord { event_id: String::new(), date: day, metric: metric.into(), quantity };
        matches!(p, Pricing::Flat { .. } | Pricing::DailyAverage { .. })
            .then(|| cap.rate_open(&[rec], metric, p, usage::month_days(&usage::period_of(day))).amount)
    }

    /// The contract and metric a product meter bills to, once mapped.
    fn target(&self, service: &str, meter: &str) -> Option<(String, String)> {
        if let Some(k) = self.registry.get(service) {
            return Some((k.clone(), self.catalog.get(meter)?.0.clone()));
        }
        self.cstates.contains_key(service).then(|| (service.to_string(), meter.to_string()))
    }

    /// Update the completeness and silence checks for one service, meter and day.
    fn note_arrival(&mut self, d: NaiveDate, service: &str, meter: &str, day: NaiveDate) {
        if let Some(i) = self.run.metering.totals.iter().position(|t| t.service == service && t.meter == meter && t.used_on == day) {
            self.run.metering.totals[i].received = self.run.metering.received(service, meter, day);
            self.check_total(d, i);
        }
        if self.catalog.get(meter).is_some_and(|m| m.1) {
            let key = (service.to_string(), meter.to_string());
            let seen = self.run.metering.days_seen.entry(key.clone()).or_default();
            seen.insert(day);
            let seen = seen.clone();
            for s in self.run.metering.silences.iter_mut().filter(|s| s.cleared.is_none() && s.service == key.0 && s.meter == key.1) {
                if s.from.iter_days().take_while(|x| *x <= s.to).all(|x| seen.contains(&x)) {
                    s.cleared = Some(d);
                }
            }
        }
    }

    fn check_total(&mut self, d: NaiveDate, i: usize) {
        let t = self.run.metering.totals[i].clone();
        let gap = i128::from(t.reported) - i128::from(t.received);
        if gap == 0 {
            if t.flagged.is_some() && t.cleared.is_none() {
                self.run.metering.totals[i].cleared = Some(d);
            }
            return;
        }
        if t.flagged.is_some() && t.cleared.is_none() {
            return;
        }
        let size = u64::try_from(gap.unsigned_abs()).unwrap_or(u64::MAX);
        let value = self.target(&t.service, &t.meter).and_then(|(k, m)| self.value_of(&k, &m, size, t.used_on));
        let worth = value.map(|v| format!(", worth {v}")).unwrap_or_default();
        let what = if gap > 0 { format!("{size} missing") } else { format!("{size} too many") };
        self.except(d, "C-42", format!("{}/{}", t.service, t.meter), format!("product metered {} on {}, billing received {}: {what}{worth}", t.reported, t.used_on, t.received));
        let row = &mut self.run.metering.totals[i];
        (row.flagged, row.cleared, row.value, row.first_gap) = (Some(d), None, value, gap);
    }

    fn on_source_total(&mut self, d: NaiveDate, service: &str, meter: &str, used_on: NaiveDate, quantity: u64) {
        let received = self.run.metering.received(service, meter, used_on);
        let at = self.run.metering.totals.iter().position(|t| t.service == service && t.meter == meter && t.used_on == used_on);
        let i = match at {
            Some(i) => {
                // a restated product total replaces the earlier one
                self.run.metering.totals[i].reported = quantity;
                i
            }
            None => {
                self.run.metering.totals.push(SourceTotal {
                    service: service.into(),
                    meter: meter.into(),
                    used_on,
                    reported: quantity,
                    received,
                    flagged: None,
                    cleared: None,
                    value: None,
                    first_gap: 0,
                });
                self.run.metering.totals.len() - 1
            }
        };
        self.check_total(d, i);
    }

    fn on_register_service(&mut self, d: NaiveDate, service: &str, contract: &str) {
        if !self.require_active(d, contract, &format!("register_service {service}")) {
            return;
        }
        if let Some(now) = self.registry.get(service) {
            self.skip(d, format!("register_service {service} ignored: already registered to {now}"));
            return;
        }
        self.registry.insert(service.into(), contract.into());
        self.release_held(d);
    }

    fn on_map_meter(&mut self, d: NaiveDate, meter: &str, metric: &str) {
        self.catalog.entry(meter.into()).or_insert((metric.into(), false));
        self.release_held(d);
    }

    /// Try every held reading again. Usage keeps its own date, so a closed month goes through C-07.
    fn release_held(&mut self, d: NaiveDate) {
        let mut readings = std::mem::take(&mut self.run.metering.readings);
        for r in readings.iter_mut().filter(|r| matches!(r.state, ReadState::Held(_))) {
            if r.contract.is_none() {
                r.contract = self.registry.get(&r.service).cloned();
            }
            if r.metric.is_none() {
                r.metric = self.catalog.get(&r.meter).map(|m| m.0.clone());
            }
            if let Some(why) = self.refusal(d, r) {
                self.skip(d, why);
                r.state = ReadState::Refused;
                continue;
            }
            self.place(d, r);
        }
        self.run.metering.readings = readings;
    }

    fn on_metering_rejected(&mut self, d: NaiveDate, contract: &str, metric: &str, used_on: NaiveDate, reason: &str) {
        let key = (contract.to_string(), metric.to_string(), used_on);
        let Some(q) = self.run.metering.submissions.get(&key).map(|s| s.quantity) else {
            self.skip(d, format!("metering_rejected ignored: no marketplace record for {contract} {metric} on {used_on}"));
            return;
        };
        let value = self.value_of(contract, metric, q, used_on);
        let worth = value.map(|v| format!(", worth {v}")).unwrap_or_default();
        self.except(d, "C-45", format!("{contract}/{metric}"), format!("marketplace rejected the {used_on} metering record of {q}{worth}: {reason}"));
        if let Some(s) = self.run.metering.submissions.get_mut(&key) {
            (s.rejected, s.accepted_again, s.value) = (Some((d, reason.into())), None, value);
        }
    }

    fn on_metering_accepted(&mut self, d: NaiveDate, contract: &str, metric: &str, used_on: NaiveDate) {
        let key = (contract.to_string(), metric.to_string(), used_on);
        match self.run.metering.submissions.get_mut(&key) {
            Some(s) if s.open() => s.accepted_again = Some(d),
            _ => self.skip(d, format!("metering_accepted ignored: no rejected record for {contract} {metric} on {used_on}")),
        }
    }

    /// Daily meters get one day to arrive. If yesterday is still missing, the meter has gone quiet (C-44).
    fn check_silence(&mut self, day: NaiveDate) {
        let Some(y) = day.pred_opt() else { return };
        let quiet: Vec<(String, String)> = self
            .run
            .metering
            .days_seen
            .iter()
            .filter(|(_, days)| days.first().is_some_and(|f| *f < y) && !days.contains(&y))
            .map(|(k, _)| k.clone())
            .filter(|(service, _)| {
                self.registry.get(service).and_then(|k| self.cstates.get(k)).is_some_and(|cs| y <= cs.contract.end() && !self.run.suspended.contains_key(cs.contract.customer()))
            })
            .collect();
        for (service, meter) in quiet {
            if let Some(s) = self.run.metering.silences.iter_mut().find(|s| s.service == service && s.meter == meter && s.cleared.is_none() && s.to.succ_opt() == Some(y)) {
                s.to = y;
                continue;
            }
            self.except(day, "C-44", format!("{service}/{meter}"), format!("daily meter reported nothing for {y}"));
            self.run.metering.silences.push(Silence { service, meter, from: y, to: y, flagged: day, cleared: None });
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
        // 2. Usage and commit lines: rate the month's last segment and invoice in arrears.
        let (start, end) = (cs.contract.start(), cs.contract.end());
        let overlap_start = start.max(first);
        let overlap_end = end.min(last);
        let open = cs.periods.remove(label).unwrap_or_else(|| UsagePeriod::new(&cid, label));
        let records: Vec<UsageRecord> = open.records().to_vec();
        if overlap_start <= overlap_end {
            let month_days = (last - first).num_days() + 1;
            let overlap_days = (overlap_end - overlap_start).num_days() + 1;
            self.bill_usage(cs, label, &records, None, last, event_date, Some((overlap_days, month_days)));
        }
        // 3. Prepaid credits that expire by month end become breakage.
        for p in cs.pools.iter_mut().filter(|p| !p.expired && p.expires <= last) {
            let at = p.expires.max(first);
            let src = format!("{}-{}", cid, p.line);
            let amt = p.expire();
            if p.promo {
                // trial credits: no cash was received, so nothing to release (no breakage)
                let row = PromoRow { date: at, contract: cid.clone(), line: p.line.clone(), event: "expired", amount: amt, reference: "unused trial credits lapse; no breakage".into() };
                self.run.promo_ledger.push(row);
                continue;
            }
            self.post2(at, &format!("Breakage on expired credits {src}"), &src, Account::DeferredRevenue, Account::BreakageRevenue, amt);
            self.mv(at, Pool::Deferred, "credits expired (breakage)", -amt);
        }
    }

    /// Rate one segment of a month (or the month-end remainder) for every usage and commit line and invoice it.
    /// `commit_days` is (days covered, days in month) for the month-end segment; earlier segments carry no minimum.
    #[allow(clippy::too_many_arguments)]
    fn bill_usage(
        &mut self,
        cs: &mut CState,
        label: &str,
        records: &[UsageRecord],
        segment: Option<u32>,
        post_on: NaiveDate,
        issue_on: NaiveDate,
        commit_days: Option<(i64, i64)>,
    ) {
        let cid = cs.contract.id().to_string();
        let customer = cs.contract.customer().to_string();
        let lines: Vec<_> = cs.contract.lines().iter().filter(|l| matches!(l.kind, LineKind::Usage | LineKind::Commit)).cloned().collect();
        for l in &lines {
            let Some(metric) = l.metric.as_deref() else { continue };
            let Some(pricing) = cs.pricing.get(&l.id).cloned().or_else(|| l.pricing.clone()) else { continue };
            let Some(cap) = self.run.registry.live(metric).cloned() else {
                if l.kind == LineKind::Commit {
                    self.skip(issue_on, format!("{cid}-{} not billed for {label}: {metric} is not live yet", l.id));
                }
                continue;
            };
            // the invoice consumes a closed period: build and freeze one for this line
            let mut open = UsagePeriod::new(&cid, label);
            if let Some(n) = segment {
                open = open.into_segment(n);
            }
            for r in records {
                open.add(r.clone());
            }
            let cp = open.close();
            let own: Vec<UsageRecord> = cp.records().iter().filter(|r| r.metric == metric).cloned().collect();
            let rated = cap.rate(&cp, metric, &pricing);
            let qty = rated.quantity;
            let key = (l.id.clone(), label.to_string());
            if segment.is_none() {
                let month_qty = qty + cs.seg_qty.get(&key).copied().unwrap_or(0);
                let hist = cs.history.entry(metric.to_string()).or_default();
                // with pre-bill review on, the spike check holds the draft instead
                if hist.len() >= 2 && !self.sc.prebill_review {
                    let avg = hist.iter().sum::<u64>() as f64 / hist.len() as f64;
                    if avg > 0.0 && month_qty as f64 > 3.0 * avg {
                        let msg = format!("{metric} usage {month_qty} is over 3x the trailing average {avg:.0}; review before invoicing");
                        self.except(issue_on, "FLAG", format!("{cid}-{}-{label}", l.id), msg);
                    }
                }
                hist.push(month_qty);
            } else {
                *cs.seg_qty.entry(key.clone()).or_default() += qty;
            }
            let commit_min = match (l.kind, commit_days) {
                (LineKind::Commit, Some((days, month))) => {
                    let full = cs.amounts.get(&l.id).copied().unwrap_or(l.amount);
                    let prorated = if days == month { full } else { full.times(Decimal::from(days) / Decimal::from(month)).round_cents() };
                    let before = cs.seg_gross.get(&key).copied().unwrap_or(Money::ZERO);
                    Some((prorated - before).max(Money::ZERO))
                }
                _ => None,
            };
            let credit_available: Money = cs.pools.iter().filter(|p| !p.expired).map(|p| p.balance).sum();
            let ctx = IssueContext {
                customer: &customer,
                terms: self.terms(&customer),
                date: issue_on,
                usage: Some(billing::UsageTerms { capability: &cap, line_id: &l.id, kind: l.kind, metric, pricing: &pricing, commit_minimum: commit_min, credit_available }),
            };
            let inv = Invoice::issue(BillingSource::Usage(cp), &ctx).expect("usage terms supplied");
            if segment.is_some() {
                *cs.seg_gross.entry(key).or_default() += inv.gross();
            }
            *cs.billed_gross.entry(label.to_string()).or_default() += inv.gross();
            self.run.metering.bill(own.iter().map(|r| r.event_id.clone()), inv.id());
            self.note_residual(issue_on, metric, &rated, &inv, label);
            self.run.usage_facts.push(UsageFact {
                invoice: inv.id().to_string(),
                metric: metric.to_string(),
                period: label.to_string(),
                quantity: qty,
                source_quantity: rated.source,
                peak_day: rated.peak_day,
                pricing: pricing.clone(),
                commit_minimum: commit_min,
                credit_applied: inv.credit_applied(),
                invoice_amount: inv.amount(),
                contract: cid.clone(),
                line: l.id.clone(),
                month_days: usage::month_days(label),
                segment_end: post_on,
            });
            // credits drawn down by usage: paid credits release deferred revenue, trial credits post nothing
            let paid_credits: Money = cs.pools.iter().filter(|p| !p.expired && !p.promo).map(|p| p.balance).sum();
            let takes = draw_credits(&mut cs.pools, inv.credit_applied());
            for &(i, take) in &takes {
                let p = &cs.pools[i];
                if p.promo {
                    let row = PromoRow { date: post_on, contract: cid.clone(), line: p.line.clone(), event: "drawn", amount: take, reference: inv.id().to_string() };
                    self.run.promo_ledger.push(row);
                } else {
                    self.post2(post_on, &format!("Prepaid credits drawn by {}", inv.id()), inv.id(), Account::DeferredRevenue, Account::UsageRevenue, take);
                    self.mv(post_on, Pool::Deferred, "prepaid credits drawn down", -take);
                }
            }
            if inv.amount() > Money::ZERO {
                self.post2(post_on, &format!("Accrue usage {}", inv.id()), inv.id(), Account::UnbilledReceivable, Account::UsageRevenue, inv.amount());
                self.mv(post_on, Pool::Unbilled, "usage accrued", inv.amount());
            }
            if self.sc.prebill_review {
                let basis = DraftBasis {
                    line: l.id.clone(),
                    kind: l.kind,
                    metric: metric.into(),
                    label: label.into(),
                    segment,
                    records: own,
                    commit_min,
                    post_on,
                    takes,
                    paid_credits,
                    all_credits: credit_available,
                };
                self.review(cs, inv, basis, issue_on, &pricing, qty, None);
            } else {
                self.issue(cs, ReviewedInvoice::outside_review(inv), metric, &takes);
            }
        }
    }

    /// Send a cleared usage invoice. One paid in full by credits has nothing to collect, so it posts
    /// no receivable, but it still counts as billed.
    fn issue(&mut self, cs: &CState, reviewed: ReviewedInvoice, metric: &str, takes: &Takes) {
        let inv = reviewed.invoice();
        let paid: Money = takes.iter().filter(|(i, _)| !cs.pools[*i].promo).map(|t| t.1).sum();
        if inv.amount() + paid > Money::ZERO
            && let Some(e) = self.run.registry.for_metric(metric)
        {
            let (name, on) = (e.profile().capability.clone(), inv.date());
            self.run.capability_billed.entry(name).and_modify(|x| *x = on.min(*x)).or_insert(on);
        }
        self.book_invoice(reviewed);
    }

    /// Record what conversion and rounding did to an invoice, and flag it past tolerance (C-47).
    fn note_residual(&mut self, d: NaiveDate, metric: &str, rated: &Rated, inv: &Invoice, label: &str) {
        self.run.residuals.retain(|r| r.invoice != inv.id());
        let Some(e) = self.run.registry.for_metric(metric) else { return };
        if rated.source == 0 || e.rating().is_none_or(|r| r.conversion.is_identity()) {
            return;
        }
        let capability = e.profile().capability.clone();
        let residual = Decimal::from(rated.quantity) - rated.exact;
        let value = if rated.quantity == 0 { Money::ZERO } else { rated.amount.times(residual / Decimal::from(rated.quantity)).round_cents() };
        let limit = self.run.prebill_policy.residual_tolerance_units;
        let within_tolerance = residual.abs() <= limit;
        if !within_tolerance {
            self.except(d, "C-47", inv.id(), format!("rounding moved {capability} by {} units (worth {value}); the limit is {limit}", residual.round_dp(4).normalize()));
        }
        self.run.residuals.push(ResidualRow {
            capability,
            contract: inv.contract().into(),
            period: label.into(),
            invoice: inv.id().into(),
            exact: rated.exact,
            billed: rated.quantity,
            residual,
            value,
            within_tolerance,
        });
    }

    // ---- launch kit (section 16) ----

    fn on_register_capability(&mut self, d: NaiveDate, p: Profile, daily: bool) {
        let used = self.catalog.contains_key(&p.meter)
            || self.catalog.values().any(|m| m.0 == p.metric)
            || self.run.metering.readings.iter().any(|r| r.state == ReadState::Booked && r.metric.as_deref() == Some(&p.metric));
        let why = if self.run.registry.position(&p.capability).is_some() {
            "already registered"
        } else if used {
            "its meter or metric is already billing"
        } else {
            self.catalog.insert(p.meter.clone(), (p.metric.clone(), daily));
            self.run.registry.entries.push(Entry::Requested(Capability::register(p)));
            // readings that came in before anyone registered the meter now have a better reason to wait
            self.release_held(d);
            return;
        };
        self.skip(d, format!("register_capability {} ignored: {why}", p.capability));
    }

    fn on_capability_rating(&mut self, d: NaiveDate, capability: &str, rating: Result<Rating, String>) {
        let Some(i) = self.run.registry.position(capability) else {
            self.skip(d, format!("set_capability_rating ignored: {capability} is not registered"));
            return;
        };
        let rating = match rating {
            Ok(r) => r,
            Err(why) => {
                self.skip(d, format!("set_capability_rating {capability} ignored: {why}"));
                return;
            }
        };
        let next = match self.run.registry.entries[i].clone() {
            Entry::Requested(c) => Entry::Priced(c.price(rating)),
            Entry::Priced(c) => Entry::Priced(c.price(rating)),
            Entry::Live(_) => {
                self.except(d, "C-46", capability, "new rating refused: the capability is live, so a price change is a plan change on each contract");
                return;
            }
        };
        self.run.registry.entries[i] = next;
    }

    fn on_billing_test(&mut self, d: NaiveDate, capability: &str, t: BillingTest) {
        match self.run.registry.position(capability) {
            Some(i) => self.run.registry.entries[i].add_test(t),
            None => self.skip(d, format!("add_billing_test {} ignored: {capability} is not registered", t.id)),
        }
    }

    fn on_revenue_signoff(&mut self, d: NaiveDate, capability: &str, by: &str, note: &str) {
        let why = match self.run.registry.position(capability).map(|i| &mut self.run.registry.entries[i]) {
            None => "not registered",
            Some(Entry::Requested(_)) => "there is no rating to review yet",
            Some(Entry::Live(_)) => "already live",
            Some(Entry::Priced(_)) if by.trim().is_empty() => "a sign-off needs a name",
            Some(Entry::Priced(c)) => {
                c.sign_off(by, note, d);
                return;
            }
        };
        self.skip(d, format!("revenue_signoff {capability} ignored: {why}"));
    }

    fn on_go_live(&mut self, d: NaiveDate, capability: &str) {
        let Some(i) = self.run.registry.position(capability) else {
            self.skip(d, format!("go_live ignored: {capability} is not registered"));
            return;
        };
        let blocked = match self.run.registry.entries[i].clone() {
            Entry::Live(_) => {
                self.skip(d, format!("go_live {capability} ignored: already live"));
                return;
            }
            Entry::Requested(_) => vec!["no rating".to_string()],
            Entry::Priced(c) => match c.go_live(d) {
                Ok(live) => {
                    self.run.registry.entries[i] = Entry::Live(live);
                    self.release_held(d);
                    return;
                }
                Err((_, why)) => why,
            },
        };
        self.except(d, "C-46", capability, format!("go-live refused: {}", blocked.join("; ")));
    }

    // ---- pre-bill review (section 17) ----

    /// What is known to be missing from a contract's usage for a month.
    fn incomplete(&self, contract: &str, metric: &str, label: &str) -> Vec<String> {
        let m = &self.run.metering;
        let mut out = vec![];
        for t in m.totals.iter().filter(|t| t.flagged.is_some() && t.cleared.is_none() && usage::period_of(t.used_on) == label) {
            let raw = self.registry.get(&t.service).is_some_and(|k| k == contract) && self.catalog.get(&t.meter).is_some_and(|x| x.0 == metric);
            if raw || (t.service == contract && t.meter == metric) {
                out.push(format!("{} on {}: product metered {}, billing has {}", t.service, t.used_on, t.reported, t.received));
            }
        }
        // the launch kit holds usage on purpose, so it is not missing
        let held = m.readings.iter().filter(|r| matches!(r.state, ReadState::Held(why) if why != HoldReason::CapabilityNotLive));
        let (n, q) = held
            .filter(|r| r.contract.as_deref() == Some(contract) && r.metric.as_deref().is_none_or(|x| x == metric) && usage::period_of(r.used_on) == label)
            .fold((0, 0), |a, r| (a.0 + 1, a.1 + r.quantity));
        if n > 0 {
            out.push(format!("{n} reading(s) held, {q} units"));
        }
        out
    }

    /// Check a draft, then issue it if it is clean or queue it if it is not. `rebuilt` carries the
    /// row, name, reason and cause when a correction sends it back through.
    #[allow(clippy::too_many_arguments)]
    fn review(&mut self, cs: &mut CState, inv: Invoice, basis: DraftBasis, on: NaiveDate, pricing: &Pricing, quantity: u64, rebuilt: Option<(usize, [&str; 3])>) {
        let (cid, id) = (cs.contract.id().to_string(), inv.id().to_string());
        let key = (basis.line.clone(), basis.label.clone());
        let month_end = basis.segment.is_none();
        let month_qty = quantity + if month_end { cs.seg_qty.get(&key).copied().unwrap_or(0) } else { 0 };
        let charges = inv.gross() + if month_end { cs.seg_gross.get(&key).copied().unwrap_or(Money::ZERO) } else { Money::ZERO };
        let months = cs.line_months.entry(basis.line.clone()).or_default();
        // months before the line was first used are not history: a new launch is not a spike
        let earlier = months.range(..basis.label.clone()).map(|(_, v)| *v);
        let prior: Vec<(u64, Money)> = earlier.skip_while(|(q, m)| *q == 0 && m.is_zero()).collect();
        if month_end {
            months.insert(basis.label.clone(), (month_qty, charges));
        }
        let seen = |r: &ReviewRow| r.id == id && r.status != "voided";
        let duplicate = self.run.ar.get(&id).is_some() || self.run.reviews.iter().enumerate().any(|(i, r)| seen(r) && rebuilt.is_none_or(|(own, _)| own != i));
        let last = prior.last().map(|p| p.1);
        let hits = prebill::run_checks(
            &self.run.prebill_policy,
            &prebill::Facts {
                billed_at: pricing,
                in_force: self.run.price_in_force(&cid, &basis.line, basis.post_on),
                duplicate,
                month_end,
                quantity: month_qty,
                charges,
                prior,
                incomplete: self.incomplete(&cid, &basis.metric, &basis.label),
                paid_credits: basis.paid_credits,
                all_credits: basis.all_credits,
                draft_charges: if basis.kind == LineKind::Usage { inv.gross() } else { Money::ZERO },
            },
        );
        if inv.gross().is_zero() && hits.is_empty() && rebuilt.is_none() {
            return;
        }
        let at = match rebuilt {
            Some((i, _)) => i,
            None => {
                self.run.reviews.push(ReviewRow {
                    id: id.clone(),
                    contract: cid,
                    line: basis.line.clone(),
                    customer: inv.customer().into(),
                    period: basis.label.clone(),
                    drafted_on: on,
                    first_amount: inv.amount(),
                    amount: inv.amount(),
                    charges,
                    prior: last,
                    first_hits: hits.clone(),
                    hits: vec![],
                    status: "in review",
                    by: String::new(),
                    reason: String::new(),
                    root_cause: String::new(),
                    resolved_on: None,
                });
                self.run.reviews.len() - 1
            }
        };
        let row = &mut self.run.reviews[at];
        (row.amount, row.charges, row.hits) = (inv.amount(), charges, hits.clone());
        match DraftInvoice::new(inv, hits).pass() {
            Ok(reviewed) => {
                self.run.metering.drafts.remove(&id);
                let (status, [by, reason, cause]) = rebuilt.map_or(("issued clean", ["", "", ""]), |(_, who)| ("corrected", who));
                self.resolve_row(&id, status, by, reason, cause, on);
                self.issue(cs, reviewed, &basis.metric, &basis.takes);
            }
            Err(draft) => {
                let what: Vec<String> = draft.hits().iter().map(|h| format!("{}: {}", h.check.name(), h.detail)).collect();
                if rebuilt.is_some() {
                    self.skip(on, format!("{id} was rebuilt and is still flagged: {}", what.join("; ")));
                } else {
                    self.except(on, "C-48", &id, format!("draft held for review; {}", what.join("; ")));
                }
                self.run.metering.drafts.insert(id.clone());
                self.drafts.insert(id, (*draft, basis));
            }
        }
    }

    fn resolve_row(&mut self, id: &str, status: &'static str, by: &str, reason: &str, cause: &str, on: NaiveDate) {
        if let Some(r) = self.run.reviews.iter_mut().rev().find(|r| r.id == id) {
            (r.status, r.by, r.reason, r.root_cause, r.resolved_on) = (status, by.into(), reason.into(), cause.into(), Some(on));
        }
    }

    fn on_release_draft(&mut self, d: NaiveDate, invoice: &str, by: &str, reason: &str) {
        let Some((draft, basis)) = self.drafts.remove(invoice) else {
            self.skip(d, format!("release_draft {invoice} ignored: no draft with that number is in review"));
            return;
        };
        let terms = self.terms(draft.invoice().customer());
        let contract = draft.invoice().contract().to_string();
        match draft.release(by, reason, d, terms) {
            Err((draft, why)) => {
                self.except(d, "C-48", invoice, format!("release refused: {why}"));
                self.drafts.insert(invoice.into(), (*draft, basis));
            }
            Ok(reviewed) => {
                self.run.metering.drafts.remove(invoice);
                self.resolve_row(invoice, "released", by, reason, "", d);
                let Some(cs) = self.cstates.remove(&contract) else { return };
                self.issue(&cs, reviewed, &basis.metric, &basis.takes);
                self.cstates.insert(contract, cs);
            }
        }
    }

    /// Put a draft's credits back in their pools. Returns the pools that had already expired: the
    /// usage came before the expiry, so its credits are usable for the rebuild.
    fn restore_credits(cs: &mut CState, takes: &Takes) -> Vec<usize> {
        let mut reopened = vec![];
        for &(i, amt) in takes {
            let p = &mut cs.pools[i];
            p.balance += amt;
            if p.expired {
                p.expired = false;
                reopened.push(i);
            }
        }
        reopened
    }

    /// Post the difference between a draft and its replacement on the correction date. The closed
    /// month is not reopened: this is a change in estimate (section 17.2).
    fn post_correction(&mut self, cs: &mut CState, d: NaiveDate, id: &str, billed: Money, [old, new]: [&Takes; 2], reopened: &[usize]) {
        let contract = cs.contract.id().to_string();
        let mut drawn = Money::ZERO;
        for (i, p) in cs.pools.iter().enumerate() {
            let of = |t: &Takes| -> Money { t.iter().filter(|x| x.0 == i).map(|x| x.1).sum() };
            let change = of(new) - of(old);
            if change.is_zero() {
                continue;
            }
            if p.promo {
                self.run.promo_ledger.push(PromoRow { date: d, contract: contract.clone(), line: p.line.clone(), event: "drawn", amount: change, reference: id.into() });
            } else {
                drawn += change;
            }
        }
        let side = |a: Account, x: Money| if x.is_negative() { Line::credit(a, -x) } else { Line::debit(a, x) };
        if !(billed.is_zero() && drawn.is_zero()) {
            let lines = vec![side(Account::UnbilledReceivable, billed), side(Account::DeferredRevenue, drawn), side(Account::UsageRevenue, -(billed + drawn))];
            self.post(d, &format!("Correct usage accrual {id}"), id, lines);
            self.mv(d, Pool::Unbilled, "draft corrected", billed);
            self.mv(d, Pool::Deferred, "prepaid credits drawn down", -drawn);
        }
        for &i in reopened {
            let p = &mut cs.pools[i];
            let left = p.expire();
            let (promo, src) = (p.promo, format!("{contract}-{}", p.line));
            if promo {
                let row = PromoRow { date: d, contract: contract.clone(), line: p.line.clone(), event: "expired", amount: left, reference: "unused trial credits lapse; no breakage".into() };
                self.run.promo_ledger.push(row);
            } else {
                self.post2(d, &format!("Breakage on expired credits {src}"), &src, Account::DeferredRevenue, Account::BreakageRevenue, left);
                self.mv(d, Pool::Deferred, "credits expired (breakage)", -left);
            }
        }
    }

    fn on_correct_draft(&mut self, d: NaiveDate, invoice: &str, by: &str, cause: &str, reason: &str) {
        if [by, cause, reason].iter().any(|x| x.trim().is_empty()) {
            self.except(d, "C-48", invoice, "correction refused: it needs a name, a root cause and a reason");
            return;
        }
        let Some((draft, mut basis)) = self.drafts.remove(invoice) else {
            self.skip(d, format!("correct_draft {invoice} ignored: no draft with that number is in review"));
            return;
        };
        let old = draft.invoice().clone();
        let cid = old.contract().to_string();
        let (Some(mut cs), Some(cap)) = (self.cstates.remove(&cid), self.run.registry.live(&basis.metric).cloned()) else {
            unreachable!("a draft belongs to an active contract and a live capability");
        };
        self.pull_late_usage(&mut cs, d, invoice, &mut basis);
        let signed = cs.contract.line(&basis.line).and_then(|l| l.pricing.clone());
        let loaded = cs.price_log.iter().rev().find(|(l, from, _)| *l == basis.line && *from <= basis.post_on).map(|x| x.2.clone());
        let pricing = loaded.or(signed).expect("usage lines have pricing");
        // put the credits back, rate again, and draw again
        let old_takes = std::mem::take(&mut basis.takes);
        let reopened = Self::restore_credits(&mut cs, &old_takes);
        basis.all_credits = cs.pools.iter().filter(|p| !p.expired).map(|p| p.balance).sum();
        basis.paid_credits = cs.pools.iter().filter(|p| !p.expired && !p.promo).map(|p| p.balance).sum();
        let mut open = UsagePeriod::new(&cid, &basis.label);
        if let Some(n) = basis.segment {
            open = open.into_segment(n);
        }
        for r in &basis.records {
            open.add(r.clone());
        }
        let cp = open.close();
        let rated = cap.rate(&cp, &basis.metric, &pricing);
        let customer = cs.contract.customer().to_string();
        let ctx = IssueContext {
            customer: &customer,
            terms: self.terms(&customer),
            date: d,
            usage: Some(billing::UsageTerms {
                capability: &cap,
                line_id: &basis.line,
                kind: basis.kind,
                metric: &basis.metric,
                pricing: &pricing,
                commit_minimum: basis.commit_min,
                credit_available: basis.all_credits,
            }),
        };
        let inv = Invoice::issue(BillingSource::Usage(cp), &ctx).expect("usage terms supplied");
        basis.takes = draw_credits(&mut cs.pools, inv.credit_applied());
        self.post_correction(&mut cs, d, invoice, inv.amount() - old.amount(), [&old_takes, &basis.takes], &reopened);
        *cs.billed_gross.entry(basis.label.clone()).or_default() += inv.gross() - old.gross();
        if basis.segment.is_some() {
            let key = (basis.line.clone(), basis.label.clone());
            *cs.seg_gross.entry(key).or_default() += inv.gross() - old.gross();
        }
        self.run.metering.bill(basis.records.iter().map(|r| r.event_id.clone()), invoice);
        self.note_residual(d, &basis.metric, &rated, &inv, &basis.label);
        if let Some(f) = self.run.usage_facts.iter_mut().find(|f| f.invoice == invoice) {
            (f.quantity, f.source_quantity, f.peak_day) = (rated.quantity, rated.source, rated.peak_day);
            (f.pricing, f.credit_applied, f.invoice_amount) = (pricing.clone(), inv.credit_applied(), inv.amount());
        }
        self.blog(d, &customer, "draft corrected", invoice, inv.amount(), format!("was {}; {cause}: {reason}; by {by}", old.amount()));
        let row = self.run.reviews.iter().rposition(|r| r.id == invoice).expect("every draft has a review row");
        self.review(&mut cs, inv, basis, d, &pricing, rated.quantity, Some((row, [by, reason, cause])));
        self.cstates.insert(cid, cs);
    }

    /// Usage for the draft's month that arrived after the close sits in a later open month (C-07).
    /// While the draft is still in review it can go on the invoice it belongs to.
    fn pull_late_usage(&mut self, cs: &mut CState, d: NaiveDate, invoice: &str, basis: &mut DraftBasis) {
        let sharing = cs.contract.lines().iter().filter(|l| matches!(l.kind, LineKind::Usage | LineKind::Commit) && l.metric.as_deref() == Some(&basis.metric)).count();
        if basis.segment.is_some() || sharing != 1 {
            return;
        }
        let mut late = vec![];
        for open in cs.periods.values_mut().filter(|p| p.period() != basis.label) {
            late.extend(open.take(|r| r.metric == basis.metric && usage::period_of(r.date) == basis.label));
        }
        if !late.is_empty() {
            let q: u64 = late.iter().map(|r| r.quantity).sum();
            self.skip(d, format!("{} late reading(s) for {} ({q} units) join the corrected {invoice}", late.len(), basis.label));
        }
        basis.records.extend(late);
    }

    fn on_void_draft(&mut self, d: NaiveDate, invoice: &str, by: &str, reason: &str) {
        if by.trim().is_empty() || reason.trim().is_empty() {
            self.except(d, "C-48", invoice, "void refused: it needs a name and a reason");
            return;
        }
        let Some((draft, basis)) = self.drafts.remove(invoice) else {
            self.skip(d, format!("void_draft {invoice} ignored: no draft with that number is in review"));
            return;
        };
        let inv = draft.invoice();
        let Some(mut cs) = self.cstates.remove(inv.contract()) else { return };
        let reopened = Self::restore_credits(&mut cs, &basis.takes);
        self.post_correction(&mut cs, d, invoice, -inv.amount(), [&basis.takes, &vec![]], &reopened);
        *cs.billed_gross.entry(basis.label.clone()).or_default() -= inv.gross();
        if basis.segment.is_none() {
            cs.line_months.entry(basis.line.clone()).or_default().remove(&basis.label);
        } else {
            let key = (basis.line.clone(), basis.label.clone());
            *cs.seg_gross.entry(key.clone()).or_default() -= inv.gross();
            let voided = self.run.usage_facts.iter().find(|f| f.invoice == invoice).map_or(0, |f| f.quantity);
            let q = cs.seg_qty.entry(key).or_default();
            *q = q.saturating_sub(voided);
        }
        let m = &mut self.run.metering;
        m.drafts.remove(invoice);
        let gone: BTreeSet<String> = basis.records.iter().map(|r| r.event_id.clone()).collect();
        m.billed_on.retain(|id, _| !gone.contains(id));
        for r in m.readings.iter_mut().filter(|r| r.state == ReadState::Booked && gone.contains(&r.event_id)) {
            r.state = ReadState::Refused;
        }
        self.run.usage_facts.retain(|f| f.invoice != invoice);
        self.run.residuals.retain(|r| r.invoice != invoice);
        if !gone.is_empty() {
            self.skip(d, format!("{} reading(s) on voided {invoice} will not be billed", gone.len()));
        }
        self.blog(d, inv.customer(), "draft voided", invoice, inv.amount(), format!("{reason}; by {by}"));
        self.resolve_row(invoice, "voided", by, reason, "", d);
        self.cstates.insert(inv.contract().to_string(), cs);
    }

    fn on_load_price(&mut self, d: NaiveDate, contract: &str, line: &str, effective: NaiveDate, pricing: &Pricing, by: &str) {
        if !self.require_active(d, contract, "load_price") {
            return;
        }
        let Some(cs) = self.cstates.get_mut(contract) else { return };
        let is_usage = cs.contract.line(line).is_some_and(|l| matches!(l.kind, LineKind::Usage | LineKind::Commit));
        if !is_usage || effective > d {
            let why = if is_usage { "a future price is a plan change" } else { "only usage and commit lines have a unit price" };
            self.skip(d, format!("load_price {contract}-{line} ignored: {why}"));
            return;
        }
        cs.pricing.insert(line.into(), pricing.clone());
        cs.price_log.push((line.into(), effective, pricing.clone()));
        let customer = cs.contract.customer().to_string();
        self.blog(d, &customer, "price loaded", format!("{contract}-{line}"), Money::ZERO, format!("{} from {effective}, typed in by {by}", prebill::price_text(pricing)));
    }

    fn on_top_up(&mut self, d: NaiveDate, contract: &str, line: &str, amount: Money, expires: NaiveDate) {
        if !self.require_active(d, contract, "top_up_credits") {
            return;
        }
        let Some(mut cs) = self.cstates.remove(contract) else { return };
        let sl = billing::top_up_invoice(&cs.contract, line, d, amount).filter(|s| amount > Money::ZERO && expires >= d && self.run.ar.get(s.id()).is_none());
        if let Some(sl) = sl {
            let customer = cs.contract.customer().to_string();
            let ctx = IssueContext { customer: &customer, terms: self.terms(&customer), date: d, usage: None };
            let inv = Invoice::issue(BillingSource::Scheduled(sl), &ctx).expect("scheduled invoices need no usage terms");
            cs.pools.push(CreditPool { line: format!("{line}-TOPUP-{d}"), funded: amount, balance: amount, expires, expired: false, promo: false });
            self.book_invoice(ReviewedInvoice::outside_review(inv));
        } else {
            self.skip(d, format!("top_up_credits {contract}-{line} ignored: it needs a prepaid credit line, an amount, a later expiry, and one top-up a day"));
        }
        self.cstates.insert(contract.into(), cs);
    }

    /// Cut every open month of a contract at `before`: usage dated earlier becomes a closed segment and is
    /// invoiced on `issue_on`; later usage stays open. Returns the invoice ids issued.
    fn cut(&mut self, cs: &mut CState, before: NaiveDate, issue_on: NaiveDate) -> Vec<String> {
        let mut issued = vec![];
        let labels: Vec<String> = cs.periods.keys().cloned().collect();
        for label in labels {
            let Some(open) = cs.periods.remove(&label) else { continue };
            let (seg, rest): (Vec<UsageRecord>, Vec<UsageRecord>) = open.records().iter().cloned().partition(|r| r.date < before);
            let mut keep = UsagePeriod::new(cs.contract.id(), &label);
            for r in rest {
                keep.add(r);
            }
            cs.periods.insert(label.clone(), keep);
            if seg.is_empty() {
                continue;
            }
            let n = {
                let c = cs.segs.entry(label.clone()).or_default();
                *c += 1;
                *c
            };
            let month_last = usage::period_bounds(&label).map(|b| b.1).unwrap_or(issue_on);
            let post_on = before.pred_opt().unwrap_or(before).min(month_last);
            let from = self.run.ar.items().len();
            self.bill_usage(cs, &label, &seg, Some(n), post_on, issue_on, None);
            issued.extend(self.run.ar.items()[from..].iter().map(|i| i.invoice.id().to_string()));
            // a segment stopped in pre-bill review was still raised
            let tail = format!("-{label}-S{n}");
            issued.extend(self.drafts.keys().filter(|id| id.ends_with(&tail) && id.starts_with(&format!("{}-", cs.contract.id()))).cloned());
        }
        issued
    }

    /// Usage rated but not invoiced yet, at current pricing. `only` limits it to one month.
    fn provisional(registry: &Registry, cs: &CState, only: Option<&str>) -> Provisional {
        let (mut gross, mut usage_gross) = (Money::ZERO, Money::ZERO);
        for (label, open) in &cs.periods {
            if only.is_some_and(|o| o != label) {
                continue;
            }
            for l in cs.contract.lines().iter().filter(|l| matches!(l.kind, LineKind::Usage | LineKind::Commit)) {
                let Some(metric) = l.metric.as_deref() else { continue };
                let Some(pricing) = cs.pricing.get(&l.id).or(l.pricing.as_ref()) else { continue };
                let Some(cap) = registry.live(metric) else { continue };
                let amt = cap.rate_open(open.records(), metric, pricing, usage::month_days(label)).amount;
                gross += amt;
                if l.kind == LineKind::Usage {
                    usage_gross += amt;
                }
            }
        }
        let credits: Money = cs.pools.iter().filter(|p| !p.expired).map(|p| p.balance).sum();
        Provisional { gross, usage_gross, net: gross - usage_gross.min(credits) }
    }

    fn contracts_of(&self, customer: &str) -> Vec<String> {
        self.cstates.iter().filter(|(_, cs)| cs.contract.customer() == customer).map(|(id, _)| id.clone()).collect()
    }

    fn cut_contract(&mut self, id: &str, before: NaiveDate, issue_on: NaiveDate) -> Vec<String> {
        let Some(mut cs) = self.cstates.remove(id) else { return vec![] };
        let issued = self.cut(&mut cs, before, issue_on);
        self.cstates.insert(id.to_string(), cs);
        issued
    }

    // ---- consumption billing: daily steps (section 14) ----

    fn start_of_day(&mut self, day: NaiveDate) {
        // card dunning: suspend after the grace period
        for i in 0..self.run.failed_charges.len() {
            let fc = &self.run.failed_charges[i];
            if fc.collected.is_none() && fc.suspended.is_none() && (day - fc.failed).num_days() > CARD_GRACE_DAYS {
                let (inv, customer, failed) = (fc.invoice.clone(), fc.customer.clone(), fc.failed);
                self.run.failed_charges[i].suspended = Some(day);
                self.run.suspended.entry(customer.clone()).or_insert(day);
                let open = self.run.ar.get(&inv).map_or(Money::ZERO, |a| a.open);
                self.except(day, "C-40", &inv, format!("charge failed {failed}, not collected within {CARD_GRACE_DAYS} days; {customer} suspended"));
                self.blog(day, &customer, "suspended", &inv, open, format!("grace period ended; charge failed {failed}"));
            }
        }
        // trial credits that expire mid-month: cut so only usage up to the expiry date can draw them
        let ids: Vec<String> = self.cstates.keys().cloned().collect();
        for id in ids {
            let due: Vec<NaiveDate> = self.cstates[&id]
                .pools
                .iter()
                .filter(|p| p.promo && !p.expired && p.expires < day)
                .filter(|p| usage::period_bounds(&usage::period_of(p.expires)).is_some_and(|b| p.expires < b.1))
                .map(|p| p.expires)
                .collect();
            let Some(&exp) = due.iter().min() else { continue };
            let Some(mut cs) = self.cstates.remove(&id) else { continue };
            let next = exp.succ_opt().unwrap_or(day);
            self.cut(&mut cs, next, day);
            for p in cs.pools.iter_mut().filter(|p| p.promo && !p.expired && p.expires < day) {
                let amt = p.expire();
                let row = PromoRow { date: p.expires, contract: id.clone(), line: p.line.clone(), event: "expired", amount: amt, reference: "unused trial credits lapse; no breakage".into() };
                self.run.promo_ledger.push(row);
            }
            self.cstates.insert(id, cs);
        }
        // plan and payer changes that take effect today
        let (now, later): (Vec<_>, Vec<_>) = std::mem::take(&mut self.actions).into_iter().partition(|(d, _)| *d <= day);
        self.actions = later;
        for (_, a) in now {
            self.apply_action(day, a);
        }
    }

    fn end_of_day(&mut self, day: NaiveDate) {
        self.check_silence(day);
        // payment thresholds for self-serve card customers
        let card: Vec<String> = self.cust.iter().filter(|(_, c)| c.method == PaymentMethod::Card).map(|(id, _)| id.clone()).collect();
        for customer in card {
            if self.run.suspended.contains_key(&customer) {
                continue;
            }
            let ids = self.contracts_of(&customer);
            let uninvoiced: Money = ids.iter().map(|id| Self::provisional(&self.run.registry, &self.cstates[id], None).net).sum();
            let threshold = card_threshold(self.cust[&customer].threshold_paid);
            if uninvoiced < threshold {
                continue;
            }
            let next = day.succ_opt().unwrap_or(day);
            let mut invoices = vec![];
            for id in &ids {
                invoices.extend(self.cut_contract(id, next, day));
            }
            let left_after: Money = ids.iter().map(|id| Self::provisional(&self.run.registry, &self.cstates[id], None).net).sum();
            self.threshold_invoices.extend(invoices.iter().cloned());
            self.blog(day, &customer, "threshold invoice", invoices.join(" "), uninvoiced, format!("uninvoiced usage reached the {threshold} threshold"));
            self.run.thresholds.push(ThresholdRow { date: day, customer, threshold, uninvoiced, invoices, left_after });
        }
        // auto-charge card invoices issued today
        for inv in std::mem::take(&mut self.card_queue) {
            if self.fail_flags.remove(&inv) {
                self.fail_charge(day, &inv);
            } else {
                self.charge_card(day, &inv, "card charged");
            }
        }
        for inv in std::mem::take(&mut self.fail_flags) {
            self.skip(day, format!("charge_failed for {inv} ignored: no card charge for it today"));
        }
        self.alerts(day);
    }

    fn alerts(&mut self, day: NaiveDate) {
        let label = usage::period_of(day);
        for c in &self.sc.customers {
            let Some(base) = self.cust.get(&c.id).and_then(|s| s.spend_alert).filter(|b| *b > Money::ZERO) else { continue };
            let spend: Money = self
                .contracts_of(&c.id)
                .iter()
                .map(|id| {
                    let cs = &self.cstates[id];
                    cs.billed_gross.get(&label).copied().unwrap_or(Money::ZERO) + Self::provisional(&self.run.registry, cs, Some(&label)).gross
                })
                .sum();
            for pct in [50u32, 75, 90, 100] {
                if spend >= base.times(Decimal::from(pct) / Decimal::from(100)) && self.alerts_fired.insert((c.id.clone(), label.clone(), pct)) {
                    let reference = format!("spend {label}");
                    self.run.alerts.push(AlertRow { date: day, customer: c.id.clone(), alert: "spend", reference, pct, base, amount: spend });
                }
            }
        }
        let mut rows = vec![];
        for (id, cs) in &self.cstates {
            if cs.pools.iter().all(|p| p.expired) {
                continue;
            }
            let mut pending = Self::provisional(&self.run.registry, cs, None).usage_gross;
            for i in draw_order(&cs.pools) {
                let p = &cs.pools[i];
                if p.funded.is_zero() {
                    continue;
                }
                let take = pending.min(p.balance);
                pending -= take;
                let consumed = p.funded - p.balance + take;
                for pct in [50u32, 75, 90] {
                    let key = (format!("{id}-{}", p.line), String::new(), pct);
                    if consumed >= p.funded.times(Decimal::from(pct) / Decimal::from(100)) && !self.alerts_fired.contains(&key) {
                        let what = if p.promo { "trial credits" } else { "committed credits" };
                        let row = AlertRow { date: day, customer: cs.contract.customer().into(), alert: what, reference: format!("{id}-{}", p.line), pct, base: p.funded, amount: consumed };
                        rows.push((key, row));
                    }
                }
            }
        }
        for (key, row) in rows {
            self.alerts_fired.insert(key);
            self.run.alerts.push(row);
        }
    }

    fn on_change_plan(&mut self, d: NaiveDate, contract: &str, line: &str, effective: NaiveDate, plan: &str, pricing: &Pricing) {
        if !self.require_active(d, contract, "change_plan") {
            return;
        }
        let ok = self.cstates[contract].contract.line(line).is_some_and(|l| matches!(l.kind, LineKind::Usage | LineKind::Commit));
        if !ok {
            self.skip(d, format!("change_plan {contract}-{line}: only usage and commit lines have plans"));
            return;
        }
        let mut eff = effective;
        if effective < d {
            self.except(d, "C-41", format!("{contract}-{line}"), format!("plan change to {plan} requested back-dated to {effective}; applied prospectively from {d}"));
            eff = d;
        }
        let a = Action::Plan { contract: contract.into(), line: line.into(), plan: plan.into(), pricing: pricing.clone(), requested: d };
        if eff <= d {
            self.apply_action(d, a);
        } else {
            self.actions.push((eff, a));
        }
    }

    fn on_set_spend_alert(&mut self, d: NaiveDate, customer: &str, amount: Money) {
        let Some(c) = self.cust.get_mut(customer) else {
            self.skip(d, format!("set_spend_alert: unknown customer {customer}"));
            return;
        };
        let was = c.spend_alert.unwrap_or(Money::ZERO);
        c.spend_alert = if amount > Money::ZERO { Some(amount) } else { None };
        // a new alert line starts its levels fresh for the current month
        let label = usage::period_of(d);
        self.alerts_fired.retain(|(id, period, _)| !(id == customer && *period == label));
        let detail = if amount > Money::ZERO { format!("was {was}; alerts at 50/75/90/100% of {amount}; usage is never capped") } else { format!("was {was}; spend alerts turned off") };
        self.blog(d, customer, "spend alert set", "customer setting".to_string(), amount, detail);
    }

    fn on_change_method(&mut self, d: NaiveDate, customer: &str, to: PaymentMethod, effective: NaiveDate) {
        if !self.cust.contains_key(customer) {
            self.skip(d, format!("change_payment_method: unknown customer {customer}"));
            return;
        }
        if to == PaymentMethod::Marketplace && self.marketplace(customer).is_none() {
            self.skip(d, format!("change_payment_method {customer}: no marketplace block on the customer"));
            return;
        }
        let a = Action::Method { customer: customer.into(), to };
        if effective <= d {
            self.apply_action(d, a);
        } else {
            self.actions.push((effective, a));
        }
    }

    fn apply_action(&mut self, day: NaiveDate, a: Action) {
        match a {
            Action::Plan { contract, line, plan, pricing, requested } => {
                let Some(mut cs) = self.cstates.remove(&contract) else { return };
                let issued = self.cut(&mut cs, day, day);
                cs.pricing.insert(line.clone(), pricing.clone());
                cs.price_log.push((line.clone(), day, pricing.clone()));
                let customer = cs.contract.customer().to_string();
                self.cstates.insert(contract.clone(), cs);
                let detail = if issued.is_empty() { "no usage before the change".to_string() } else { format!("usage before {day} invoiced at the old plan: {}", issued.join(" ")) };
                self.blog(day, &customer, "plan change", format!("{contract}-{line} -> {plan}"), Money::ZERO, detail);
                self.run.plan_changes.push(PlanChange { contract, line, requested, effective: day, plan, pricing });
            }
            Action::Method { customer, to } => {
                let from = self.method(&customer);
                if from == to {
                    return;
                }
                let mut issued = vec![];
                if from == PaymentMethod::Marketplace {
                    // usage up to the switch stays with the marketplace
                    for id in self.contracts_of(&customer) {
                        issued.extend(self.cut_contract(&id, day, day));
                    }
                }
                if let Some(c) = self.cust.get_mut(&customer) {
                    c.method = to;
                }
                if to == PaymentMethod::Marketplace {
                    self.submit_open(&customer);
                }
                let detail = if issued.is_empty() { "uninvoiced usage moves to the new payer".to_string() } else { format!("usage before {day} billed to {}: {}", from.name(), issued.join(" ")) };
                self.blog(day, &customer, "payment method change", format!("{} -> {}", from.name(), to.name()), Money::ZERO, detail);
            }
        }
    }

    /// Charge the open balance of an invoice to the customer's card. Returns true if cash was collected.
    fn charge_card(&mut self, day: NaiveDate, inv: &str, what: &'static str) -> bool {
        let Some(item) = self.run.ar.get(inv) else { return false };
        let (open, customer) = (item.open, item.invoice.customer().to_string());
        if open.is_zero() {
            return false;
        }
        let mut pid = format!("CARD-{inv}");
        let mut k = 1;
        while self.run.bank_received.iter().any(|(p, _)| *p == pid) {
            k += 1;
            pid = format!("CARD-{inv}-{k}");
        }
        self.on_payment(day, &pid, &customer, open, &[inv.to_string()], None);
        self.blog(day, &customer, what, inv, open, pid);
        if self.threshold_invoices.contains(inv)
            && let Some(c) = self.cust.get_mut(&customer)
        {
            c.threshold_paid += 1;
        }
        true
    }

    fn fail_charge(&mut self, day: NaiveDate, inv: &str) {
        let Some(item) = self.run.ar.get(inv) else { return };
        let (open, customer) = (item.open, item.invoice.customer().to_string());
        self.run.failed_charges.push(FailedCharge { invoice: inv.into(), customer: customer.clone(), failed: day, collected: None, suspended: None });
        let until = day + chrono::Duration::days(CARD_GRACE_DAYS);
        self.blog(day, &customer, "charge failed", inv, open, format!("dunning opened; grace until {until}"));
    }

    fn on_charge_failed(&mut self, d: NaiveDate, inv: &str) {
        if let Some(pos) = self.card_queue.iter().position(|i| i == inv) {
            self.card_queue.remove(pos);
            self.fail_charge(d, inv);
            return;
        }
        let Some(item) = self.run.ar.get(inv) else {
            // the invoice may be issued later today (e.g. a threshold invoice)
            self.fail_flags.insert(inv.to_string());
            return;
        };
        let (open, customer) = (item.open, item.invoice.customer().to_string());
        if self.run.payer.get(inv) == Some(&"marketplace") && open > Money::ZERO {
            let backup = self.sc.customers.iter().any(|c| c.id == customer && c.backup_card);
            if backup {
                if let Some(f) = self.run.marketplace_fees.iter_mut().find(|f| f.invoice == inv && !f.settled && !f.reversed) {
                    f.reversed = true;
                    let fee = f.fee;
                    self.post2(d, &format!("Reverse marketplace fee {inv}"), inv, Account::AccruedMarketplaceFees, Account::MarketplaceFees, fee);
                }
                self.blog(d, &customer, "marketplace billing failed", inv, open, "backup card charged instead");
                self.charge_card(d, inv, "backup card charged");
            } else {
                self.blog(d, &customer, "marketplace billing failed", inv, open, "no backup card");
                self.fail_charge(d, inv);
            }
            return;
        }
        self.skip(d, format!("charge_failed for {inv} ignored: no card charge pending (open {open})"));
    }

    fn on_charge_retry(&mut self, d: NaiveDate, inv: &str) {
        let Some(i) = self.run.failed_charges.iter().position(|f| f.invoice == inv && f.collected.is_none()) else {
            self.skip(d, format!("charge_retry for {inv} ignored: no failed charge open"));
            return;
        };
        if self.charge_card(d, inv, "card charged on retry") {
            self.run.failed_charges[i].collected = Some(d);
            let customer = self.run.failed_charges[i].customer.clone();
            let still_failed = self.run.failed_charges.iter().any(|f| f.customer == customer && f.collected.is_none() && f.suspended.is_some());
            if !still_failed && self.run.suspended.remove(&customer).is_some() {
                self.blog(d, &customer, "reinstated", inv, Money::ZERO, "failed charge collected");
            }
        }
    }

    fn on_disbursement(&mut self, d: NaiveDate, payment_id: &str, marketplace: &str, amount: Money, invoices: &[String]) {
        let payer = format!("marketplace:{marketplace}");
        let line = BankLine { payment_id: payment_id.into(), customer: payer.clone(), date: d, amount, remittance: vec![], reason: None };
        if let Err(e) = self.feed.receive(line) {
            self.run.bank_duplicates.push(payment_id.to_string());
            self.except(d, "C-05", payment_id, e.to_string());
            return;
        }
        self.run.bank_received.push((payment_id.to_string(), amount));
        let (mut remaining, mut expected_net, mut ar_relieved, mut fees_relieved) = (amount, Money::ZERO, Money::ZERO, Money::ZERO);
        let mut used = vec![];
        for inv in invoices {
            let open = match self.run.ar.get(inv) {
                Some(item) if self.run.payer.get(inv) == Some(&"marketplace") => item.open,
                _ => {
                    self.skip(d, format!("disbursement {payment_id}: {inv} is not an open marketplace invoice"));
                    continue;
                }
            };
            if open.is_zero() {
                continue;
            }
            let fi = self.run.marketplace_fees.iter().position(|f| f.invoice == *inv && !f.settled && !f.reversed);
            let fee = fi.map_or(Money::ZERO, |i| self.run.marketplace_fees[i].fee);
            let net_due = open - fee;
            expected_net += net_due;
            let (cash, fee_rel) = if remaining >= net_due { (net_due, fee) } else { (remaining, Money::ZERO) };
            remaining -= cash;
            if let Some(i) = fi.filter(|_| !fee_rel.is_zero()) {
                self.run.marketplace_fees[i].settled = true;
            }
            let relieved = cash + fee_rel;
            if relieved.is_zero() {
                continue;
            }
            if let Some(item) = self.run.ar.get_mut(inv) {
                item.open -= relieved;
                item.first_payment.get_or_insert(d);
            }
            self.run.clocks.close(Stage::DaysToPay, inv, d);
            ar_relieved += relieved;
            fees_relieved += fee_rel;
            used.push(inv.clone());
        }
        let mut lines = vec![Line::debit(Account::Cash, amount)];
        if !fees_relieved.is_zero() {
            lines.push(Line::debit(Account::AccruedMarketplaceFees, fees_relieved));
        }
        if !ar_relieved.is_zero() {
            lines.push(Line::credit(Account::AccountsReceivable, ar_relieved));
        }
        if !remaining.is_zero() {
            lines.push(Line::credit(Account::UnappliedCash, remaining));
        }
        if !amount.is_zero() {
            self.post(d, &format!("Marketplace disbursement {payment_id}"), payment_id, lines);
        }
        self.mv(d, Pool::Ar, "marketplace disbursement", -ar_relieved);
        let cash_applied = amount - remaining;
        *self.run.applied_by_payment.entry(payment_id.to_string()).or_default() += cash_applied;
        if remaining > Money::ZERO {
            self.run.clocks.open(Stage::DaysToApply, payment_id, d);
            self.run.unapplied.insert(payment_id.to_string(), Unapplied { payment_id: payment_id.into(), customer: payer.clone(), received: d, remaining });
        } else {
            self.run.clocks.complete(Stage::DaysToApply, payment_id, d, d);
        }
        if amount != expected_net {
            let diff = amount - expected_net;
            let (what, by) = if diff.is_negative() { ("short", -diff) } else { ("over", diff) };
            self.except(d, "C-38", payment_id, format!("{marketplace} paid {amount}; invoices less fees come to {expected_net} ({what} by {by}); difference left in AR or unapplied"));
        }
        self.blog(d, &payer, "marketplace disbursement", payment_id, amount, format!("net of fees; AR relieved {ar_relieved}, fees settled {fees_relieved}"));
        self.run.disbursements.push(Disbursement {
            date: d,
            payment_id: payment_id.into(),
            marketplace: marketplace.into(),
            net: amount,
            expected_net,
            cash_applied,
            ar_relieved,
            fees_relieved,
            invoices: used,
        });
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

    fn on_resolve(&mut self, d: NaiveDate, invoice: &str, outcome: Outcome, amount: Option<Money>, root_cause: RootCause, missed_check: Option<String>) {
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
                if root_cause == RootCause::BillingError {
                    let review = match self.run.reviews.iter().find(|r| r.id == invoice) {
                        Some(r) if r.flagged() => format!("the draft was flagged ({}) and {}", r.first_hits.iter().map(|h| h.check.name()).collect::<Vec<_>>().join(", "), r.status),
                        Some(_) => "the draft passed every check".to_string(),
                        None => "the invoice did not go through pre-bill review".to_string(),
                    };
                    let gap = missed_check.as_ref().map_or("no check named as the one that should have caught it".to_string(), |c| format!("should have been caught by: {c}"));
                    self.except(d, "C-49", &memo_id, format!("billing error of {amt} credited on {invoice}; {review}; {gap}"));
                }
                self.run.credit_memos.push(CreditMemo { id: memo_id, invoice: invoice.into(), date: d, amount: amt, root_cause, missed_check });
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
