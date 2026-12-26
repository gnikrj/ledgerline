//! Scenario files (scenarios/*.json): serde types and a loader. See DESIGN.md sections 3 and 8.2.
//!
//! Amounts are JSON strings ("120000.00"). The loader also tolerates plain JSON numbers.

use crate::money::Money;
use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde::de::Error as _;
use serde::{Deserialize, Deserializer};
use std::collections::BTreeSet;
use std::fmt;
use std::path::Path;
use std::str::FromStr;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ScenarioError {
    #[error("cannot read {path}: {message}")]
    Io { path: String, message: String },
    #[error("{path}: {message}")]
    Parse { path: String, message: String },
    #[error("scenario {id} is invalid: {}", .problems.join("; "))]
    Invalid { id: String, problems: Vec<String> },
}

fn lenient_decimal<'de, D: Deserializer<'de>>(d: D) -> Result<Decimal, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Num {
        S(String),
        F(f64),
        I(i64),
    }
    match Num::deserialize(d)? {
        Num::S(s) => Decimal::from_str(s.trim().replace([',', '$'], "").as_str()).map_err(D::Error::custom),
        Num::F(f) => Decimal::from_str(&f.to_string()).map_err(D::Error::custom),
        Num::I(i) => Ok(Decimal::from(i)),
    }
}

fn lenient_money<'de, D: Deserializer<'de>>(d: D) -> Result<Money, D::Error> {
    lenient_decimal(d).map(Money)
}

fn lenient_decimal_opt<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Decimal>, D::Error> {
    lenient_money_opt(d).map(|m| m.map(|m| m.0))
}

fn lenient_money_opt<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Money>, D::Error> {
    #[derive(Deserialize)]
    struct W(#[serde(deserialize_with = "lenient_money")] Money);
    Ok(Option::<W>::deserialize(d)?.map(|w| w.0))
}

#[derive(Debug, Clone, Deserialize)]
pub struct Scenario {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    pub as_of: NaiveDate,
    #[serde(default)]
    pub customers: Vec<CustomerDef>,
    #[serde(default)]
    pub contracts: Vec<ContractDef>,
    /// Meter catalog: what the product measures and which billing metric it feeds (section 15).
    #[serde(default)]
    pub meters: Vec<MeterDef>,
    /// List prices a new capability can be launched at (section 16).
    #[serde(default)]
    pub rate_card: Vec<RateCardLine>,
    /// Usage invoices start as drafts and are checked before they are issued (section 17).
    #[serde(default)]
    pub prebill_review: bool,
    /// Product services and the contract each one bills to.
    #[serde(default)]
    pub services: Vec<ServiceDef>,
    #[serde(default)]
    pub events: Vec<Event>,
    #[serde(default)]
    pub expected: Vec<Expected>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MeterDef {
    pub meter: String,
    pub metric: String,
    #[serde(default)]
    pub unit: String,
    /// A daily meter reports every day even when the service is idle (storage), so a missing day is
    /// a fault. Compute scales to zero, so silence on it means nothing.
    #[serde(default)]
    pub daily: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RateCardLine {
    pub price_ref: String,
    pub pricing: Pricing,
}

/// A conversion factor, kept as a fraction so "1/60" is exact.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Factor {
    num: Decimal,
    den: Decimal,
}

impl FromStr for Factor {
    type Err = String;
    fn from_str(s: &str) -> Result<Factor, String> {
        let one = |x: &str| {
            // the bounds keep any u64 reading times a factor well inside Decimal's range
            let ok = |d: &Decimal| *d >= Decimal::new(1, 9) && *d <= Decimal::from(1_000_000_000);
            Decimal::from_str(x.trim()).ok().filter(ok).ok_or_else(|| format!("{s:?} is not a conversion factor like \"1/60\" or \"0.001\""))
        };
        match s.split_once('/') {
            Some((a, b)) => Ok(Factor { num: one(a)?, den: one(b)? }),
            None => Ok(Factor { num: one(s)?, den: Decimal::ONE }),
        }
    }
}

impl<'de> Deserialize<'de> for Factor {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Factor, D::Error> {
        String::deserialize(d)?.parse().map_err(D::Error::custom)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rounding {
    Up,
    Nearest,
    Down,
}

/// What is totalled before rounding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Granularity {
    PerReading,
    PerDay,
    PerPeriod,
}

/// Metered units to billing units (section 16.3).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Conversion {
    pub factor: Factor,
    pub rounding: Rounding,
    pub granularity: Granularity,
}

impl Default for Conversion {
    fn default() -> Conversion {
        Conversion { factor: Factor { num: Decimal::ONE, den: Decimal::ONE }, rounding: Rounding::Nearest, granularity: Granularity::PerPeriod }
    }
}

impl Conversion {
    pub fn is_identity(&self) -> bool {
        self.factor.num == self.factor.den
    }

    /// Billing units before rounding.
    pub fn exact(&self, quantity: u64) -> Decimal {
        Decimal::from(quantity) * self.factor.num / self.factor.den
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct TestReading {
    pub quantity: u64,
    pub used_on: NaiveDate,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TestExpect {
    pub quantity_billed: u64,
    #[serde(deserialize_with = "lenient_money")]
    pub amount: Money,
}

/// Why a credit memo was given (section 17.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RootCause {
    BillingError,
    Goodwill,
    #[default]
    DisputeOther,
}

impl RootCause {
    pub fn name(self) -> &'static str {
        match self {
            RootCause::BillingError => "billing_error",
            RootCause::Goodwill => "goodwill",
            RootCause::DisputeOther => "dispute_other",
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct ServiceDef {
    pub service: String,
    pub contract: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CustomerDef {
    pub id: String,
    pub name: String,
    #[serde(deserialize_with = "lenient_money")]
    pub credit_limit: Money,
    pub terms: String,
    /// How the customer pays (section 14.4). Defaults to v1 behaviour: invoice on net terms.
    #[serde(default)]
    pub payment_method: PaymentMethod,
    #[serde(default)]
    pub marketplace: Option<MarketplaceDef>,
    /// A marketplace org may keep a card that is charged only if the marketplace cannot be billed.
    #[serde(default)]
    pub backup_card: bool,
    /// Spend alert amount per billing period (notifications only, section 14.6).
    #[serde(default, deserialize_with = "lenient_money_opt")]
    pub spend_alert: Option<Money>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaymentMethod {
    #[default]
    Invoice,
    Card,
    Marketplace,
}

impl PaymentMethod {
    pub fn name(self) -> &'static str {
        match self {
            PaymentMethod::Invoice => "invoice",
            PaymentMethod::Card => "card",
            PaymentMethod::Marketplace => "marketplace",
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct MarketplaceDef {
    /// "AWS", "GCP" or "Azure".
    pub name: String,
    /// The marketplace's fee as a percentage of each invoice, e.g. "3.0".
    #[serde(deserialize_with = "lenient_decimal")]
    pub fee_pct: Decimal,
    /// Day of the following month the marketplace pays the seller.
    #[serde(default = "default_disbursement_day")]
    pub disbursement_day: u32,
}

fn default_disbursement_day() -> u32 {
    5
}

#[derive(Debug, Clone, Deserialize)]
pub struct ContractDef {
    pub id: String,
    pub customer: String,
    pub signed: NaiveDate,
    pub start: NaiveDate,
    pub end: NaiveDate,
    pub lines: Vec<LineDef>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineKind {
    Subscription,
    Usage,
    Commit,
    PrepaidCredits,
    Services,
    DataLicense,
    DataAccess,
    /// Free trial credits: never invoiced, no revenue on covered usage, no breakage (section 14.3).
    PromoCredits,
}

impl LineKind {
    pub fn name(self) -> &'static str {
        match self {
            LineKind::Subscription => "subscription",
            LineKind::Usage => "usage",
            LineKind::Commit => "commit",
            LineKind::PrepaidCredits => "prepaid_credits",
            LineKind::Services => "services",
            LineKind::DataLicense => "data_license",
            LineKind::DataAccess => "data_access",
            LineKind::PromoCredits => "promo_credits",
        }
    }

    /// Fixed-fee lines carry a stated price for the whole term (or deliverable).
    pub fn is_fixed_fee(self) -> bool {
        !matches!(self, LineKind::Usage | LineKind::Commit | LineKind::PromoCredits)
    }

    /// Lines that take part in ASC 606 step 4 reallocation by standalone selling price.
    pub fn is_reallocable(self) -> bool {
        matches!(
            self,
            LineKind::Subscription | LineKind::Services | LineKind::DataLicense | LineKind::DataAccess
        )
    }
}

impl fmt::Display for LineKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Billing {
    AnnualInAdvance,
    MonthlyInAdvance,
    SemiannualInAdvance,
    QuarterlyInAdvance,
    MultiYearUpfront,
    MonthlyInArrears,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LineDef {
    pub id: String,
    pub kind: LineKind,
    #[serde(default, deserialize_with = "lenient_money_opt")]
    pub amount: Option<Money>,
    #[serde(default)]
    pub billing: Option<Billing>,
    #[serde(default)]
    pub metric: Option<String>,
    #[serde(default)]
    pub pricing: Option<Pricing>,
    #[serde(default)]
    pub expires: Option<NaiveDate>,
    #[serde(default, deserialize_with = "lenient_money_opt")]
    pub ssp: Option<Money>,
    /// Plan name for usage lines (Basic, Scale, Enterprise). Display only; pricing carries the rates.
    #[serde(default)]
    pub plan: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Tier {
    pub up_to: Option<u64>,
    #[serde(deserialize_with = "lenient_decimal")]
    pub unit_price: Decimal,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Pricing {
    Flat {
        #[serde(deserialize_with = "lenient_decimal")]
        unit_price: Decimal,
    },
    Tiered {
        tiers: Vec<Tier>,
    },
    PeakDay {
        #[serde(deserialize_with = "lenient_decimal")]
        unit_price: Decimal,
    },
    /// Storage-style metering: one reading per day; amount = sum of readings / days in month x unit_price.
    DailyAverage {
        #[serde(deserialize_with = "lenient_decimal")]
        unit_price: Decimal,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Credit,
    Collect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    Approve,
    Reject,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Event {
    pub date: NaiveDate,
    #[serde(flatten)]
    pub kind: EventKind,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EventKind {
    Provision {
        contract: String,
    },
    Usage {
        event_id: String,
        contract: String,
        metric: String,
        quantity: u64,
    },
    /// A raw reading from the product, by service. `used_on` is the day it was used (default: the
    /// day it arrived).
    MeterRead {
        event_id: String,
        service: String,
        meter: String,
        quantity: u64,
        #[serde(default)]
        used_on: Option<NaiveDate>,
    },
    /// The product's own total for one service, meter and day: the independent side of C-42.
    SourceTotal {
        service: String,
        meter: String,
        used_on: NaiveDate,
        quantity: u64,
    },
    /// Tie a product service to a contract. Readings held for it are released.
    RegisterService {
        service: String,
        contract: String,
    },
    /// Add a meter to the catalog. Readings held for it are released if the contract prices it.
    MapMeter {
        meter: String,
        metric: String,
    },
    /// A cloud marketplace refused a daily metering record.
    MeteringRejected {
        contract: String,
        metric: String,
        used_on: NaiveDate,
        reason: String,
    },
    /// The record was fixed, sent again and accepted.
    MeteringAccepted {
        contract: String,
        metric: String,
        used_on: NaiveDate,
    },
    ClosePeriod {
        period: String,
    },
    ServicesComplete {
        contract: String,
        line: String,
    },
    DeliverData {
        contract: String,
        line: String,
    },
    Modify {
        contract: String,
        line: String,
        #[serde(deserialize_with = "lenient_money")]
        new_amount: Money,
        effective: NaiveDate,
    },
    Payment {
        payment_id: String,
        customer: String,
        #[serde(deserialize_with = "lenient_money")]
        amount: Money,
        #[serde(default)]
        remittance: Vec<String>,
        #[serde(default)]
        reason: Option<String>,
    },
    Match {
        payment_id: String,
        invoice: String,
    },
    Dispute {
        invoice: String,
        reason: String,
    },
    ResolveDispute {
        invoice: String,
        outcome: Outcome,
        #[serde(default, deserialize_with = "lenient_money_opt")]
        amount: Option<Money>,
        /// For a credit: was it our mistake? (section 17.4)
        #[serde(default)]
        root_cause: RootCause,
        /// For a billing error: the pre-bill check that should have caught it.
        #[serde(default)]
        missed_check: Option<String>,
    },
    ProvisionAllowance {
        #[serde(deserialize_with = "lenient_money")]
        amount: Money,
    },
    WriteOff {
        invoice: String,
        #[serde(deserialize_with = "lenient_money")]
        amount: Money,
        posted_by: String,
        approved_by: String,
    },
    CreditApprove {
        contract: String,
        approved_by: String,
    },
    Sign {
        contract: String,
    },
    AiSuggestion {
        payment_id: String,
        invoice: String,
        #[serde(deserialize_with = "lenient_money")]
        amount: Money,
        #[serde(deserialize_with = "lenient_decimal")]
        confidence: Decimal,
        model: String,
        prompt_version: String,
        rationale: String,
        /// Optional ground truth for C-16: was this suggestion the right match?
        #[serde(default)]
        correct: Option<bool>,
    },
    Review {
        payment_id: String,
        invoice: String,
        decision: Decision,
        reviewer: String,
    },
    /// Prospective plan change for a usage line (section 14.2).
    ChangePlan {
        contract: String,
        line: String,
        effective: NaiveDate,
        plan: String,
        pricing: Pricing,
    },
    /// The card charge for an invoice failed (section 14.4).
    ChargeFailed {
        invoice: String,
    },
    /// A retried card charge for a failed invoice succeeds.
    ChargeRetry {
        invoice: String,
    },
    /// A marketplace pays the seller for invoices it billed, net of its fee.
    MarketplaceDisbursement {
        payment_id: String,
        marketplace: String,
        #[serde(deserialize_with = "lenient_money")]
        amount: Money,
        invoices: Vec<String>,
    },
    ChangePaymentMethod {
        customer: String,
        to: PaymentMethod,
        effective: NaiveDate,
    },
    /// The customer sets (or clears, with 0) their own monthly spend alert. Notifications only:
    /// usage is never capped (section 14.6).
    SetSpendAlert {
        customer: String,
        #[serde(deserialize_with = "lenient_money")]
        amount: Money,
    },
    /// Something new to bill. Its readings are held until it goes live (section 16).
    RegisterCapability {
        capability: String,
        meter: String,
        metric: String,
        billing_unit: String,
        #[serde(default)]
        source_unit: Option<String>,
        #[serde(default)]
        daily: bool,
        #[serde(default)]
        owner: String,
    },
    /// Price a capability from the rate card, or in credits (one credit is 1.00).
    SetCapabilityRating {
        capability: String,
        #[serde(default)]
        price_ref: Option<String>,
        #[serde(default, deserialize_with = "lenient_decimal_opt")]
        credits_per_unit: Option<Decimal>,
        #[serde(default)]
        conversion: Conversion,
        #[serde(default, deserialize_with = "lenient_decimal_opt")]
        cost_per_unit: Option<Decimal>,
    },
    AddBillingTest {
        test_id: String,
        capability: String,
        readings: Vec<TestReading>,
        expected: TestExpect,
    },
    RevenueSignoff {
        capability: String,
        by: String,
        #[serde(default)]
        note: String,
    },
    GoLive {
        capability: String,
    },
    /// Issue a flagged draft as it stands (section 17.4).
    ReleaseDraft {
        invoice: String,
        by: String,
        reason: String,
    },
    /// Rebuild a flagged draft after its cause was fixed, and check it again.
    CorrectDraft {
        invoice: String,
        by: String,
        root_cause: String,
        reason: String,
    },
    /// No invoice for this contract, line and period.
    VoidDraft {
        invoice: String,
        by: String,
        reason: String,
    },
    /// Someone types a price into the billing setup. Unlike `change_plan` it is not an amendment, so
    /// the contract's own price doesn't move; the rate check compares the two (section 17.3).
    LoadPrice {
        contract: String,
        line: String,
        effective: NaiveDate,
        pricing: Pricing,
        by: String,
    },
    /// The customer buys more prepaid credits on an existing credit line.
    TopUpCredits {
        contract: String,
        line: String,
        #[serde(deserialize_with = "lenient_money")]
        amount: Money,
        expires: NaiveDate,
    },
}

impl EventKind {
    pub fn type_name(&self) -> &'static str {
        match self {
            EventKind::Provision { .. } => "provision",
            EventKind::Usage { .. } => "usage",
            EventKind::MeterRead { .. } => "meter_read",
            EventKind::SourceTotal { .. } => "source_total",
            EventKind::RegisterService { .. } => "register_service",
            EventKind::MapMeter { .. } => "map_meter",
            EventKind::MeteringRejected { .. } => "metering_rejected",
            EventKind::MeteringAccepted { .. } => "metering_accepted",
            EventKind::ClosePeriod { .. } => "close_period",
            EventKind::ServicesComplete { .. } => "services_complete",
            EventKind::DeliverData { .. } => "deliver_data",
            EventKind::Modify { .. } => "modify",
            EventKind::Payment { .. } => "payment",
            EventKind::Match { .. } => "match",
            EventKind::Dispute { .. } => "dispute",
            EventKind::ResolveDispute { .. } => "resolve_dispute",
            EventKind::ProvisionAllowance { .. } => "provision_allowance",
            EventKind::WriteOff { .. } => "write_off",
            EventKind::CreditApprove { .. } => "credit_approve",
            EventKind::Sign { .. } => "sign",
            EventKind::AiSuggestion { .. } => "ai_suggestion",
            EventKind::Review { .. } => "review",
            EventKind::ChangePlan { .. } => "change_plan",
            EventKind::ChargeFailed { .. } => "charge_failed",
            EventKind::ChargeRetry { .. } => "charge_retry",
            EventKind::MarketplaceDisbursement { .. } => "marketplace_disbursement",
            EventKind::ChangePaymentMethod { .. } => "change_payment_method",
            EventKind::SetSpendAlert { .. } => "set_spend_alert",
            EventKind::RegisterCapability { .. } => "register_capability",
            EventKind::SetCapabilityRating { .. } => "set_capability_rating",
            EventKind::AddBillingTest { .. } => "add_billing_test",
            EventKind::RevenueSignoff { .. } => "revenue_signoff",
            EventKind::GoLive { .. } => "go_live",
            EventKind::ReleaseDraft { .. } => "release_draft",
            EventKind::CorrectDraft { .. } => "correct_draft",
            EventKind::VoidDraft { .. } => "void_draft",
            EventKind::LoadPrice { .. } => "load_price",
            EventKind::TopUpCredits { .. } => "top_up_credits",
        }
    }
}

/// One expected check, evaluated after the run (section 3.5).
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "check", rename_all = "snake_case")]
pub enum Expected {
    AccountBalance {
        account: String,
        as_of: NaiveDate,
        #[serde(deserialize_with = "lenient_money")]
        value: Money,
    },
    InvoiceTotal {
        invoice: String,
        #[serde(deserialize_with = "lenient_money")]
        value: Money,
    },
    ControlExceptions {
        control: String,
        value: u32,
    },
    ContractStatus {
        contract: String,
        value: String,
    },
    /// One column of capabilities.csv.
    Capability {
        capability: String,
        field: String,
        value: String,
    },
    /// The status of a draft in prebill_review.csv.
    DraftStatus {
        invoice: String,
        value: String,
    },
    /// One column of billing_quality.csv.
    BillingQuality {
        period: String,
        field: String,
        value: String,
    },
}

impl Scenario {
    pub fn from_json(text: &str) -> Result<Scenario, ScenarioError> {
        let sc: Scenario = serde_json::from_str(text).map_err(|e| ScenarioError::Parse {
            path: "<json>".into(),
            message: e.to_string(),
        })?;
        sc.validate()?;
        Ok(sc)
    }

    pub fn load(path: &Path) -> Result<Scenario, ScenarioError> {
        let shown = path.display().to_string();
        let text = std::fs::read_to_string(path)
            .map_err(|e| ScenarioError::Io { path: shown.clone(), message: e.to_string() })?;
        let sc: Scenario = serde_json::from_str(&text)
            .map_err(|e| ScenarioError::Parse { path: shown, message: e.to_string() })?;
        sc.validate()?;
        Ok(sc)
    }

    /// Load every *.json file in a directory, sorted by file name.
    pub fn load_dir(dir: &Path) -> Result<Vec<Scenario>, ScenarioError> {
        let rd = std::fs::read_dir(dir)
            .map_err(|e| ScenarioError::Io { path: dir.display().to_string(), message: e.to_string() })?;
        let mut paths: Vec<_> = rd
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|x| x == "json"))
            .collect();
        paths.sort();
        paths.iter().map(|p| Scenario::load(p)).collect()
    }

    /// Structural checks so the engine can trust references.
    pub fn validate(&self) -> Result<(), ScenarioError> {
        let mut problems = Vec::new();
        let customers: BTreeSet<&str> = self.customers.iter().map(|c| c.id.as_str()).collect();
        let mut seen = BTreeSet::new();
        for k in &self.contracts {
            if !seen.insert(k.id.as_str()) {
                problems.push(format!("duplicate contract id {}", k.id));
            }
            if !customers.contains(k.customer.as_str()) {
                problems.push(format!("contract {} names unknown customer {}", k.id, k.customer));
            }
            if k.end < k.start {
                problems.push(format!("contract {} ends before it starts", k.id));
            }
            for l in &k.lines {
                let need = |ok: bool, what: &str, problems: &mut Vec<String>| {
                    if !ok {
                        problems.push(format!("{}-{} ({}) needs {}", k.id, l.id, l.kind, what));
                    }
                };
                match l.kind {
                    LineKind::Subscription => {
                        need(l.amount.is_some(), "amount", &mut problems);
                        need(l.billing.is_some(), "billing", &mut problems);
                    }
                    LineKind::Usage => {
                        need(l.metric.is_some(), "metric", &mut problems);
                        need(l.pricing.is_some(), "pricing", &mut problems);
                    }
                    LineKind::Commit => {
                        need(l.amount.is_some(), "amount", &mut problems);
                        need(l.metric.is_some(), "metric", &mut problems);
                        need(l.pricing.is_some(), "pricing", &mut problems);
                    }
                    LineKind::PrepaidCredits | LineKind::PromoCredits => {
                        need(l.amount.is_some(), "amount", &mut problems);
                        need(l.expires.is_some(), "expires", &mut problems);
                    }
                    LineKind::Services | LineKind::DataLicense | LineKind::DataAccess => {
                        need(l.amount.is_some(), "amount", &mut problems);
                    }
                }
            }
        }
        for s in &self.services {
            if !seen.contains(s.contract.as_str()) {
                problems.push(format!("service {} names unknown contract {}", s.service, s.contract));
            }
        }
        for c in &self.customers {
            if crate::billing::PaymentTerms::parse(&c.terms).is_none() {
                problems.push(format!("customer {} has terms {:?}; expected \"net N\"", c.id, c.terms));
            }
            if c.payment_method == PaymentMethod::Marketplace && c.marketplace.is_none() {
                problems.push(format!("customer {} pays by marketplace but has no marketplace block", c.id));
            }
        }
        if problems.is_empty() {
            Ok(())
        } else {
            Err(ScenarioError::Invalid { id: self.id.clone(), problems })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub const S01: &str = include_str!("../tests/fixtures/S01.json");

    #[test]
    fn loads_the_design_example() {
        let sc = Scenario::from_json(S01).unwrap();
        assert_eq!(sc.id, "S01");
        assert_eq!(sc.contracts[0].lines[0].amount, Some(Money::parse("120000.00")));
        assert!(sc.events.iter().any(|e| matches!(e.kind, EventKind::Payment { .. })));
    }

    #[test]
    fn rejects_unknown_customer_and_bad_terms() {
        let bad = S01.replace("\"customer\": \"C1\",\n      \"signed\"", "\"customer\": \"C9\",\n      \"signed\"");
        assert!(Scenario::from_json(&bad).is_err());
        let bad = S01.replace("net 30", "2 weeks");
        assert!(Scenario::from_json(&bad).is_err());
    }

    #[test]
    fn accepts_numbers_as_amounts() {
        let t = S01.replace("\"120000.00\"", "120000.00");
        let sc = Scenario::from_json(&t).unwrap();
        assert_eq!(sc.contracts[0].lines[0].amount, Some(Money::parse("120000")));
    }
}
