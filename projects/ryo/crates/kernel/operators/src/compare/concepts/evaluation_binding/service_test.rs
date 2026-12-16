//! Check the selected binder and evaluator against independently known literal answers.
use super::interface::EvaluationBindingServicePort;
use crate::compare::concepts::expression_binding::interface::ExpressionBindingServicePort;
use crate::compare::concepts::glob_compiler::interface::GlobCompilerServicePort;
use crate::compare::concepts::glob_matching::interface::GlobMatchingServicePort as _;
use crate::compare::concepts::glob_pattern::types::GlobText;
use crate::compare::concepts::scalar_bindings::interface::ScalarBindingsServicePort;
use crate::compare::concepts::scalar_evaluation::interface::ScalarEvaluationServicePort as _;
use crate::compare::concepts::scalar_selection::interface::ScalarSelectionServicePort as _;
use crate::compare::schema::FileDecision;
use crate::compare::schema::ScalarCell;
use crate::compare::service_test::{Calls, Remap};
use crate::compare::types::{Function, PredicateOutcome, Scalar};
use crate::operands::types::FileDomain;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::test_worker::Context;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextId};
use ryo_table::table::types::CellKind;
use std::collections::BTreeMap;

#[test]
fn active_evaluation_binds_globs_and_uses_the_installed_recorder() {
    let kit = Recorder::default();
    let worker = super::factory::new(
        Remap(Function::StartsWith, Function::EndsWith),
        crate::builder::globs(&kit),
        kit.clone(),
    );
    check(&worker, Function::EndsWith);
    assert_eq!(kit, Calls("operators.compare.bind.ends_with", 3));
    assert_eq!(kit, Calls("operators.compare.bind.starts_with", 0));
    let fresh = Recorder::default();
    check(
        &super::factory::new(
            Remap(Function::StartsWith, Function::StartsWith),
            crate::builder::globs(&fresh),
            fresh.clone(),
        ),
        Function::StartsWith,
    );
    assert_eq!(fresh, Calls("operators.compare.bind.starts_with", 3));
    assert_eq!(fresh, Calls("operators.compare.bind.ends_with", 0));
}
fn check(
    service: &(
         impl EvaluationBindingServicePort
         + ExpressionBindingServicePort
         + GlobCompilerServicePort
         + ScalarBindingsServicePort<Selection = Remap>
         + ObservationServicePort<Kit = Recorder>
     ),
    selected: Function,
) {
    assert_eq!(
        service.selected_functions(),
        &Remap(Function::StartsWith, selected)
    );
    assert_eq!(
        service.selected_functions().select(Function::GlobAny),
        Function::GlobAny
    );
    assert_eq!(
        service.operation_observer(),
        &Calls("operators.compare.bind.glob_any", 0)
    );
    let matching = b"django/input.py".as_slice().into();
    let other = b"other.py".as_slice().into();
    let glob = service
        .glob_compiler()
        .compile_globs([GlobText("django/*")]);
    assert_eq!(
        PredicateOutcome::from((&glob, matching)),
        PredicateOutcome::Holds
    );
    assert_eq!(
        PredicateOutcome::from((&glob, other)),
        PredicateOutcome::Fails
    );
    let bound = service
        .bind_expression(Function::GlobAny, b"django/*".as_slice().into())
        .expect("bound glob");
    assert_eq!(
        service.evaluate_bound(&bound, matching),
        PredicateOutcome::Holds
    );
    assert_eq!(
        service.evaluate_bound(&bound, other),
        PredicateOutcome::Fails
    );
    assert_eq!(
        service
            .bind_expression(Function::StartsWith, matching)
            .map(|value| Function::from(&value)),
        Ok(selected)
    );
    // The installed prefix remapping leaves ordinary regex binding unchanged.
    assert_eq!(
        service
            .bind_expression(Function::Matches, b"^django/".as_slice().into())
            .map(|value| Function::from(&value)),
        Ok(Function::Matches)
    );
    assert_eq!(
        service
            .bind_expression(Function::Concat, other)
            .map(|value| Function::from(&value)),
        Err(OperatorFault::WrongTest)
    );

    let dictionaries = ryo_symbols::factory::new(Off);
    let mut dictionary = dictionaries.layer(&FrozenDictionary::default());
    let prefix = dictionaries.intern(&mut dictionary, b"django/".as_slice().into());
    let suffix = dictionaries.intern(&mut dictionary, b".py".as_slice().into());
    let (pass, reject) = file_predicates(selected, prefix, suffix);
    let mut words = Context {
        dictionaries,
        dictionary,
        rendered: BTreeMap::new(),
        bytes: Vec::new(),
    };
    let value = Scalar::Value(CellKind::Number, 7.into());
    assert_eq!(
        service
            .evaluation(&mut words)
            .evaluate_file(&value, 1.into()),
        Ok(ScalarCell(CellKind::Number, 7.into()))
    );
    let mut evaluator = service.evaluation(&mut words);
    assert_eq!(
        evaluator.file_rejection(&pass, 1.into(), FileDomain::SingleFileClean),
        FileDecision::Proceed
    );
    assert_eq!(
        evaluator.file_rejection(&reject, 1.into(), FileDomain::SingleFileClean),
        FileDecision::Rejected(&reject)
    );
    drop(evaluator);
    let invalid = Scalar::Call(Function::StartsWith, vec![]);
    assert_eq!(
        service
            .evaluation(&mut words)
            .evaluate_file(&invalid, 1.into()),
        Err(OperatorFault::WrongBinding)
    );
    assert_eq!(
        service.operation_observer(),
        &Calls("operators.compare.bind.glob_any", 1)
    );
}

/// The active path is django/input.py. Each spelling fits only one end.
fn file_predicates(selected: Function, prefix: TextId, suffix: TextId) -> (Scalar, Scalar) {
    let predicate = |word: TextId| {
        Scalar::Call(
            Function::StartsWith,
            vec![
                Scalar::Column(0.into(), 0.into(), CellKind::File),
                Scalar::Value(CellKind::Symbol, u64::from(u32::from(word)).into()),
            ],
        )
    };
    if selected == Function::EndsWith {
        (predicate(suffix), predicate(prefix))
    } else {
        (predicate(prefix), predicate(suffix))
    }
}
