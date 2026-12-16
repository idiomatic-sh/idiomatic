//! Check the selected binder and evaluator against independently known literal answers.
use super::interface::EvaluationBindingServicePort;
use crate::compare::concepts::expression_binding::interface::ExpressionBindingServicePort;
use crate::compare::concepts::glob_compiler::interface::GlobCompilerServicePort;
use crate::compare::concepts::glob_matching::interface::GlobMatchingServicePort as _;
use crate::compare::concepts::glob_pattern::types::GlobText;
use crate::compare::concepts::scalar_bindings::interface::ScalarBindingsServicePort;
use crate::compare::concepts::scalar_evaluation::interface::ScalarEvaluationServicePort as _;
use crate::compare::concepts::scalar_selection::interface::ScalarSelectionServicePort as _;
use crate::compare::schema::ScalarCell;
use crate::compare::service_test::{Calls, Remap};
use crate::compare::types::{Function, PredicateOutcome, Scalar};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::test_worker::Context;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::types::CellKind;
use std::collections::BTreeMap;

#[test]
fn active_evaluation_binds_globs_and_uses_the_installed_recorder() {
    let kit = Recorder::default();
    let worker = super::factory::new(
        Remap(Function::StartsWith, Function::EndsWith),
        crate::builder::globs(&kit),
        kit,
    );
    check(&worker);
}
fn check(
    service: &(
         impl EvaluationBindingServicePort
         + ExpressionBindingServicePort
         + GlobCompilerServicePort
         + ScalarBindingsServicePort<Selection = Remap>
         + ObservationServicePort<Kit = Recorder>
     ),
) {
    assert_eq!(
        service.selected_functions(),
        &Remap(Function::StartsWith, Function::EndsWith)
    );
    assert_eq!(
        service.selected_functions().select(Function::GlobAny),
        Function::GlobAny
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
        Ok(Function::EndsWith)
    );
    assert_eq!(
        service
            .bind_expression(Function::Concat, other)
            .map(|value| Function::from(&value)),
        Err(OperatorFault::WrongTest)
    );

    let dictionaries = ryo_symbols::factory::new(Off);
    let dictionary = dictionaries.layer(&FrozenDictionary::default());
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
    assert_eq!(
        service.operation_observer(),
        &Calls("operators.compare.bind.ends_with", 1)
    );
}
