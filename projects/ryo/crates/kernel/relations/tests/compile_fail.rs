//! External authors cannot grant catalog membership or depend on value representations.
#[test]
fn ui() {
    trybuild::TestCases::new().compile_fail("tests/ui/fail_*.rs");
}
