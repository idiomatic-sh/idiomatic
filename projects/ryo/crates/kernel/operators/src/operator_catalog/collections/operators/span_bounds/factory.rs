//! Construct the `span_bounds` catalog item.
use super::super::interface::OperatorsItem;
use super::item::SpanBoundsItem;
use crate::operator_catalog::types::SpanBoundsArguments;

/// Borrow the typed arguments for this catalog call.
pub(crate) fn new(arguments: &SpanBoundsArguments) -> impl OperatorsItem {
    SpanBoundsItem(arguments)
}
