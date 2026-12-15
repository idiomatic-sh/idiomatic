//! Construct the `render_syntax` catalog item.
use super::super::interface::OperatorsItem;
use super::item::RenderSyntaxItem;
use crate::operator_catalog::types::RenderSyntaxArguments;

/// Borrow the typed arguments for this catalog call.
pub(crate) fn new(arguments: &RenderSyntaxArguments) -> impl OperatorsItem {
    RenderSyntaxItem(arguments)
}
