//! Construct the `order` catalog item.
use super::super::interface::OperatorsItem;

/// Borrow the typed arguments for this catalog call.
pub(crate) fn new(
    arguments: &crate::operator_catalog::types::OrderArguments,
) -> impl OperatorsItem {
    super::item::OrderItem(arguments)
}
