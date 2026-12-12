// C-02: an `Invoice` has private fields; the only constructor is `Invoice::issue(BillingSource, ..)`.
use ledgerline::billing::Invoice;

fn main() {
    let _forged = Invoice { id: String::new() };
}
