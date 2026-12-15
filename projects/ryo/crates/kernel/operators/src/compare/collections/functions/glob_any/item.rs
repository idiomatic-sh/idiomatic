//! Bind the glob alternatives for this scalar function.
use super::super::interface::{FunctionInput, FunctionResult, FunctionsItem};
use crate::compare::types::{BoundComparison, BoundPredicate};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use instrumentation::Instruments as _;

/// The scalar implementation registered for this function.
pub(super) struct GlobAnyItem<Owner>(pub(super) Owner);
impl<Owner: ObservationServicePort> FunctionsItem for GlobAnyItem<Owner> {
    const NAME: crate::compare::types::Function = crate::compare::types::Function::GlobAny;
    fn apply(
        &self,
        input: FunctionInput<'_>,
    ) -> Result<FunctionResult, crate::operator_catalog::errors::OperatorFault> {
        let FunctionInput::Bind(input) = input else {
            return Err(crate::operator_catalog::errors::OperatorFault::WrongBinding);
        };
        self.0.operation_observer().measure(
            concat!(module_path!(), stringify!(::), stringify!(bind)).into(),
            || {
                use super::super::interface::PredicateInput;
                use crate::compare::concepts::glob_matching::interface::GlobMatchingServicePort as _;
                use crate::compare::concepts::glob_pattern::types::GlobText;
                let compiled = match input {
                    PredicateInput::Single(right) => self
                        .0
                        .compile_globs([GlobText(&String::from_utf8_lossy(right.into()))]),
                    PredicateInput::Alternatives(patterns) => self
                        .0
                        .compile_globs(patterns.iter().map(|pattern| GlobText(pattern.as_ref()))),
                };
                Ok(FunctionResult::Bound(BoundComparison::from(
                    BoundPredicate::Globs(compiled),
                )))
            },
        )
    }
}
