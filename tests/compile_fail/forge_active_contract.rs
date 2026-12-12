// C-01: a `Contract<Active>` cannot be built by hand; its fields are private, so the only
// route to Active is `Contract<Draft>::confirm`, which runs the credit check.
use ledgerline::contract::{Active, Contract};
use std::marker::PhantomData;

fn main() {
    let _forged: Contract<Active> = Contract { _state: PhantomData };
}
