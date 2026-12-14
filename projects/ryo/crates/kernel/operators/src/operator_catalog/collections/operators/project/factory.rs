//! Construct the `project` catalog item.
use super::super::interface::OperatorsItem;

/// Borrow the typed arguments for this catalog call.
pub(crate) fn new(
    arguments: &crate::operator_catalog::types::ProjectArguments,
) -> impl OperatorsItem {
    super::item::ProjectItem(arguments)
}
