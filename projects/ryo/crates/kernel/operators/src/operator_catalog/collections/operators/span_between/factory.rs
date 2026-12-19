//! Construct the `span_between` catalog item.
use super::super::interface::OperatorsItem;
use super::item::SpanBetweenItem;
use crate::operator_catalog::types::SpanBetweenArguments;

/// Borrow the typed arguments for this catalog call.
#[must_use = "the borrowed operator must be queried or prepared to affect a plan"]
pub fn new(arguments: &SpanBetweenArguments) -> impl OperatorsItem {
    SpanBetweenItem(arguments)
}
