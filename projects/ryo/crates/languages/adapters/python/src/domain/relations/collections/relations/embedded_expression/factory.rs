//! Construct the worker's `embedded_expression` reader.
use super::item::EmbeddedExpressionItem;
use crate::domain::model_view::types::PythonFile;
use crate::domain::semantic_syntax::interface::SemanticSyntaxServicePort;
use ryo_language::EmbeddedExpression;
use ryo_language::Instruments;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, W>(
    instruments: I,
    writer: W,
) -> impl for<'a> FillBindingServicePort<
    Instruments = I,
    Relation = EmbeddedExpression,
    File<'a> = PythonFile<'a>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
    W: SemanticSyntaxServicePort + Send + Sync + 'static,
{
    EmbeddedExpressionItem::new(instruments, writer)
}
