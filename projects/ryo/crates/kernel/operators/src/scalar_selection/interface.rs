//! Select scalar implementations for one worker family.
use crate::compare::types::Function;
/// Select an implementation for each authored function. Clones must preserve the
/// same mapping in preparation, stopping and row evaluation. The selected function
/// must support the requested result kind and any glob alternatives.
pub trait ScalarSelectionServicePort {
    /// True only when every authored name always selects itself. Native planning
    /// can then use the authored predicate directly without any selection calls.
    const IDENTITY: bool = false;

    /// Return the implementation identity used for both execution and observation.
    fn select(&self, function: Function) -> Function;
}
