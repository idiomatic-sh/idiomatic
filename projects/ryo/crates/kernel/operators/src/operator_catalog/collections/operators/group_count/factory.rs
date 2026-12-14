//! Construct the `group_count` catalog item.
use super::super::interface::OperatorsItem;

/// Borrow the typed arguments for this catalog call.
pub(crate) fn new(
    arguments: &crate::operator_catalog::types::GroupCountArguments,
) -> impl OperatorsItem {
    super::item::GroupCountItem(arguments)
}
