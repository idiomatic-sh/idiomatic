//! Historical scalar inputs retained against the selected build-139 executor.
use crate::compare::service as compare;
use crate::compare::service_test::registration::test::ScalarCase;
use crate::{
    compare::interface::CompareServicePort as _, compare::types::Function,
    compare::types::FunctionItems, compare::types::PredicateOutcome,
};
use instrumentation::Off;
use instrumentation::recording::Recorder;

#[test]
fn matching_fixtures_contract_rows() {
    let compare =
        crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &Off), Off);
    for (label, left, right, expected) in [
        (
            "regex_directive",
            " NOQA: E722, F401",
            "(?i)^ *noqa: *E722(?:[, ]|$)",
            PredicateOutcome::Holds,
        ),
        (
            "regex_code_prefix_is_not_code",
            "noqa: E7220",
            "(?i)^ *noqa: *E722(?:[, ]|$)",
            PredicateOutcome::Fails,
        ),
        ("unicode_regex", "é", "^.$", PredicateOutcome::Holds),
        ("empty_regex", "", "^$", PredicateOutcome::Holds),
    ] {
        let bound = compare
            .bind(Function::Matches, right.as_bytes().into())
            .expect("captured literal binds");
        let actual = compare::holds(&bound, left.as_bytes().into());
        crate::cases::check(
            "crates/ryo/crates/matching/src/inbound/use_cases/matching/fixtures/contract.rs",
            label,
            &expected,
            &actual,
        );
    }
}
#[test]
fn matching_use_case_test_rows() {
    let compare =
        crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &Off), Off);
    let bound = compare
        .bind(Function::Matches, b"^ok$".as_slice().into())
        .expect("valid regex");
    crate::cases::check(
        "crates/ryo/crates/matching/src/inbound/use_cases/matching/use_case_test.rs",
        "regex_match",
        &PredicateOutcome::Holds,
        &compare::holds(&bound, b"ok".as_slice().into()),
    );
}
#[test]
fn regex_refuses() {
    let service =
        crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &Off), Off);
    let actual = matches!(
        service.bind(Function::Matches, "[".as_bytes().into()),
        Err(crate::operator_catalog::errors::OperatorFault::InvalidPattern(_))
    );
    crate::cases::check(
        "crates/ryo/crates/matching/src/inbound/use_cases/matching/fixtures/contract.rs",
        "regex_refuses",
        &true,
        &actual,
    );
}
#[test]
fn regex_refusal() {
    let service =
        crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &Off), Off);
    let actual = matches!(
        service.bind(Function::Matches, "[".as_bytes().into()),
        Err(crate::operator_catalog::errors::OperatorFault::InvalidPattern(_))
    );
    crate::cases::check(
        "crates/ryo/crates/matching/src/inbound/use_cases/matching/use_case_test.rs",
        "regex_refusal",
        &true,
        &actual,
    );
}

#[test]
fn function_contract() {
    let kit = Recorder::default();
    crate::cases::check_function(
        &super::factory::new(kit.clone()),
        &crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &kit), kit.clone()),
        &kit,
        Function::Matches,
        &ScalarCase::Predicate {
            right: b"^a[0-9]+$",
            accepted: &[b"a17"],
            rejected: &[b"xa17"],
        },
    );
}
