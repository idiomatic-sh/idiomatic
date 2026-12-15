//! Construct the `ordered_dfs` catalog item.
use super::super::interface::OperatorsItem;
use super::item::OrderedDfsItem;
use crate::operator_catalog::types::OrderedDfsArguments;

/// Borrow the typed arguments for this catalog call.
pub(crate) fn new(arguments: &OrderedDfsArguments) -> impl OperatorsItem {
    OrderedDfsItem(arguments)
}
