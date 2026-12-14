//! Construct the `as_of` catalog item.
use super::super::interface::OperatorsItem;

/// Borrow the typed arguments for this catalog call.
pub(crate) fn new(arguments: &crate::operator_catalog::types::AsOfArguments) -> impl OperatorsItem {
    super::item::AsOfItem(arguments)
}
