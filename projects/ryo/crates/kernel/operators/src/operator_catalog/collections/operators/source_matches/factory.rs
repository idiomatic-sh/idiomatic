//! Construct the `source_matches` catalog item.
use super::super::interface::OperatorsItem;

/// Borrow the typed arguments for this catalog call.
pub(crate) fn new(
    arguments: &crate::operator_catalog::types::SourceMatchesArguments,
) -> impl OperatorsItem {
    super::item::SourceMatchesItem(arguments)
}
