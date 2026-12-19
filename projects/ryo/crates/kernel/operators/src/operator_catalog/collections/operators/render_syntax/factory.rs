//! Construct the `render_syntax` catalog item.
use super::super::interface::OperatorsItem;
use super::item::RenderSyntaxItem;
use crate::operator_catalog::types::RenderSyntaxArguments;

/// Borrow the typed arguments for this catalog call.
#[must_use = "the borrowed operator must be queried or prepared to affect a plan"]
pub fn new(arguments: &RenderSyntaxArguments) -> impl OperatorsItem {
    RenderSyntaxItem(arguments)
}
