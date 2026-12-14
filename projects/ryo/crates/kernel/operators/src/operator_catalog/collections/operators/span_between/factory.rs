//! Construct the `span_between` catalog item.
use super::super::interface::OperatorsItem;

/// Borrow the typed arguments for this catalog call.
pub(crate) fn new(
    arguments: &crate::operator_catalog::types::SpanBetweenArguments,
) -> impl OperatorsItem {
    super::item::SpanBetweenItem(arguments)
}
