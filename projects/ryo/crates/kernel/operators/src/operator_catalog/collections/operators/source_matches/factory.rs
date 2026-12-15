//! Construct the `source_matches` catalog item.
use super::super::interface::OperatorsItem;
use super::item::SourceMatchesItem;
use crate::operator_catalog::types::SourceMatchesArguments;

/// Borrow the typed arguments for this catalog call.
#[must_use = "the borrowed operator must be queried or prepared to affect a plan"]
pub fn new(arguments: &SourceMatchesArguments) -> impl OperatorsItem {
    SourceMatchesItem(arguments)
}
