//! Original query spelling examples through the destination implementation.
#[test]
fn domain_functions_service_test_succeeds() {
    let from_pascal = super::item::make(crate::compare::types::ScalarText("TodoLists"));
    for source in [
        "crates/ryo/crates/operators/src/domain/functions/service_test.rs",
        "crates/ryo/crates/values/src/domain/functions/service_test.rs",
    ] {
        crate::cases::check(
            source,
            "snake_splits_pascal_case",
            &"todo_lists",
            &from_pascal.as_ref(),
        );
    }
    let from_kebab = super::item::make(crate::compare::types::ScalarText("todo-lists"));
    for source in [
        "crates/ryo/crates/operators/src/domain/functions/service_test.rs",
        "crates/ryo/crates/values/src/domain/functions/service_test.rs",
    ] {
        crate::cases::check(
            source,
            "snake_splits_kebab_case",
            &"todo_lists",
            &from_kebab.as_ref(),
        );
    }
}

#[test]
fn function_contract() {
    let kit = instrumentation::recording::Recorder::default();
    crate::cases::check_function(
        &super::factory::new(kit.clone()),
        &kit,
        crate::Function::Snake,
        &crate::cases::ScalarCase::Text {
            operands: &[b"TodoLists"],
            expected: b"todo_lists",
        },
    );
}
