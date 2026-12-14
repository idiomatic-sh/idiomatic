//! Construct the `group_max` catalog item.
use super::super::interface::OperatorsItem;

/// Borrow the typed arguments for this catalog call.
pub(crate) fn new(
    arguments: &crate::operator_catalog::types::GroupOrderArguments,
) -> impl OperatorsItem {
    super::item::GroupMaxItem(arguments)
}
