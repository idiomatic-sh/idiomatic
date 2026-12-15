//! Construct the `ordered_dfs` catalog item.
use super::super::interface::OperatorsItem;
use super::item::OrderedDfsItem;
use crate::operator_catalog::types::OrderedDfsArguments;

/// Borrow the typed arguments for this catalog call.
#[must_use = "the borrowed operator must be queried or prepared to affect a plan"]
pub fn new(arguments: &OrderedDfsArguments) -> impl OperatorsItem {
    OrderedDfsItem(arguments)
}
