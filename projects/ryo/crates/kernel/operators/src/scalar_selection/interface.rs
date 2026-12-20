//! Select scalar implementations for one worker family.
use crate::compare::types::{Function, FunctionMapping};
/// Select an implementation for each authored function. Clones must preserve the
/// same mapping in preparation, stopping and row evaluation. The selected function
/// must support the requested result kind and any glob alternatives.
pub trait ScalarSelectionServicePort {
    /// Whether every authored name always selects itself. Native planning can then
    /// use the authored predicate directly without any selection calls.
    const MAPPING: FunctionMapping = FunctionMapping::Remapped;

    /// Return the implementation identity used for both execution and observation.
    fn select(&self, function: Function) -> Function;
}
