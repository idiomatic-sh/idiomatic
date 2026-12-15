//! Construct the `project` catalog item.
use super::super::interface::OperatorsItem;
use super::item::ProjectItem;
use crate::operator_catalog::types::ProjectArguments;

/// Borrow the typed arguments for this catalog call.
pub(crate) fn new(arguments: &ProjectArguments) -> impl OperatorsItem {
    ProjectItem(arguments)
}
