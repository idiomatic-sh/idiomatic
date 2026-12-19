//! Construct the `as_of` catalog item.
use super::super::interface::OperatorsItem;
use super::item::AsOfItem;
use crate::operator_catalog::types::AsOfArguments;

/// Borrow the typed arguments for this catalog call.
#[must_use = "the borrowed operator must be queried or prepared to affect a plan"]
pub fn new(arguments: &AsOfArguments) -> impl OperatorsItem {
    AsOfItem(arguments)
}
