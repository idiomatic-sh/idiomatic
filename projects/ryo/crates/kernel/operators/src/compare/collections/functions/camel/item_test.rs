//! Original query spelling examples through the destination implementation.
#[test]
fn domain_functions_service_test_succeeds() {
    let actual = super::item::make(crate::compare::types::ScalarText("todo_lists"));
    for source in [
        "crates/ryo/crates/operators/src/domain/functions/service_test.rs",
        "crates/ryo/crates/values/src/domain/functions/service_test.rs",
    ] {
        crate::cases::check(
            source,
            "camel_lowers_the_first_word",
            &"todoLists",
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
        crate::Function::Camel,
        &crate::cases::ScalarCase::Text {
            operands: &[b"todo_lists"],
            expected: b"todoLists",
        },
    );
}
