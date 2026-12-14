//! Construct the `extend` catalog item.
use super::super::interface::OperatorsItem;

/// Borrow the typed arguments for this catalog call.
pub(crate) fn new(
    arguments: &crate::operator_catalog::types::ExtendArguments,
) -> impl OperatorsItem {
    super::item::ExtendItem(arguments)
}
