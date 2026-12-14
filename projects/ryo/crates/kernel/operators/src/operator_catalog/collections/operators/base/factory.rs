//! Construct the `base` catalog item.
use super::super::interface::OperatorsItem;

/// Borrow the typed arguments for this catalog call.
pub(crate) fn new(
    arguments: &crate::prepare::concepts::steps::types::RelationInput,
) -> impl OperatorsItem {
    super::item::BaseItem(arguments)
}
