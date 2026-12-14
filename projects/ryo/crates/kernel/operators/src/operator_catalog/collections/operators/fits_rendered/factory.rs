//! Construct the `fits_rendered` catalog item.
use super::super::interface::OperatorsItem;

/// Borrow the typed arguments for this catalog call.
pub(crate) fn new(
    arguments: &crate::operator_catalog::types::FitsRenderedArguments,
) -> impl OperatorsItem {
    super::item::FitsRenderedItem(arguments)
}
