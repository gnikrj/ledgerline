// C-48: receivables accept only a `ReviewedInvoice`. A draft has to pass the checks or be released.
use ledgerline::billing::Receivables;
use ledgerline::prebill::DraftInvoice;

fn skip_review(ar: &mut Receivables, draft: DraftInvoice) {
    ar.add(draft);
}

fn main() {}
