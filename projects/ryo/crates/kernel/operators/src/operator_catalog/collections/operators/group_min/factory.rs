//! Construct the `group_min` catalog item.
use super::super::interface::OperatorsItem;
use super::item::GroupMinItem;
use crate::operator_catalog::types::GroupOrderArguments;

/// Borrow the typed arguments for this catalog call.
pub(crate) fn new(arguments: &GroupOrderArguments) -> impl OperatorsItem {
    GroupMinItem(arguments)
}
