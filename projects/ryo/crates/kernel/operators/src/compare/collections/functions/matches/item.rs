//! The matches comparison.
use crate::operator_catalog::errors::OperatorFault;
use regex::bytes::Regex;
/// Compile a byte regex once, retaining the authored expression and compiler reason on refusal.
fn bind(pattern: crate::compare::types::ScalarText<'_>) -> Result<Regex, OperatorFault> {
    Regex::new(pattern.0).map_err(|error| {
        OperatorFault::InvalidPattern(Box::new(
            crate::operator_catalog::errors::InvalidPatternFault {
                pattern: pattern.0.to_owned().into(),
                reason: error.to_string().into(),
            },
        ))
    })
}

use super::super::interface::{FunctionInput, FunctionResult, FunctionsItem};
use crate::compare::types::{BoundComparison, BoundPredicate};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use instrumentation::Instruments as _;

/// The scalar implementation registered for this function.
pub(super) struct MatchesItem<Owner>(pub(super) Owner);
impl<Owner: ObservationServicePort> FunctionsItem for MatchesItem<Owner> {
    const NAME: crate::compare::types::Function = crate::compare::types::Function::Matches;
    fn apply(&self, input: FunctionInput<'_>) -> Result<FunctionResult, OperatorFault> {
        let FunctionInput::Bind(super::super::interface::PredicateInput::Single(right)) = input
        else {
            return Err(OperatorFault::WrongBinding);
        };
        self.0.operation_observer().measure(
            concat!(module_path!(), stringify!(::), stringify!(bind)).into(),
            || {
                bind(crate::compare::types::ScalarText(&String::from_utf8_lossy(
                    right.into(),
                )))
                .map(BoundPredicate::Regex)
                .map(BoundComparison::from)
                .map(FunctionResult::Bound)
            },
        )
    }
}
