//! Original query spelling examples through the destination implementation.
#[test]
fn domain_functions_service_test_succeeds() {
    let item = super::factory::new(instrumentation::recording::Recorder::default());
    let mut buffer = crate::compare::types::MadeText(b"left over".to_vec());
    let actual = crate::cases::render_spelling(&item, &["Ä.B_C"], &mut buffer);
    for source in [
        "crates/ryo/crates/operators/src/domain/functions/service_test.rs",
        "crates/ryo/crates/values/src/domain/functions/service_test.rs",
    ] {
        crate::cases::check(
            source,
            "lower_preserves_separators_and_folds_unicode_case",
            &"ä.b_c",
            &actual,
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
