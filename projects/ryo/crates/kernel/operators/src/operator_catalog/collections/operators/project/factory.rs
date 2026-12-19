//! Construct the `project` catalog item.
use super::super::interface::OperatorsItem;
use super::item::ProjectItem;
use crate::operator_catalog::types::ProjectArguments;

/// Borrow the typed arguments for this catalog call.
#[must_use = "the borrowed operator must be queried or prepared to affect a plan"]
pub fn new(arguments: &ProjectArguments) -> impl OperatorsItem {
    ProjectItem(arguments)
}
