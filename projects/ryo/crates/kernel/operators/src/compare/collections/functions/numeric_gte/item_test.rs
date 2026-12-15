//! Historical scalar inputs retained against the selected build-139 executor.
use crate::compare::service::{CompareService, holds};
use crate::{CompareServicePort as _, PredicateOutcome};
use instrumentation::Off;

#[test]
fn domain_comparing_collections_comparisons_numeric_item_test_rows() {
    let compare = CompareService::new(crate::FunctionItems::all(), Off);
    for (label, left, right, expected) in [
        (
            "text_of_a_large_integer_holds_against_the_same_whole_number",
            "9007199254740993",
            "9007199254740993",
            PredicateOutcome::Holds,
        ),
        (
            "a_whole_number_below_the_text_integer_fails",
            "9007199254740992",
            "9007199254740993",
            PredicateOutcome::Holds,
        ),
        (
            "infinity_is_at_least_a_finite_float",
            "inf",
            "1.0",
            PredicateOutcome::Holds,
        ),
        (
            "nan_is_not_at_least_nan",
            "NaN",
            "NaN",
            PredicateOutcome::Fails,
        ),
        (
            "a_source_language_spelling_fails",
            "0xff",
            "0",
            PredicateOutcome::Fails,
        ),
        ("a_flag_fails", "true", "1", PredicateOutcome::Fails),
        (
            "the_numeric_family_accepts_infinity_against_a_finite_float",
            "inf",
            "1.0",
            PredicateOutcome::Holds,
        ),
    ] {
        let bound = compare
            .bind(
                crate::Function::NumericGreaterOrEqual,
                right.as_bytes().into(),
            )
            .expect("captured literal binds");
        let actual = holds(&bound, left.as_bytes().into());
        crate::cases::check(
            "crates/ryo/crates/operators/src/domain/comparing/collections/comparisons/numeric/item_test.rs",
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
        crate::Function::NumericGreaterOrEqual,
        &crate::cases::ScalarCase::Predicate {
            right: b"1_000",
            accepted: &[b"1000", b"1001"],
            rejected: &[b"999"],
        },
    );
}
