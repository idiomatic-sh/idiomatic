//! Construct the `extend` catalog item.
use super::super::interface::OperatorsItem;
use super::item::ExtendItem;
use crate::operator_catalog::types::ExtendArguments;

/// Borrow the typed arguments for this catalog call.
#[must_use = "the borrowed operator must be queried or prepared to affect a plan"]
pub fn new(arguments: &ExtendArguments) -> impl OperatorsItem {
    ExtendItem(arguments)
}
