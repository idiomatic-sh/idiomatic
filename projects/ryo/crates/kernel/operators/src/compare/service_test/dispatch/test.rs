//! Exercise each selected function through the public comparison worker.
use super::super::GlobChoice;
use crate::compare::collections::functions::interface::{
    FunctionInput, FunctionKind, FunctionResult, PredicateInput,
};
use crate::compare::concepts::expression_binding::interface::ExpressionBindingServicePort;
use crate::compare::concepts::glob_compiler::interface::GlobCompilerServicePort;
use crate::compare::concepts::glob_matching::interface::GlobMatchingServicePort as _;
use crate::compare::concepts::glob_pattern::types::GlobText;
use crate::compare::concepts::scalar_dispatch::interface::ScalarDispatchServicePort;
use crate::compare::interface::CompareServicePort;
use crate::compare::types::{Function, MadeText, PredicateOutcome};
use crate::operator_catalog::errors::OperatorFault;
use PredicateOutcome::{Fails, Holds};
use instrumentation::Off;
use std::cell::Cell;

impl From<&FunctionResult> for FunctionKind {
    fn from(result: &FunctionResult) -> Self {
        match result {
            FunctionResult::Bound(_) => Self::Predicate,
            FunctionResult::Written => Self::MakeText,
        }
    }
}

#[test]
fn the_selected_dispatcher_binds_patterns_and_rejects_a_changed_calling_convention() {
    let choice = Cell::new(Function::GlobAny);
    check(
        &super::super::super::factory::new(
            crate::run_factory::evaluation(GlobChoice(&choice), &Off),
            Off,
        ),
        &choice,
    );
}

fn check(
    service: &(
         impl ScalarDispatchServicePort
         + GlobCompilerServicePort
         + ExpressionBindingServicePort
         + CompareServicePort
     ),
    choice: &Cell<Function>,
) {
    let inputs = [b"alpha".as_slice().into(), b"a*".as_slice().into()];
    let patterns = &["a*".to_owned().into(), "b*".to_owned().into()][..];
    let list = &service.bind_globs(patterns).expect("two alternatives");
    assert_eq!(
        service.write(Function::GlobAny, &inputs),
        Err(OperatorFault::WrongBinding)
    );
    assert_eq!(
        service.write(Function::Concat, &inputs),
        Ok(MadeText(b"alphaa*".to_vec()))
    );
    let beta = b"beta".as_slice().into();
    let alpha_only = service.glob_compiler().compile_globs([GlobText("a*")]);
    let beta_only = service.glob_compiler().compile_globs([GlobText("b*")]);
    assert_eq!(
        (
            PredicateOutcome::from((&alpha_only, inputs[0])),
            PredicateOutcome::from((&alpha_only, beta))
        ),
        (Holds, Fails)
    );
    assert_eq!(
        (
            PredicateOutcome::from((&beta_only, inputs[0])),
            PredicateOutcome::from((&beta_only, beta))
        ),
        (Fails, Holds)
    );
    assert_eq!(
        service.scalar_function(Function::GlobAny),
        Ok(Function::GlobAny)
    );
    assert_eq!(
        service.scalar_function(Function::Concat),
        Ok(Function::Concat)
    );
    let literal = PredicateInput::Single(inputs[1]);
    assert_eq!(
        service
            .apply(Function::StartsWith, FunctionInput::Bind(literal))
            .map(|result| FunctionKind::from(&result)),
        Ok(FunctionKind::Predicate)
    );
    let wrong = PredicateInput::Single(inputs[1]);
    assert_eq!(
        service
            .apply(Function::Concat, FunctionInput::Bind(wrong))
            .map(|result| FunctionKind::from(&result)),
        Err(OperatorFault::WrongTest)
    );
    let alternatives = PredicateInput::Alternatives(patterns);
    assert_eq!(
        service
            .prepare_predicate(Function::GlobAny, alternatives)
            .map(|value| Function::from(&value)),
        Ok(Function::GlobAny)
    );
    assert_eq!(
        service
            .prepare_predicate(Function::StartsWith, PredicateInput::Alternatives(patterns))
            .map(|value| Function::from(&value)),
        Err(OperatorFault::WrongBinding)
    );
    assert_eq!(
        service
            .bind_literal(Function::EndsWith, inputs[0])
            .map(|value| Function::from(&value)),
        Ok(Function::EndsWith)
    );
    assert_eq!(
        service
            .bind_literal(Function::Concat, inputs[0])
            .map(|value| Function::from(&value)),
        Err(OperatorFault::WrongTest)
    );
    assert_eq!(
        service
            .bind_expression(Function::Matches, inputs[0])
            .map(|value| Function::from(&value)),
        Ok(Function::Matches)
    );
    assert_eq!(
        service
            .bind_expression(Function::Concat, inputs[0])
            .map(|value| Function::from(&value)),
        Err(OperatorFault::WrongTest)
    );
    assert_eq!(
        service.evaluate_bound(list, b"beta".as_slice().into()),
        Holds
    );
    assert_eq!(
        service.evaluate_bound(list, b"delta".as_slice().into()),
        Fails
    );
    choice.set(Function::StartsWith);
    assert_eq!(
        service.scalar_function(Function::GlobAny),
        Err(OperatorFault::WrongBinding)
    );
}

#[test]
fn rejected_calls_preserve_the_output_buffer_for_the_next_writer() {
    check_writer(&super::super::super::factory::new(
        crate::run_factory::native_evaluation(&Off),
        Off,
    ));
}

fn check_writer(service: &(impl ScalarDispatchServicePort + GlobCompilerServicePort)) {
    let inputs = [b"alpha".as_slice().into(), b"a*".as_slice().into()];
    let mut output = MadeText(b"stale".to_vec());
    assert_eq!(
        service
            .apply(Function::Concat, FunctionInput::Write(&inputs, &mut output))
            .map(|result| FunctionKind::from(&result)),
        Ok(FunctionKind::MakeText)
    );
    assert_eq!(output.0, b"alphaa*");
    assert_eq!(
        service
            .apply(
                Function::GlobAny,
                FunctionInput::Write(&inputs, &mut output)
            )
            .map(|result| FunctionKind::from(&result)),
        Err(OperatorFault::WrongBinding)
    );
    assert_eq!(output.0, b"alphaa*");
    assert_eq!(
        service
            .apply(Function::Lower, FunctionInput::Write(&inputs, &mut output))
            .map(|result| FunctionKind::from(&result)),
        Err(OperatorFault::WrongBinding)
    );
    assert_eq!(output.0, b"alphaa*");
    let valid = [b"NEW".as_slice().into()];
    assert_eq!(
        service
            .apply(Function::Lower, FunctionInput::Write(&valid, &mut output))
            .map(|result| FunctionKind::from(&result)),
        Ok(FunctionKind::MakeText)
    );
    assert_eq!(output.0, b"new");
}
