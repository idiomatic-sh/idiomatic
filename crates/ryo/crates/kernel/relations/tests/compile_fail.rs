//! External authors cannot grant their own relation catalog membership.
#[test]
fn rejects_external_relation() {
    trybuild::TestCases::new().compile_fail("tests/ui/fail_relation_defined_by_a_language.rs");
}
