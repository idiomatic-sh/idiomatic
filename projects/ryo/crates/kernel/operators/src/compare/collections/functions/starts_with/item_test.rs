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
fn domain_comparing_collections_comparisons_affix_item_test_rows() {
    let compare =
        crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &Off), Off);
    for (label, left, right, expected) in [
        (
            "a_text_starts_with_its_prefix",
            "TodosService",
            "Todos",
            PredicateOutcome::Holds,
        ),
        (
            "a_text_does_not_start_with_another_text",
            "TodosService",
            "Service",
            PredicateOutcome::Fails,
        ),
    ] {
        let bound = compare
            .bind(Function::StartsWith, right.as_bytes().into())
            .expect("captured literal binds");
        let actual = compare::holds(&bound, left.as_bytes().into());
        crate::cases::check(
            "crates/ryo/crates/operators/src/domain/comparing/collections/comparisons/affix/item_test.rs",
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
        Function::StartsWith,
        &ScalarCase::Predicate {
            right: b"arc",
            accepted: &[b"arcx"],
            rejected: &[b"xarc"],
        },
    );
}
