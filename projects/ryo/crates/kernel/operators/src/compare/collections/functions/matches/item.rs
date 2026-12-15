//! The matches comparison.
use super::super::interface::{FunctionInput, FunctionResult, FunctionsItem, PredicateInput};
use crate::compare::types::{BoundComparison, BoundPredicate, Function, ScalarText};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::errors::{InvalidPatternFault, OperatorFault};
use instrumentation::Instruments as _;
use regex::bytes::Regex;

/// Compile a byte regex once, retaining the authored expression and compiler reason on refusal.
fn bind(pattern: ScalarText<'_>) -> Result<Regex, OperatorFault> {
    Regex::new(pattern.0).map_err(|error| {
        OperatorFault::InvalidPattern(Box::new(InvalidPatternFault {
            pattern: pattern.0.to_owned().into(),
            reason: error.to_string().into(),
        }))
    })
}

/// The scalar implementation registered for this function.
pub(super) struct MatchesItem<Owner>(pub(super) Owner);
impl<Owner: ObservationServicePort> FunctionsItem for MatchesItem<Owner> {
    const NAME: Function = Function::Matches;
    fn apply(&self, input: FunctionInput<'_>) -> Result<FunctionResult, OperatorFault> {
        let FunctionInput::Bind(PredicateInput::Single(right)) = input else {
            return Err(OperatorFault::WrongBinding);
        };
        self.0.operation_observer().measure(
            concat!(module_path!(), stringify!(::), stringify!(bind)).into(),
            || {
                bind(ScalarText(&String::from_utf8_lossy(right.into())))
                    .map(BoundPredicate::Regex)
                    .map(BoundComparison::from)
                    .map(FunctionResult::Bound)
            },
        )
    }
}
