//! Flow metrics: stage clocks per item, a Little's Law flow table per stage, and DSO lives in
//! collections.rs. Cycle times are in calendar days.

use chrono::NaiveDate;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Stage {
    Provisioning,
    Billing,
    DaysToPay,
    DaysToApply,
    DisputeCycle,
}

impl Stage {
    pub const ALL: [Stage; 5] =
        [Stage::Provisioning, Stage::Billing, Stage::DaysToPay, Stage::DaysToApply, Stage::DisputeCycle];

    pub fn name(self) -> &'static str {
        match self {
            Stage::Provisioning => "provisioning (signed to provisioned)",
            Stage::Billing => "billing lag (trigger to invoice)",
            Stage::DaysToPay => "days to pay (invoice to first cash)",
            Stage::DaysToApply => "days to apply (cash received to applied)",
            Stage::DisputeCycle => "dispute cycle (opened to resolved)",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Clock {
    pub stage: Stage,
    pub item: String,
    pub start: NaiveDate,
    pub end: Option<NaiveDate>,
}

impl Clock {
    pub fn days(&self) -> Option<i64> {
        self.end.map(|e| (e - self.start).num_days())
    }
}

#[derive(Debug, Default, Clone)]
pub struct Clocks {
    pub all: Vec<Clock>,
}

impl Clocks {
    pub fn open(&mut self, stage: Stage, item: impl Into<String>, start: NaiveDate) {
        self.all.push(Clock { stage, item: item.into(), start, end: None });
    }

    /// Close the oldest open clock for this item. Returns false if none was open.
    pub fn close(&mut self, stage: Stage, item: &str, end: NaiveDate) -> bool {
        match self.all.iter_mut().find(|c| c.stage == stage && c.item == item && c.end.is_none()) {
            Some(c) => {
                c.end = Some(end);
                true
            }
            None => false,
        }
    }

    pub fn complete(&mut self, stage: Stage, item: impl Into<String>, start: NaiveDate, end: NaiveDate) {
        self.all.push(Clock { stage, item: item.into(), start, end: Some(end) });
    }
}

#[derive(Debug, Clone)]
pub struct FlowRow {
    pub stage: Stage,
    pub started: usize,
    pub completed: usize,
    pub still_open: usize,
    pub avg_wip: f64,
    pub throughput_per_day: f64,
    pub implied_cycle_days: Option<f64>,
    pub measured_cycle_days: Option<f64>,
}

/// Little's Law per stage: WIP = throughput x cycle time. Average WIP is sampled each day of
/// the stage's window (first start to `as_of`); throughput is completions per day in the
/// window. Implied cycle time (WIP / throughput) is compared with the measured average of
/// completed items. They differ when items are still open, which is the point: open items are
/// work the average of finished items hides.
pub fn flow_table(clocks: &[Clock], as_of: NaiveDate) -> Vec<FlowRow> {
    let mut rows = Vec::new();
    for stage in Stage::ALL {
        let cs: Vec<&Clock> = clocks.iter().filter(|c| c.stage == stage && c.start <= as_of).collect();
        if cs.is_empty() {
            continue;
        }
        let first = cs.iter().map(|c| c.start).min().unwrap_or(as_of);
        let window = ((as_of - first).num_days() + 1).max(1) as f64;
        let item_days: i64 = cs
            .iter()
            .map(|c| {
                let end = c.end.map(|e| e.min(as_of)).unwrap_or(as_of);
                (end - c.start).num_days().max(0)
            })
            .sum();
        let completed: Vec<i64> = cs.iter().filter_map(|c| c.days()).collect();
        let avg_wip = item_days as f64 / window;
        let throughput = completed.len() as f64 / window;
        rows.push(FlowRow {
            stage,
            started: cs.len(),
            completed: completed.len(),
            still_open: cs.len() - completed.len(),
            avg_wip,
            throughput_per_day: throughput,
            implied_cycle_days: (throughput > 0.0).then_some(avg_wip / throughput),
            measured_cycle_days: (!completed.is_empty()).then(|| completed.iter().sum::<i64>() as f64 / completed.len() as f64),
        });
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn little_law_holds_when_everything_completes() {
        let mut c = Clocks::default();
        c.complete(Stage::DaysToPay, "I1", d("2026-01-01"), d("2026-01-11"));
        c.complete(Stage::DaysToPay, "I2", d("2026-01-05"), d("2026-01-25"));
        let rows = flow_table(&c.all, d("2026-01-31"));
        let r = &rows[0];
        assert_eq!(r.completed, 2);
        assert!((r.implied_cycle_days.unwrap() - r.measured_cycle_days.unwrap()).abs() < 1e-9);
        assert!((r.measured_cycle_days.unwrap() - 15.0).abs() < 1e-9);
    }

    #[test]
    fn open_items_pull_implied_above_measured() {
        let mut c = Clocks::default();
        c.complete(Stage::DaysToPay, "I1", d("2026-01-01"), d("2026-01-11"));
        c.open(Stage::DaysToPay, "I2", d("2026-01-05"));
        let r = &flow_table(&c.all, d("2026-01-31"))[0];
        assert_eq!(r.still_open, 1);
        assert!(r.implied_cycle_days.unwrap() > r.measured_cycle_days.unwrap());
    }

    #[test]
    fn close_finds_the_open_clock() {
        let mut c = Clocks::default();
        c.open(Stage::DisputeCycle, "I1", d("2026-02-10"));
        assert!(c.close(Stage::DisputeCycle, "I1", d("2026-02-20")));
        assert!(!c.close(Stage::DisputeCycle, "I1", d("2026-02-21")));
        assert_eq!(c.all[0].days(), Some(10));
    }
}
