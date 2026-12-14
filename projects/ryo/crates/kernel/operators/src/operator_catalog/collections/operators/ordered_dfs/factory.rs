//! Construct the `ordered_dfs` catalog item.
use super::super::interface::OperatorsItem;

/// Borrow the typed arguments for this catalog call.
pub(crate) fn new(
    arguments: &crate::operator_catalog::types::OrderedDfsArguments,
) -> impl OperatorsItem {
    super::item::OrderedDfsItem(arguments)
}
