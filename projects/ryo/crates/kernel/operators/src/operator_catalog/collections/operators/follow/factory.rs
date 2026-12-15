//! Construct the `follow` catalog item.
use super::super::interface::OperatorsItem;
use super::item::FollowItem;
use crate::operator_catalog::types::EdgeArguments;

/// Borrow the typed arguments for this catalog call.
pub(crate) fn new(arguments: &EdgeArguments) -> impl OperatorsItem {
    FollowItem(arguments)
}
