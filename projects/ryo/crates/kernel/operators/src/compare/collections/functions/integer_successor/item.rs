//! The integer successor comparison.
use super::super::interface::{FunctionInput, FunctionResult, FunctionsItem, PredicateInput};
use crate::compare::types::{
    BoundComparison, BoundPredicate, BoundSuccessor, Function, SuccessorInteger,
};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::errors::OperatorFault;
use instrumentation::Instruments as _;
use ryo_symbols::lookup::types::TextBytes;
/// Read the signed decimal integer spelling used by the original successor test.
fn integer(text: TextBytes<'_>) -> Option<SuccessorInteger> {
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

/// The scalar implementation registered for this function.
pub(super) struct IntegerSuccessorItem<Owner>(pub(super) Owner);
impl<Owner: ObservationServicePort> FunctionsItem for IntegerSuccessorItem<Owner> {
    const NAME: Function = Function::IntegerSuccessor;
    fn apply(&self, input: FunctionInput<'_>) -> Result<FunctionResult, OperatorFault> {
        let FunctionInput::Bind(PredicateInput::Single(right)) = input else {
            return Err(OperatorFault::WrongBinding);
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

impl From<TextBytes<'_>> for BoundSuccessor {
    fn from(text: TextBytes<'_>) -> Self {
        Self(integer(text))
    }
}
