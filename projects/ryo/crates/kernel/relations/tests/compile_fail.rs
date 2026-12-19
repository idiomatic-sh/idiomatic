//! External authors cannot grant catalog membership or depend on value representations.
use ::trybuild::TestCases;
#[test]
fn ui() {
    TestCases::new().compile_fail("tests/ui/fail_*.rs");
}
