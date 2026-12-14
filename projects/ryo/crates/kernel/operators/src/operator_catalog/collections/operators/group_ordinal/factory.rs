//! Construct the `group_ordinal` catalog item.
use super::super::interface::OperatorsItem;

/// Borrow the typed arguments for this catalog call.
pub(crate) fn new(
    arguments: &crate::operator_catalog::types::GroupOrdinalArguments,
) -> impl OperatorsItem {
    super::item::GroupOrdinalItem(arguments)
}
