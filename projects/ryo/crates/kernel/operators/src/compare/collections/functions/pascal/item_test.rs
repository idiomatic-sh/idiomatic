//! Original query spelling examples through the destination implementation.
#[test]
fn domain_functions_service_test_succeeds() {
    let single_word = super::item::make(crate::compare::types::ScalarText("todos"));
    for source in [
        "crates/ryo/crates/operators/src/domain/functions/service_test.rs",
        "crates/ryo/crates/values/src/domain/functions/service_test.rs",
    ] {
        crate::cases::check(
            source,
            "pascal_capitalises_one_word",
            &"Todos",
            &single_word.as_ref(),
        );
    }
    let snake_case = super::item::make(crate::compare::types::ScalarText("todo_lists"));
    for source in [
        "crates/ryo/crates/operators/src/domain/functions/service_test.rs",
        "crates/ryo/crates/values/src/domain/functions/service_test.rs",
    ] {
        crate::cases::check(
            source,
            "pascal_joins_the_words_of_snake_case",
            &"TodoLists",
            &snake_case.as_ref(),
        );
    }
    let pascal_case = super::item::make(crate::compare::types::ScalarText("TodoLists"));
    for source in [
        "crates/ryo/crates/operators/src/domain/functions/service_test.rs",
        "crates/ryo/crates/values/src/domain/functions/service_test.rs",
    ] {
        crate::cases::check(
            source,
            "pascal_keeps_pascal_case",
            &"TodoLists",
            &pascal_case.as_ref(),
        );
    }
    let empty = super::item::make(crate::compare::types::ScalarText(""));
    for source in [
        "crates/ryo/crates/operators/src/domain/functions/service_test.rs",
        "crates/ryo/crates/values/src/domain/functions/service_test.rs",
    ] {
        crate::cases::check(
            source,
            "a_case_of_empty_text_is_empty",
            &"",
            &empty.as_ref(),
        );
    }
}

#[test]
fn function_contract() {
    let kit = instrumentation::recording::Recorder::default();
    crate::cases::check_function(
        &super::factory::new(kit.clone()),
        &kit,
        crate::Function::Pascal,
        &crate::cases::ScalarCase::Text {
            operands: &[b"todo_lists"],
            expected: b"TodoLists",
        },
    );
}
