//! Construct the `base` catalog item.
use super::super::interface::OperatorsItem;
use super::item::BaseItem;
use crate::steps::types::RelationInput;

/// Borrow the typed arguments for this catalog call.
pub(crate) fn new(arguments: &RelationInput) -> impl OperatorsItem {
    BaseItem(arguments)
}
