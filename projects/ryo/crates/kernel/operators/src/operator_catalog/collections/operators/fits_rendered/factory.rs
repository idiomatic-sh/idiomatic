//! Construct the `fits_rendered` catalog item.
use super::super::interface::OperatorsItem;
use super::item::FitsRenderedItem;
use crate::operator_catalog::types::FitsRenderedArguments;

/// Borrow the typed arguments for this catalog call.
pub(crate) fn new(arguments: &FitsRenderedArguments) -> impl OperatorsItem {
    FitsRenderedItem(arguments)
}
