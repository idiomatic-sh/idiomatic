//! Construct the `replace` catalog item.
use super::super::interface::OperatorsItem;
use super::item::ReplaceItem;
use crate::operator_catalog::types::ReplaceArguments;

/// Borrow the typed arguments for this catalog call.
pub(crate) fn new(arguments: &ReplaceArguments) -> impl OperatorsItem {
    ReplaceItem(arguments)
}
