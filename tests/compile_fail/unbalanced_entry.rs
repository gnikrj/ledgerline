// C-03: code outside the ledger module cannot build an entry without the balance check.
use ledgerline::ledger::BalancedEntry;

fn main() {
    let _e = BalancedEntry { date: Default::default(), memo: String::new(), source: String::new(), lines: vec![] };
}
