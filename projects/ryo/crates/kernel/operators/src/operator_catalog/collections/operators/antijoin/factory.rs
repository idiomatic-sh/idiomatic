//! Construct the `antijoin` catalog item.
use super::super::interface::OperatorsItem;
use super::item::AntijoinItem;
use crate::operator_catalog::types::AntijoinArguments;

/// Borrow the typed arguments for this catalog call.
#[must_use = "the borrowed operator must be queried or prepared to affect a plan"]
pub fn new(arguments: &AntijoinArguments) -> impl OperatorsItem {
    AntijoinItem(arguments)
}
