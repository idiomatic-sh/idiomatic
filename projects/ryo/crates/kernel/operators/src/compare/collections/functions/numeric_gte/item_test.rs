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
fn domain_comparing_collections_comparisons_numeric_item_test_rows() {
    let compare =
        crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &Off), Off);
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
            .bind(Function::NumericGreaterOrEqual, right.as_bytes().into())
            .expect("captured literal binds");
        let actual = compare::holds(&bound, left.as_bytes().into());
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
        Function::NumericGreaterOrEqual,
        &ScalarCase::Predicate {
            right: b"1_000",
            accepted: &[b"1000", b"1001"],
            rejected: &[b"999"],
        },
    );
}
