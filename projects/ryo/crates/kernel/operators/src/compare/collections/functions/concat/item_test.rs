//! Original query spelling examples through the destination implementation.
#[test]
fn domain_functions_service_test_succeeds() {
    let item = super::factory::new(instrumentation::recording::Recorder::default());
    let mut buffer = crate::compare::types::MadeText(b"left over".to_vec());
    let joined = crate::cases::render_spelling(&item, &["Todos", "Service"], &mut buffer);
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
    let with_empty = crate::cases::render_spelling(&item, &["Todos", "", "Service"], &mut buffer);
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
