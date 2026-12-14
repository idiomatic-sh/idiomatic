//! Construct the `subtree_class` catalog item.
use super::super::interface::OperatorsItem;

/// Borrow the typed arguments for this catalog call.
pub(crate) fn new(
    arguments: &crate::operator_catalog::types::SubtreeClassArguments,
) -> impl OperatorsItem {
    super::item::SubtreeClassItem(arguments)
}
