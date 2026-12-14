//! Construct the `group_digest` catalog item.
use super::super::interface::OperatorsItem;

/// Borrow the typed arguments for this catalog call.
pub(crate) fn new(
    arguments: &crate::operator_catalog::types::GroupDigestArguments,
) -> impl OperatorsItem {
    super::item::GroupDigestItem(arguments)
}
