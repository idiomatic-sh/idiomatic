//! Construct the `capture` catalog item.
use super::super::interface::OperatorsItem;
use super::item::CaptureItem;
use crate::operator_catalog::types::CaptureArguments;

/// Borrow the typed arguments for this catalog call.
#[must_use = "the borrowed operator must be queried or prepared to affect a plan"]
pub fn new(arguments: &CaptureArguments) -> impl OperatorsItem {
    CaptureItem(arguments)
}
