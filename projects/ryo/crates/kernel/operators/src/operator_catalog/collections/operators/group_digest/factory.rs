//! Construct the `group_digest` catalog item.
use super::super::interface::OperatorsItem;
use super::item::GroupDigestItem;
use crate::operator_catalog::types::GroupDigestArguments;

/// Borrow the typed arguments for this catalog call.
pub(crate) fn new(arguments: &GroupDigestArguments) -> impl OperatorsItem {
    GroupDigestItem(arguments)
}
