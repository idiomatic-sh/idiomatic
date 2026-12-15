//! Construct the `replace` catalog item.
use super::super::interface::OperatorsItem;
use super::item::ReplaceItem;
use crate::operator_catalog::types::ReplaceArguments;

/// Borrow the typed arguments for this catalog call.
#[must_use = "the borrowed operator must be queried or prepared to affect a plan"]
pub fn new(arguments: &ReplaceArguments) -> impl OperatorsItem {
    ReplaceItem(arguments)
}
