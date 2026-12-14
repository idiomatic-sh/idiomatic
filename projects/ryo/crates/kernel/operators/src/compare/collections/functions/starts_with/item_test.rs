//! Historical scalar inputs retained against the selected build-139 executor.
use crate::compare::service::{CompareService, holds};
use crate::{Compare as _, Function, PredicateOutcome};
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
    let kit = instrumentation::recording::Recorder::default();
    crate::cases::check_function(
        &super::factory::new(kit.clone()),
        &kit,
        Function::StartsWith,
        &crate::cases::ScalarCase::Predicate {
            right: b"arc",
            accepted: &[b"arcx"],
            rejected: &[b"xarc"],
        },
    );
}
