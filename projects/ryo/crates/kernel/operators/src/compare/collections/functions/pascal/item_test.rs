//! Original query spelling examples through the destination implementation.
use super::super::interface::{FunctionInput, FunctionResult, FunctionsItem as _};
use crate::compare::service_test::registration::test::ScalarCase;
use crate::compare::types::Function;
use crate::compare::types::FunctionItems;
use crate::compare::types::MadeText;
use instrumentation::recording::Recorder;

#[test]
fn domain_functions_service_test_succeeds() {
    let item = super::factory::new(Recorder::default());
    let mut buffer = MadeText(b"left over".to_vec());
    assert!(matches!(
        item.apply(FunctionInput::Write(
            &["todos".as_bytes().into()],
            &mut buffer
        )),
        Ok(FunctionResult::Written)
    ));
    let single_word = std::str::from_utf8(&buffer.0).expect("valid spelling");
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
    assert!(matches!(
        item.apply(FunctionInput::Write(
            &["todo_lists".as_bytes().into()],
            &mut buffer
        )),
        Ok(FunctionResult::Written)
    ));
    let snake_case = std::str::from_utf8(&buffer.0).expect("valid spelling");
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
    assert!(matches!(
        item.apply(FunctionInput::Write(
            &["TodoLists".as_bytes().into()],
            &mut buffer
        )),
        Ok(FunctionResult::Written)
    ));
    let pascal_case = std::str::from_utf8(&buffer.0).expect("valid spelling");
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
    assert!(matches!(
        item.apply(FunctionInput::Write(&["".as_bytes().into()], &mut buffer)),
        Ok(FunctionResult::Written)
    ));
    let empty = std::str::from_utf8(&buffer.0).expect("valid spelling");
    for source in [
        "crates/ryo/crates/operators/src/domain/functions/service_test.rs",
        "crates/ryo/crates/values/src/domain/functions/service_test.rs",
    ] {
        crate::cases::check(source, "a_case_of_empty_text_is_empty", &"", &empty);
    }
}

#[test]
fn function_contract() {
    let kit = Recorder::default();
    crate::cases::check_function(
        &super::factory::new(kit.clone()),
        &crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &kit), kit.clone()),
        &kit,
        Function::Pascal,
        &ScalarCase::Text {
            operands: &[b"todo_lists"],
            expected: b"TodoLists",
        },
    );
}
