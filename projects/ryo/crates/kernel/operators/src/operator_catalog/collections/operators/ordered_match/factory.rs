//! Construct the `ordered_match` catalog item.
use super::super::interface::OperatorsItem;
use super::item::OrderedMatchItem;
use crate::operator_catalog::types::OrderedMatchArguments;

/// Borrow the typed arguments for this catalog call.
pub(crate) fn new(arguments: &OrderedMatchArguments) -> impl OperatorsItem {
    OrderedMatchItem(arguments)
}
