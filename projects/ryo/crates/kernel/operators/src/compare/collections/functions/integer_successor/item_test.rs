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
            "a_whole_number_precedes_its_text_successor",
            "-1",
            "0",
            PredicateOutcome::Holds,
        ),
        (
            "text_integers_beyond_float_precision_have_a_successor",
            "9007199254740992",
            "9007199254740993",
            PredicateOutcome::Holds,
        ),
        (
            "a_float_left_has_no_successor",
            "1.0",
            "2",
            PredicateOutcome::Fails,
        ),
        (
            "a_float_right_is_no_successor",
            "1",
            "2.0",
            PredicateOutcome::Fails,
        ),
        (
            "a_source_language_spelling_has_no_successor",
            "0xff",
            "256",
            PredicateOutcome::Fails,
        ),
        (
            "a_flag_has_no_successor",
            "true",
            "2",
            PredicateOutcome::Fails,
        ),
        ("nan_is_no_successor", "1", "NaN", PredicateOutcome::Fails),
    ] {
        let bound = compare
            .bind(Function::IntegerSuccessor, right.as_bytes().into())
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
        Function::IntegerSuccessor,
        &ScalarCase::Predicate {
            right: b"1_001",
            accepted: &[b"1000"],
            rejected: &[b"1001"],
        },
    );
}
