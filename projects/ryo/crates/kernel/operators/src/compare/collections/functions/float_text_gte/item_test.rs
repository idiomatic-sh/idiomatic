//! Historical scalar inputs retained against the selected build-139 executor.
use crate::compare::service::{CompareService, holds};
use crate::{CompareServicePort as _, PredicateOutcome};
use instrumentation::Off;

#[test]
fn domain_comparing_collections_comparisons_float_text_item_test_rows() {
    let compare = CompareService::new(crate::FunctionItems::all(), Off);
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
            .bind(
                crate::Function::FloatTextGreaterOrEqual,
                right.as_bytes().into(),
            )
            .expect("captured literal binds");
        let actual = holds(&bound, left.as_bytes().into());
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
    use super::super::interface::{FunctionInput, FunctionsItem as _};
    let kit = instrumentation::recording::Recorder::default();
    let item = super::factory::new(kit.clone());
    let mut output = crate::compare::types::MadeText(b"unchanged".to_vec());
    assert!(matches!(
        item.apply(FunctionInput::Write(&[], &mut output)),
        Err(crate::operator_catalog::errors::OperatorFault::WrongBinding)
    ));
    assert_eq!(output.0, b"unchanged");
    crate::cases::check_function(
        &item,
        &kit,
        crate::Function::FloatTextGreaterOrEqual,
        &crate::cases::ScalarCase::Predicate {
            right: b" 2.5 ",
            accepted: &[b" 2.5 ", b"3"],
            rejected: &[b"2", b"inf"],
        },
    );
}
