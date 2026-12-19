//! Construct the `group_count` catalog item.
use super::super::interface::OperatorsItem;
use super::item::GroupCountItem;
use crate::operator_catalog::types::GroupCountArguments;

/// Borrow the typed arguments for this catalog call.
#[must_use = "the borrowed operator must be queried or prepared to affect a plan"]
pub fn new(arguments: &GroupCountArguments) -> impl OperatorsItem {
    GroupCountItem(arguments)
}
