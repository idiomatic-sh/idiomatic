//! Construct the `closure` catalog item.
use super::super::interface::OperatorsItem;

/// Borrow the typed arguments for this catalog call.
pub(crate) fn new(arguments: &crate::operator_catalog::types::EdgeArguments) -> impl OperatorsItem {
    super::item::ClosureItem(arguments)
}
