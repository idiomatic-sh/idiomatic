//! Construct the worker's `embedded_expression` reader.
use super::item::EmbeddedExpressionItem;
use crate::domain::semantic_syntax::interface::SemanticSyntaxServicePort;
use crate::types::IndexedFile;
use ryo_language::{EmbeddedExpression, FillItem, Instruments};

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, W>(
    instruments: I,
    writer: W,
) -> impl for<'a> FillItem<Instruments = I, Relation = EmbeddedExpression, File<'a> = IndexedFile<'a, I>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
    W: SemanticSyntaxServicePort + Send + Sync + 'static,
{
    EmbeddedExpressionItem::new(instruments, writer)
}
