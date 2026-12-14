//! Construct the `render_syntax` catalog item.
use super::super::interface::OperatorsItem;

/// Borrow the typed arguments for this catalog call.
pub(crate) fn new(
    arguments: &crate::operator_catalog::types::RenderSyntaxArguments,
) -> impl OperatorsItem {
    super::item::RenderSyntaxItem(arguments)
}
