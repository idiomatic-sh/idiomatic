//! Construct the `select` catalog item.
use super::super::interface::OperatorsItem;
use super::item::SelectItem;
use crate::operator_catalog::types::SelectArguments;

/// Borrow the typed arguments for this catalog call.
pub(crate) fn new(arguments: &SelectArguments) -> impl OperatorsItem {
    SelectItem(arguments)
}
