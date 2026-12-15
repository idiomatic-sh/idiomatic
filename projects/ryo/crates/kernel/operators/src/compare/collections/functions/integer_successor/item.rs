//! The integer successor comparison.
/// Read the signed decimal integer spelling used by the original successor test.
fn integer(text: ryo_symbols::lookup::types::TextBytes<'_>) -> Option<SuccessorInteger> {
    let Ok(value) = std::str::from_utf8(text.into()) else {
        return None;
    };
    let mut normalized;
    let spelling = if value.contains('_') {
        normalized = value.to_owned();
        normalized.retain(|letter| letter != '_');
        normalized.as_str()
    } else {
        value
    };
    let Ok(number) = spelling.parse() else {
        return None;
    };
    Some(SuccessorInteger(number))
}
use super::super::interface::{FunctionInput, FunctionResult, FunctionsItem};
use crate::compare::types::{BoundComparison, BoundPredicate, SuccessorInteger};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use instrumentation::Instruments as _;

/// The scalar implementation registered for this function.
pub(super) struct IntegerSuccessorItem<Owner>(pub(super) Owner);
impl<Owner: ObservationServicePort> FunctionsItem for IntegerSuccessorItem<Owner> {
    const NAME: crate::compare::types::Function = crate::compare::types::Function::IntegerSuccessor;
    fn apply(
        &self,
        input: FunctionInput<'_>,
    ) -> Result<FunctionResult, crate::operator_catalog::errors::OperatorFault> {
        let FunctionInput::Bind(super::super::interface::PredicateInput::Single(right)) = input
        else {
            return Err(crate::operator_catalog::errors::OperatorFault::WrongBinding);
        };
        self.0.operation_observer().measure(
            concat!(module_path!(), stringify!(::), stringify!(bind)).into(),
            || {
                Ok(FunctionResult::Bound(BoundComparison::from(
                    BoundPredicate::Successor(BoundSuccessor::from(right)),
                )))
            },
        )
    }
}

use crate::compare::types::BoundSuccessor;
impl From<ryo_symbols::lookup::types::TextBytes<'_>> for BoundSuccessor {
    fn from(text: ryo_symbols::lookup::types::TextBytes<'_>) -> Self {
        Self(integer(text))
    }
}
