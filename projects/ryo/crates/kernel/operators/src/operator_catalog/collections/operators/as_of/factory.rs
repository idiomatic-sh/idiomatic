//! Construct the `as_of` catalog item.
use super::super::interface::OperatorsItem;
use super::item::AsOfItem;
use crate::operator_catalog::types::AsOfArguments;

/// Borrow the typed arguments for this catalog call.
pub(crate) fn new(arguments: &AsOfArguments) -> impl OperatorsItem {
    AsOfItem(arguments)
}
