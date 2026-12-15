//! Share the selected scalar implementation with the row evaluator.
use crate::worker::interface::ScalarFamily;
/// A comparison binder supplies its configured scalar mapping to the row evaluator.
pub trait ScalarBindingsServicePort: ScalarFamily {
    /// Borrow the policy used when binding predicates.
    fn selected_functions(&self) -> &Self::Selection;
}
