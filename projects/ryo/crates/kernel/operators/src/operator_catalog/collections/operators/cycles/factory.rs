//! Construct the `cycles` catalog item.
use super::super::interface::OperatorsItem;
use super::item::CyclesItem;
use crate::operator_catalog::types::CyclesArguments;

/// Borrow the typed arguments for this catalog call.
#[must_use = "the borrowed operator must be queried or prepared to affect a plan"]
pub fn new(arguments: &CyclesArguments) -> impl OperatorsItem {
    CyclesItem(arguments)
}
