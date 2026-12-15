//! Historical scalar inputs retained against the selected build-139 executor.
use crate::compare::service::{CompareService, holds};
use crate::{CompareServicePort as _, Function, PredicateOutcome};
use instrumentation::Off;

#[test]
fn domain_comparing_collections_comparisons_affix_item_test_rows() {
    let compare = CompareService::new(crate::FunctionItems::all(), Off);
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
        let actual = holds(&bound, left.as_bytes().into());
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
        Function::StartsWith,
        &crate::cases::ScalarCase::Predicate {
            right: b"arc",
            accepted: &[b"arcx"],
            rejected: &[b"xarc"],
        },
    );
}
