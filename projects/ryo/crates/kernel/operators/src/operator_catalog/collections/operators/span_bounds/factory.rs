//! Construct the `span_bounds` catalog item.
use super::super::interface::OperatorsItem;
use super::item::SpanBoundsItem;
use crate::operator_catalog::types::SpanBoundsArguments;

/// Borrow the typed arguments for this catalog call.
#[must_use = "the borrowed operator must be queried or prepared to affect a plan"]
pub fn new(arguments: &SpanBoundsArguments) -> impl OperatorsItem {
    SpanBoundsItem(arguments)
}
