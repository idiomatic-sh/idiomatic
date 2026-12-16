//! Historical scalar inputs retained against the selected build-139 executor.
use super::super::interface::{FunctionInput, FunctionsItem as _};
use crate::compare::service as compare;
use crate::compare::service_test::registration::test::ScalarCase;
use crate::compare::types::MadeText;
use crate::{
    compare::interface::CompareServicePort as _, compare::types::Function,
    compare::types::FunctionItems, compare::types::PredicateOutcome,
};
use instrumentation::Off;
use instrumentation::recording::Recorder;

#[test]
fn domain_comparing_collections_comparisons_float_text_item_test_rows() {
    let compare =
        crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &Off), Off);
    for (label, left, right, expected) in [
        (
            "numbers_written_as_text_compare_as_numbers",
            "10.5",
            "9",
            PredicateOutcome::Holds,
        ),
        (
            "text_that_is_not_a_number_never_holds",
            "ten",
            "9",
            PredicateOutcome::Fails,
        ),
    ] {
        let bound = compare
            .bind(Function::FloatTextGreaterOrEqual, right.as_bytes().into())
            .expect("captured literal binds");
        let actual = compare::holds(&bound, left.as_bytes().into());
        crate::cases::check(
            "crates/ryo/crates/operators/src/domain/comparing/collections/comparisons/float_text/item_test.rs",
            label,
            &expected,
            &actual,
        );
    }
}

#[test]
fn function_contract() {
    let kit = Recorder::default();
    let item = super::factory::new(kit.clone());
    let mut output = MadeText(b"unchanged".to_vec());
    assert!(matches!(
        item.apply(FunctionInput::Write(&[], &mut output)),
        Err(crate::operator_catalog::errors::OperatorFault::WrongBinding)
    ));
    assert_eq!(output.0, b"unchanged");
    crate::cases::check_function(
        &item,
        &crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &kit), kit.clone()),
        &kit,
        Function::FloatTextGreaterOrEqual,
        &ScalarCase::Predicate {
            right: b" 2.5 ",
            accepted: &[b" 2.5 ", b"3"],
            rejected: &[b"2", b"inf"],
        },
    );
}
