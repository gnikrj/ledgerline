//! The meter registry and launch kit (DESIGN section 16).
//!
//! A capability is anything new that will be billed. It moves requested -> priced -> live, and each
//! step is a different type. Control C-46: only `Capability<Live>` has `rate`, the call billing uses,
//! so usage of something that has not launched cannot be rated onto an invoice (see
//! tests/compile_fail/bill_unlaunched_capability.rs).

use crate::money::Money;
use crate::scenario::{Conversion, Granularity, Pricing, Rounding, TestExpect, TestReading};
use crate::usage::{self, ClosedUsagePeriod, UsageRecord};
use chrono::NaiveDate;
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::{Decimal, RoundingStrategy};
use std::collections::BTreeMap;

/// What was registered, the same in every state.
#[derive(Debug, Clone)]
pub struct Profile {
    pub capability: String,
    pub meter: String,
    pub metric: String,
    pub billing_unit: String,
    pub source_unit: String,
    pub owner: String,
    pub requested_on: NaiveDate,
}

/// The price and the unit conversion a launch is tested with.
#[derive(Debug, Clone)]
pub struct Rating {
    /// Rate-card line, or the credits charged per unit.
    pub price_label: String,
    pub list_price: Pricing,
    pub conversion: Conversion,
    /// Illustrative cost to serve one billing unit.
    pub cost_per_unit: Option<Decimal>,
}

#[derive(Debug, Clone)]
pub struct SignOff {
    pub by: String,
    pub on: NaiveDate,
    pub note: String,
}

#[derive(Debug, Clone)]
pub struct BillingTest {
    pub id: String,
    pub readings: Vec<TestReading>,
    pub expected: TestExpect,
}

#[derive(Debug, Clone)]
pub struct Requested;

#[derive(Debug, Clone)]
pub struct Priced {
    rating: Rating,
    signoff: Option<SignOff>,
}

#[derive(Debug, Clone)]
pub struct Live {
    rating: Rating,
    signoff: Option<SignOff>,
    since: Option<NaiveDate>,
}

/// A billable capability in launch state `S`. Fields are private: the only way to reach `Live` is
/// `Capability<Priced>::go_live`.
#[derive(Debug, Clone)]
pub struct Capability<S> {
    profile: Profile,
    tests: Vec<BillingTest>,
    state: S,
}

/// Usage of one metric, converted to billing units and priced.
#[derive(Debug, Clone, PartialEq)]
pub struct Rated {
    /// Billing units on the invoice.
    pub quantity: u64,
    pub peak_day: u64,
    /// Units as metered.
    pub source: u64,
    /// Billing units before rounding.
    pub exact: Decimal,
    pub amount: Money,
}

fn round_units(x: Decimal, r: Rounding) -> u64 {
    let whole = match r {
        Rounding::Up => x.ceil(),
        Rounding::Down => x.floor(),
        Rounding::Nearest => x.round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero),
    };
    whole.to_u64().unwrap_or(u64::MAX)
}

/// The one place usage is converted, rounded and priced. Billing reaches it through
/// `Capability<Live>::rate`; launch tests run it with the proposed rating.
fn rate_records(conv: &Conversion, records: &[UsageRecord], metric: &str, pricing: &Pricing, month_days: u32) -> Rated {
    let (source, source_peak) = usage::measure(records, metric);
    if conv.is_identity() {
        let amount = usage::rate_quantities(pricing, source, source_peak, month_days);
        return Rated { quantity: source, peak_day: source_peak, source, exact: Decimal::from(source), amount };
    }
    let mut days: BTreeMap<NaiveDate, (u64, u64)> = BTreeMap::new();
    for r in records.iter().filter(|r| r.metric == metric) {
        let e = days.entry(r.date).or_default();
        e.0 += r.quantity;
        e.1 += round_units(conv.exact(r.quantity), conv.rounding);
    }
    let of_day = |d: &(u64, u64)| if conv.granularity == Granularity::PerReading { d.1 } else { round_units(conv.exact(d.0), conv.rounding) };
    let quantity = match conv.granularity {
        Granularity::PerPeriod => round_units(conv.exact(source), conv.rounding),
        _ => days.values().map(of_day).sum(),
    };
    let peak_day = days.values().map(of_day).max().unwrap_or(0);
    Rated { quantity, peak_day, source, exact: conv.exact(source), amount: usage::rate_quantities(pricing, quantity, peak_day, month_days) }
}

#[derive(Debug, Clone)]
pub struct TestResult {
    pub id: String,
    pub expected: TestExpect,
    pub quantity: u64,
    pub amount: Money,
}

impl TestResult {
    pub fn passed(&self) -> bool {
        self.quantity == self.expected.quantity_billed && self.amount == self.expected.amount
    }
}

fn run_test(t: &BillingTest, metric: &str, rating: &Rating) -> TestResult {
    // each month in the test is rated on its own, as billing would
    let mut months: BTreeMap<String, Vec<UsageRecord>> = BTreeMap::new();
    for (i, r) in t.readings.iter().enumerate() {
        let rec = UsageRecord { event_id: format!("{}-{i}", t.id), date: r.used_on, metric: metric.into(), quantity: r.quantity };
        months.entry(usage::period_of(r.used_on)).or_default().push(rec);
    }
    let (mut quantity, mut amount) = (0, Money::ZERO);
    for (label, recs) in &months {
        let x = rate_records(&rating.conversion, recs, metric, &rating.list_price, usage::month_days(label));
        quantity += x.quantity;
        amount += x.amount;
    }
    TestResult { id: t.id.clone(), expected: t.expected.clone(), quantity, amount }
}

impl<S> Capability<S> {
    pub fn profile(&self) -> &Profile {
        &self.profile
    }
}

impl Capability<Requested> {
    pub fn register(profile: Profile) -> Capability<Requested> {
        Capability { profile, tests: vec![], state: Requested }
    }

    pub fn price(self, rating: Rating) -> Capability<Priced> {
        Capability { profile: self.profile, tests: self.tests, state: Priced { rating, signoff: None } }
    }
}

/// A refused go-live: the capability, still not live, and why.
pub type Refused = (Box<Capability<Priced>>, Vec<String>);

impl Capability<Priced> {
    /// A new rating clears the sign-off: revenue reviewed the old one.
    pub fn price(self, rating: Rating) -> Capability<Priced> {
        Capability { profile: self.profile, tests: self.tests, state: Priced { rating, signoff: None } }
    }

    pub fn sign_off(&mut self, by: &str, note: &str, on: NaiveDate) {
        self.state.signoff = Some(SignOff { by: by.into(), on, note: note.into() });
    }

    /// Why this capability may not go live yet. Empty means it may.
    pub fn blockers(&self) -> Vec<String> {
        let mut why = vec![];
        if self.tests.is_empty() {
            why.push("no billing test".to_string());
        }
        for r in self.tests.iter().map(|t| run_test(t, &self.profile.metric, &self.state.rating)).filter(|r| !r.passed()) {
            why.push(format!("test {} bills {} for {}, expected {} for {}", r.id, r.quantity, r.amount, r.expected.quantity_billed, r.expected.amount));
        }
        if self.state.signoff.is_none() {
            why.push("no revenue sign-off".to_string());
        }
        why
    }

    /// The only road to `Capability<Live>`. A refusal hands the capability back with the reasons.
    pub fn go_live(self, on: NaiveDate) -> Result<Capability<Live>, Refused> {
        let why = self.blockers();
        if !why.is_empty() {
            return Err((Box::new(self), why));
        }
        let Priced { rating, signoff } = self.state;
        Ok(Capability { profile: self.profile, tests: self.tests, state: Live { rating, signoff, since: Some(on) } })
    }
}

impl Capability<Live> {
    /// Rate a closed period for an invoice. No other launch state has this method.
    pub fn rate(&self, closed: &ClosedUsagePeriod, metric: &str, pricing: &Pricing) -> Rated {
        self.rate_open(closed.records(), metric, pricing, closed.month_days())
    }

    /// The same rating for usage that is not invoiced yet (spend alerts, thresholds).
    pub(crate) fn rate_open(&self, records: &[UsageRecord], metric: &str, pricing: &Pricing, month_days: u32) -> Rated {
        rate_records(&self.state.rating.conversion, records, metric, pricing, month_days)
    }

    /// Meters that were already billing before the launch kit existed: live, readings in billing units.
    pub(crate) fn established() -> Capability<Live> {
        let start = NaiveDate::MIN;
        let profile = Profile { capability: String::new(), meter: String::new(), metric: String::new(), billing_unit: String::new(), source_unit: String::new(), owner: String::new(), requested_on: start };
        let rating = Rating { price_label: String::new(), list_price: Pricing::Flat { unit_price: Decimal::ZERO }, conversion: Conversion::default(), cost_per_unit: None };
        Capability { profile, tests: vec![], state: Live { rating, signoff: None, since: None } }
    }
}

/// A registered capability in whichever state it has reached.
#[derive(Debug, Clone)]
pub enum Entry {
    Requested(Capability<Requested>),
    Priced(Capability<Priced>),
    Live(Capability<Live>),
}

impl Entry {
    pub fn profile(&self) -> &Profile {
        match self {
            Entry::Requested(c) => &c.profile,
            Entry::Priced(c) => &c.profile,
            Entry::Live(c) => &c.profile,
        }
    }

    fn tests(&self) -> &[BillingTest] {
        match self {
            Entry::Requested(c) => &c.tests,
            Entry::Priced(c) => &c.tests,
            Entry::Live(c) => &c.tests,
        }
    }

    pub fn add_test(&mut self, t: BillingTest) {
        let tests = match self {
            Entry::Requested(c) => &mut c.tests,
            Entry::Priced(c) => &mut c.tests,
            Entry::Live(c) => &mut c.tests,
        };
        // the same id again replaces the test
        tests.retain(|x| x.id != t.id);
        tests.push(t);
    }

    pub fn rating(&self) -> Option<&Rating> {
        match self {
            Entry::Requested(_) => None,
            Entry::Priced(c) => Some(&c.state.rating),
            Entry::Live(c) => Some(&c.state.rating),
        }
    }

    pub fn signoff(&self) -> Option<&SignOff> {
        match self {
            Entry::Requested(_) => None,
            Entry::Priced(c) => c.state.signoff.as_ref(),
            Entry::Live(c) => c.state.signoff.as_ref(),
        }
    }

    pub fn live_on(&self) -> Option<NaiveDate> {
        if let Entry::Live(c) = self { c.state.since } else { None }
    }

    /// Every test with its result under the current rating (None before there is one).
    pub fn test_results(&self) -> Vec<(BillingTest, Option<TestResult>)> {
        self.tests().iter().map(|t| (t.clone(), self.rating().map(|r| run_test(t, &self.profile().metric, r)))).collect()
    }

    pub fn blockers(&self) -> Vec<String> {
        match self {
            Entry::Requested(_) => vec!["no rating".into()],
            Entry::Priced(c) => c.blockers(),
            Entry::Live(_) => vec![],
        }
    }

    fn tests_pass(&self) -> bool {
        let r = self.test_results();
        !r.is_empty() && r.iter().all(|(_, x)| x.as_ref().is_some_and(TestResult::passed))
    }

    pub fn state(&self) -> &'static str {
        match self {
            Entry::Requested(_) => "requested",
            Entry::Live(_) => "live",
            Entry::Priced(_) if !self.tests_pass() => "priced",
            Entry::Priced(_) if self.signoff().is_none() => "tested",
            Entry::Priced(_) => "signed off",
        }
    }

    pub fn readiness(&self) -> &'static str {
        match self.state() {
            "requested" | "priced" => "red",
            "live" => "green",
            _ => "yellow",
        }
    }

    /// Value of source-unit records at a price, through the same rating (used for held usage).
    pub fn value(&self, records: &[UsageRecord], pricing: Option<&Pricing>, month_days: u32) -> Option<Money> {
        let r = self.rating()?;
        Some(rate_records(&r.conversion, records, &self.profile().metric, pricing.unwrap_or(&r.list_price), month_days).amount)
    }
}

/// Every capability that came through the launch kit, plus the established meters.
#[derive(Debug, Clone)]
pub struct Registry {
    pub entries: Vec<Entry>,
    established: Capability<Live>,
}

impl Default for Registry {
    fn default() -> Self {
        Registry { entries: vec![], established: Capability::established() }
    }
}

impl Registry {
    pub fn position(&self, capability: &str) -> Option<usize> {
        self.entries.iter().position(|e| e.profile().capability == capability)
    }

    pub fn for_metric(&self, metric: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.profile().metric == metric)
    }

    /// The live capability that bills a metric; None while its launch is not finished.
    pub fn live(&self, metric: &str) -> Option<&Capability<Live>> {
        match self.for_metric(metric) {
            None => Some(&self.established),
            Some(Entry::Live(c)) => Some(c),
            Some(_) => None,
        }
    }

    pub fn is_live(&self, metric: &str) -> bool {
        self.live(metric).is_some()
    }
}

/// The unit conversion in words, for reports.
pub fn rule_text(p: &Profile, c: &Conversion) -> String {
    if c.is_identity() {
        return format!("metered in {}", p.billing_unit);
    }
    let how = match c.rounding {
        Rounding::Up => "rounded up",
        Rounding::Nearest => "rounded to nearest",
        Rounding::Down => "rounded down",
    };
    let each = match c.granularity {
        Granularity::PerReading => "on each reading",
        Granularity::PerDay => "once a day",
        Granularity::PerPeriod => "once per invoice",
    };
    format!("{} to {}, {how} {each}", p.source_unit, p.billing_unit)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn conv(rounding: Rounding, granularity: Granularity) -> Conversion {
        Conversion { factor: "1/60".parse().unwrap(), rounding, granularity }
    }

    fn recs(q: &[(&str, u64)]) -> Vec<UsageRecord> {
        q.iter().enumerate().map(|(i, (day, n))| UsageRecord { event_id: i.to_string(), date: d(day), metric: "m".into(), quantity: *n }).collect()
    }

    fn rating(c: Conversion) -> Rating {
        Rating { price_label: "x".into(), list_price: Pricing::Flat { unit_price: dec!(0.20) }, conversion: c, cost_per_unit: None }
    }

    fn priced(c: Conversion) -> Capability<Priced> {
        let p = Profile { capability: "ai".into(), meter: "s".into(), metric: "m".into(), billing_unit: "minutes".into(), source_unit: "seconds".into(), owner: "PM".into(), requested_on: d("2026-03-01") };
        Capability::register(p).price(rating(c))
    }

    #[test]
    fn where_you_round_changes_the_bill() {
        // 90 s + 90 s on day one, 90 s on day two = 270 s = 4.5 minutes
        let r = recs(&[("2026-03-01", 90), ("2026-03-01", 90), ("2026-03-02", 90)]);
        let q = |ro, g| rate_records(&conv(ro, g), &r, "m", &rating(Conversion::default()).list_price, 31).quantity;
        assert_eq!(q(Rounding::Up, Granularity::PerReading), 6);
        assert_eq!(q(Rounding::Up, Granularity::PerDay), 5);
        assert_eq!(q(Rounding::Up, Granularity::PerPeriod), 5);
        assert_eq!(q(Rounding::Down, Granularity::PerReading), 3);
        assert_eq!(q(Rounding::Down, Granularity::PerPeriod), 4);
        assert_eq!(q(Rounding::Nearest, Granularity::PerPeriod), 5);
    }

    #[test]
    fn whole_units_are_not_rounded_up() {
        let x = rate_records(&conv(Rounding::Up, Granularity::PerReading), &recs(&[("2026-03-01", 120)]), "m", &rating(Conversion::default()).list_price, 31);
        assert_eq!((x.quantity, x.exact, x.source), (2, dec!(2), 120));
    }

    #[test]
    fn go_live_needs_a_passing_test_and_a_sign_off() {
        let test = |q, amt: &str| BillingTest { id: "T1".into(), readings: vec![TestReading { quantity: 90, used_on: d("2026-03-01") }], expected: TestExpect { quantity_billed: q, amount: Money::parse(amt) } };
        let c = priced(conv(Rounding::Up, Granularity::PerPeriod));
        let (c, why) = c.go_live(d("2026-03-10")).unwrap_err();
        assert_eq!(why, ["no billing test", "no revenue sign-off"]);
        let mut e = Entry::Priced(*c);
        e.add_test(test(1, "0.20"));
        assert_eq!((e.state(), e.readiness()), ("priced", "red"));
        e.add_test(test(2, "0.40"));
        assert_eq!((e.state(), e.readiness()), ("tested", "yellow"));
        let Entry::Priced(mut c) = e else { unreachable!() };
        c.sign_off("Revenue", "as consumed", d("2026-03-12"));
        // a new rating needs a new sign-off
        assert_eq!(c.clone().price(rating(conv(Rounding::Up, Granularity::PerPeriod))).blockers(), ["no revenue sign-off"]);
        assert!(c.go_live(d("2026-03-14")).is_ok());
    }
}
