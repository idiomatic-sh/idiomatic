//! Construct the `intersection` catalog item.
use super::super::interface::OperatorsItem;
use super::item::IntersectionItem;
use crate::operator_catalog::types::SetArguments;

/// Borrow the typed arguments for this catalog call.
#[must_use = "the borrowed operator must be queried or prepared to affect a plan"]
pub fn new(arguments: &SetArguments) -> impl OperatorsItem {
    IntersectionItem(arguments)
}
