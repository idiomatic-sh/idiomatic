//! Construct the `capture` catalog item.
use super::super::interface::OperatorsItem;
use super::item::CaptureItem;
use crate::operator_catalog::types::CaptureArguments;

/// Borrow the typed arguments for this catalog call.
pub(crate) fn new(arguments: &CaptureArguments) -> impl OperatorsItem {
    CaptureItem(arguments)
}
