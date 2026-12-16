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
            &["Todos".as_bytes().into(), "Service".as_bytes().into()],
            &mut buffer
        )),
        Ok(FunctionResult::Written)
    ));
    let joined = std::str::from_utf8(&buffer.0).expect("valid spelling");
    for source in [
        "crates/ryo/crates/operators/src/domain/functions/service_test.rs",
        "crates/ryo/crates/values/src/domain/functions/service_test.rs",
    ] {
        crate::cases::check(
            source,
            "concat_writes_its_arguments_one_after_the_other",
            &"TodosService",
            &joined,
        );
    }
    assert!(matches!(
        item.apply(FunctionInput::Write(
            &[
                "Todos".as_bytes().into(),
                "".as_bytes().into(),
                "Service".as_bytes().into()
            ],
            &mut buffer
        )),
        Ok(FunctionResult::Written)
    ));
    let with_empty = std::str::from_utf8(&buffer.0).expect("valid spelling");
    for source in [
        "crates/ryo/crates/operators/src/domain/functions/service_test.rs",
        "crates/ryo/crates/values/src/domain/functions/service_test.rs",
    ] {
        crate::cases::check(
            source,
            "concat_writes_an_empty_argument_as_nothing",
            &"TodosService",
            &with_empty,
        );
    }
}

#[test]
fn function_contract() {
    let kit = Recorder::default();
    crate::cases::check_function(
        &super::factory::new(kit.clone()),
        &crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &kit), kit.clone()),
        &kit,
        Function::Concat,
        &ScalarCase::Text {
            operands: &[b"left", b"-", b"right"],
            expected: b"left-right",
        },
    );
}
