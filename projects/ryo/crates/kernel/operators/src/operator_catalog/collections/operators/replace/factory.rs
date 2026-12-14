//! Construct the `replace` catalog item.
use super::super::interface::OperatorsItem;

/// Borrow the typed arguments for this catalog call.
pub(crate) fn new(
    arguments: &crate::operator_catalog::types::ReplaceArguments,
) -> impl OperatorsItem {
    super::item::ReplaceItem(arguments)
}
