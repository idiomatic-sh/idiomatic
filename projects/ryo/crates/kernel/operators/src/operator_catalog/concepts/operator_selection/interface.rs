//! Reuse the same operator collection for schema lookup and kernel preparation.
/// Supply the bindings chosen for schema lookup to the kernel using that catalog.
pub trait OperatorSelectionServicePort {
    /// The catalog's configured collection.
    type Items;
    /// Borrow the selected operators without performing an observed lookup.
    fn selected_operators(&self) -> &Self::Items;
}
