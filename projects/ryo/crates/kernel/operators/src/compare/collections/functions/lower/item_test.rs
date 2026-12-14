//! Original query spelling examples through the destination implementation.
#[test]
fn domain_functions_service_test_succeeds() {
    let actual = super::item::make(crate::compare::types::ScalarText("Ä.B_C"));
    for source in [
        "crates/ryo/crates/operators/src/domain/functions/service_test.rs",
        "crates/ryo/crates/values/src/domain/functions/service_test.rs",
    ] {
        crate::cases::check(
            source,
            "lower_preserves_separators_and_folds_unicode_case",
            &"ä.b_c",
            &actual.as_ref(),
        );
    }
}

#[test]
fn function_contract() {
    let kit = instrumentation::recording::Recorder::default();
    crate::cases::check_function(
        &super::factory::new(kit.clone()),
        &kit,
        crate::Function::Lower,
        &crate::cases::ScalarCase::Text {
            operands: &[b"Todo_LISTS"],
            expected: b"todo_lists",
        },
    );
}
