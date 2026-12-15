//! Construct the `intersection` catalog item.
use super::super::interface::OperatorsItem;
use super::item::IntersectionItem;
use crate::operator_catalog::types::SetArguments;

/// Borrow the typed arguments for this catalog call.
pub(crate) fn new(arguments: &SetArguments) -> impl OperatorsItem {
    IntersectionItem(arguments)
}
