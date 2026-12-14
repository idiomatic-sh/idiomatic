//! Construct the `span_bounds` catalog item.
use super::super::interface::OperatorsItem;

/// Borrow the typed arguments for this catalog call.
pub(crate) fn new(
    arguments: &crate::operator_catalog::types::SpanBoundsArguments,
) -> impl OperatorsItem {
    super::item::SpanBoundsItem(arguments)
}
