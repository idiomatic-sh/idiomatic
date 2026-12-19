//! Construct the `select` catalog item.
use super::super::interface::OperatorsItem;
use super::item::SelectItem;
use crate::operator_catalog::types::SelectArguments;

/// Borrow the typed arguments for this catalog call.
#[must_use = "the borrowed operator must be queried or prepared to affect a plan"]
pub fn new(arguments: &SelectArguments) -> impl OperatorsItem {
    SelectItem(arguments)
}
