//! Proves the "won't compile" controls: each file in tests/compile_fail must fail to build.
#[test]
fn headline_controls_are_enforced_by_the_compiler() {
    let t = trybuild::TestCases::new();
    t.compile_fail("tests/compile_fail/*.rs");
}
