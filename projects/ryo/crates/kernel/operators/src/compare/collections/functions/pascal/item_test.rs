//! Original query spelling examples through the destination implementation.
#[test]
fn domain_functions_service_test_succeeds() {
    let item = super::factory::new(instrumentation::recording::Recorder::default());
    let mut buffer = crate::compare::types::MadeText(b"left over".to_vec());
    let single_word = crate::cases::render_spelling(&item, &["todos"], &mut buffer);
    for source in [
        "crates/ryo/crates/operators/src/domain/functions/service_test.rs",
        "crates/ryo/crates/values/src/domain/functions/service_test.rs",
    ] {
        crate::cases::check(
            source,
            "pascal_capitalises_one_word",
            &"Todos",
            &single_word,
        );
    }
    let snake_case = crate::cases::render_spelling(&item, &["todo_lists"], &mut buffer);
    for source in [
        "crates/ryo/crates/operators/src/domain/functions/service_test.rs",
        "crates/ryo/crates/values/src/domain/functions/service_test.rs",
    ] {
        crate::cases::check(
            source,
            "pascal_joins_the_words_of_snake_case",
            &"TodoLists",
            &snake_case,
        );
    }
    let pascal_case = crate::cases::render_spelling(&item, &["TodoLists"], &mut buffer);
    for source in [
        "crates/ryo/crates/operators/src/domain/functions/service_test.rs",
        "crates/ryo/crates/values/src/domain/functions/service_test.rs",
    ] {
        crate::cases::check(
            source,
            "pascal_keeps_pascal_case",
            &"TodoLists",
            &pascal_case,
        );
    }
    let empty = crate::cases::render_spelling(&item, &[""], &mut buffer);
    for source in [
        "crates/ryo/crates/operators/src/domain/functions/service_test.rs",
        "crates/ryo/crates/values/src/domain/functions/service_test.rs",
    ] {
        crate::cases::check(source, "a_case_of_empty_text_is_empty", &"", &empty);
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
