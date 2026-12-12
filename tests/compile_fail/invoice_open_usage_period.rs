// C-02: an invoice can only be built from a closed usage period. An open `UsagePeriod`
// is a different type, so it cannot be used as a billing source.
use ledgerline::billing::BillingSource;
use ledgerline::usage::UsagePeriod;

fn main() {
    let open = UsagePeriod::new("K1", "2026-01");
    let _source = BillingSource::Usage(open);
}
