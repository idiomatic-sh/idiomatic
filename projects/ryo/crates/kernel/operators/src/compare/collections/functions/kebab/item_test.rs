//! Original query spelling examples through the destination implementation.
use super::super::interface::{FunctionInput, FunctionResult, FunctionsItem as _};

#[test]
fn domain_functions_service_test_succeeds() {
    let item = super::factory::new(instrumentation::recording::Recorder::default());
    let mut buffer = crate::compare::types::MadeText(b"left over".to_vec());
    assert!(matches!(
        item.apply(FunctionInput::Write(
            &["TodoLists".as_bytes().into()],
            &mut buffer
        )),
        Ok(FunctionResult::Written)
    ));
    let actual = std::str::from_utf8(&buffer.0).expect("valid spelling");
    for source in [
        "crates/ryo/crates/operators/src/domain/functions/service_test.rs",
        "crates/ryo/crates/values/src/domain/functions/service_test.rs",
    ] {
        crate::cases::check(source, "kebab_splits_pascal_case", &"todo-lists", &actual);
    }
}

#[test]
fn function_contract() {
    let kit = instrumentation::recording::Recorder::default();
    crate::cases::check_function(
        &super::factory::new(kit.clone()),
        &kit,
        crate::Function::Kebab,
        &crate::cases::ScalarCase::Text {
            operands: &[b"TodoLists"],
            expected: b"todo-lists",
        },
    );
}
