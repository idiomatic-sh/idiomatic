//! Original query spelling examples through the destination implementation.
#[test]
fn domain_functions_service_test_succeeds() {
    let item = super::factory::new(instrumentation::recording::Recorder::default());
    let mut buffer = crate::compare::types::MadeText(b"left over".to_vec());
    let actual = crate::cases::render_spelling(&item, &["todo_lists"], &mut buffer);
    for source in [
        "crates/ryo/crates/operators/src/domain/functions/service_test.rs",
        "crates/ryo/crates/values/src/domain/functions/service_test.rs",
    ] {
        crate::cases::check(source, "camel_lowers_the_first_word", &"todoLists", &actual);
    }
}

#[test]
fn function_contract() {
    let kit = instrumentation::recording::Recorder::default();
    crate::cases::check_function(
        &super::factory::new(kit.clone()),
        &kit,
        crate::Function::Camel,
        &crate::cases::ScalarCase::Text {
            operands: &[b"todo_lists"],
            expected: b"todoLists",
        },
    );
}
