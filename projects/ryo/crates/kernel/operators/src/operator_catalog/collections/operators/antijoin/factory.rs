//! Construct the `antijoin` catalog item.
use super::super::interface::OperatorsItem;
use super::item::AntijoinItem;
use crate::operator_catalog::types::AntijoinArguments;

/// Borrow the typed arguments for this catalog call.
pub(crate) fn new(arguments: &AntijoinArguments) -> impl OperatorsItem {
    AntijoinItem(arguments)
}
