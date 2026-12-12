// C-01: billing needs a `&Contract<Active>`. A draft contract has not passed the credit check.
use chrono::NaiveDate;
use ledgerline::billing::schedule;
use ledgerline::contract::{Contract, Draft};

fn main() {
    let day = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
    let draft = Contract::<Draft>::draft("K1", "C1", day, day, day, vec![]);
    let _invoices = schedule(&draft);
}
