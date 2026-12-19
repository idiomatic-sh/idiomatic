//! Share the selected scalar implementation with the row evaluator.
/// A comparison binder supplies its configured scalar mapping to the row evaluator.
pub trait ScalarBindingsServicePort {
    /// Scalar vocabulary chosen at construction.
    type Selection;
    /// Borrow the policy used when binding predicates.
    fn selected_functions(&self) -> &Self::Selection;
}
