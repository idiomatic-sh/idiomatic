//! Construct the `subtree_class` catalog item.
use super::super::interface::OperatorsItem;
use super::item::SubtreeClassItem;
use crate::operator_catalog::types::SubtreeClassArguments;

/// Borrow the typed arguments for this catalog call.
pub(crate) fn new(arguments: &SubtreeClassArguments) -> impl OperatorsItem {
    SubtreeClassItem(arguments)
}
