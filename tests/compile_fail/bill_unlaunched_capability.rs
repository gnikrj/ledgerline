// C-46: only `Capability<Live>` has the rating call billing uses. A capability that is priced but
// not launched can't be rated for an invoice.
use ledgerline::capability::{Capability, Priced};
use ledgerline::scenario::Pricing;
use ledgerline::usage::ClosedUsagePeriod;

fn bill_early(capability: &Capability<Priced>, usage: &ClosedUsagePeriod, price: &Pricing) {
    let _rated = capability.rate(usage, "ai_minutes", price);
}

fn main() {}
