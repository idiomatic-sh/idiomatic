//! Construct the `group_ordinal` catalog item.
use super::super::interface::OperatorsItem;
use super::item::GroupOrdinalItem;
use crate::operator_catalog::types::GroupOrdinalArguments;

/// Borrow the typed arguments for this catalog call.
pub(crate) fn new(arguments: &GroupOrdinalArguments) -> impl OperatorsItem {
    GroupOrdinalItem(arguments)
}
