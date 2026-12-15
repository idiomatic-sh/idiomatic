//! Bind the glob alternatives for this scalar function.
use super::super::interface::{FunctionInput, FunctionResult, FunctionsItem, PredicateInput};
use crate::compare::concepts::glob_matching::interface::GlobMatchingServicePort;
use crate::compare::concepts::glob_pattern::types::GlobText;
use crate::compare::types::{BoundComparison, BoundPredicate, Function};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::errors::OperatorFault;
use instrumentation::Instruments as _;

/// The scalar implementation registered for this function.
pub(super) struct GlobAnyItem<Owner, Compiler> {
    /// The observer that records the selected item.
    pub(super) owner: Owner,
    /// Compiler selected alongside this item.
    pub(super) compiler: Compiler,
}
impl<Owner: ObservationServicePort, Compiler: GlobMatchingServicePort> FunctionsItem
    for GlobAnyItem<Owner, Compiler>
{
    const NAME: Function = Function::GlobAny;
    fn apply(&self, input: FunctionInput<'_>) -> Result<FunctionResult, OperatorFault> {
        let FunctionInput::Bind(input) = input else {
            return Err(OperatorFault::WrongBinding);
        };
        self.owner.operation_observer().measure(
            concat!(module_path!(), stringify!(::), stringify!(bind)).into(),
            || {
                let compiled = match input {
                    PredicateInput::Single(right) => self
                        .compiler
                        .compile_globs([GlobText(&String::from_utf8_lossy(right.into()))]),
                    PredicateInput::Alternatives(patterns) => self
                        .compiler
                        .compile_globs(patterns.iter().map(|pattern| GlobText(pattern.as_ref()))),
                };
                Ok(FunctionResult::Bound(BoundComparison::from(
                    BoundPredicate::Globs(compiled),
                )))
            },
        )
    }
}
