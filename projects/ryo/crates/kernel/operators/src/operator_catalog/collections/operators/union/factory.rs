//! Construct the `union` catalog item.
use super::super::interface::OperatorsItem;

/// Borrow the typed arguments for this catalog call.
pub(crate) fn new(
    arguments: &crate::operator_catalog::types::UnionArguments,
) -> impl OperatorsItem {
    super::item::UnionItem(arguments)
}
