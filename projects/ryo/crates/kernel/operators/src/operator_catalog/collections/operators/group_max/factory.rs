//! Construct the `group_max` catalog item.
use super::super::interface::OperatorsItem;
use super::item::GroupMaxItem;
use crate::operator_catalog::types::GroupOrderArguments;

/// Borrow the typed arguments for this catalog call.
pub(crate) fn new(arguments: &GroupOrderArguments) -> impl OperatorsItem {
    GroupMaxItem(arguments)
}
