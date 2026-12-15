//! Construct the `union` catalog item.
use super::super::interface::OperatorsItem;
use super::item::UnionItem;
use crate::operator_catalog::types::UnionArguments;

/// Borrow the typed arguments for this catalog call.
pub(crate) fn new(arguments: &UnionArguments) -> impl OperatorsItem {
    UnionItem(arguments)
}
