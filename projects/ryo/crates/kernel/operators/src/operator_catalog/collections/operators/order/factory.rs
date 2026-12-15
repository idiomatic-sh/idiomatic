//! Construct the `order` catalog item.
use super::super::interface::OperatorsItem;
use super::item::OrderItem;
use crate::operator_catalog::types::OrderArguments;

/// Borrow the typed arguments for this catalog call.
pub(crate) fn new(arguments: &OrderArguments) -> impl OperatorsItem {
    OrderItem(arguments)
}
