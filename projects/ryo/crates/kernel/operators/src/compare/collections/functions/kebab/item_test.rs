//! Original query spelling examples through the destination implementation.
#[test]
fn domain_functions_service_test_succeeds() {
    let actual = super::item::make(crate::compare::types::ScalarText("TodoLists"));
    for source in [
        "crates/ryo/crates/operators/src/domain/functions/service_test.rs",
        "crates/ryo/crates/values/src/domain/functions/service_test.rs",
    ] {
        crate::cases::check(
            source,
            "kebab_splits_pascal_case",
            &"todo-lists",
            &actual.as_ref(),
        );
    }
}

#[test]
fn function_contract() {
    crate::cases::check_function(
        &super::item::KebabItem,
        crate::Function::Kebab,
        &crate::cases::ScalarCase::Text {
            operands: &[b"TodoLists"],
            expected: b"todo-lists",
        },
    );
}
