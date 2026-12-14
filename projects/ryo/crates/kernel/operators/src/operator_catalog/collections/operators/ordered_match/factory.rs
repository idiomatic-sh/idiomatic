//! Construct the `ordered_match` catalog item.
use super::super::interface::OperatorsItem;

/// Borrow the typed arguments for this catalog call.
pub(crate) fn new(
    arguments: &crate::operator_catalog::types::OrderedMatchArguments,
) -> impl OperatorsItem {
    super::item::OrderedMatchItem(arguments)
}
