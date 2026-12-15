//! Construct the `ordered_match` catalog item.
use super::super::interface::OperatorsItem;
use super::item::OrderedMatchItem;
use crate::operator_catalog::types::OrderedMatchArguments;

/// Borrow the typed arguments for this catalog call.
#[must_use = "the borrowed operator must be queried or prepared to affect a plan"]
pub fn new(arguments: &OrderedMatchArguments) -> impl OperatorsItem {
    OrderedMatchItem(arguments)
}
