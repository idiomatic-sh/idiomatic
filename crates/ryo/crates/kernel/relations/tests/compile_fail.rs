//! External authors cannot grant their own relation catalog membership.
#[test]
fn ui() {
    trybuild::TestCases::new().compile_fail("tests/ui/fail_relation_defined_by_a_language.rs");
}
