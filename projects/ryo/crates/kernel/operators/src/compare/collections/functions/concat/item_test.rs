//! Original query spelling examples through the destination implementation.
#[test]
fn domain_functions_service_test_succeeds() {
    let mut buffer = crate::compare::types::MadeText(b"left over".to_vec());
    super::item::make(
        ["Todos", "Service"]
            .into_iter()
            .map(|text| text.as_bytes().into()),
        &mut buffer,
    );
    let joined = std::str::from_utf8(&buffer.0).unwrap();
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
    super::item::make(
        ["Todos", "", "Service"]
            .into_iter()
            .map(|text| text.as_bytes().into()),
        &mut buffer,
    );
    let with_empty = std::str::from_utf8(&buffer.0).unwrap();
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
    let kit = instrumentation::recording::Recorder::default();
    crate::cases::check_function(
        &super::factory::new(kit.clone()),
        &kit,
        crate::Function::Concat,
        &crate::cases::ScalarCase::Text {
            operands: &[b"left", b"-", b"right"],
            expected: b"left-right",
        },
    );
}
