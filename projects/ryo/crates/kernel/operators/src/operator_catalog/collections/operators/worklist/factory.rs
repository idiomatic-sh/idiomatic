//! Construct the `worklist` catalog item.
use super::super::interface::OperatorsItem;
use super::item::WorklistItem;
use crate::operator_catalog::types::WorklistArguments;

/// Borrow the typed arguments for this catalog call.
#[must_use = "the borrowed operator must be queried or prepared to affect a plan"]
pub fn new(arguments: &WorklistArguments) -> impl OperatorsItem {
    WorklistItem(arguments)
}
