// C-05: `apply` takes the Payment by value and Payment is not Clone, so the same
// payment cannot be applied a second time.
use chrono::NaiveDate;
use ledgerline::billing::Receivables;
use ledgerline::cash::{apply, BankFeed, BankLine};
use ledgerline::money::Money;

fn main() {
    let mut feed = BankFeed::new();
    let mut ar = Receivables::default();
    let payment = feed
        .receive(BankLine {
            payment_id: "P1".into(),
            customer: "C1".into(),
            date: NaiveDate::from_ymd_opt(2026, 2, 1).unwrap(),
            amount: Money::parse("100.00"),
            remittance: vec![],
            reason: None,
        })
        .unwrap();
    let _first = apply(payment, &mut ar);
    let _second = apply(payment, &mut ar);
}
