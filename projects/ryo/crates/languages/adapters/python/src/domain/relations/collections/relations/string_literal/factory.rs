//! Construct the worker's `string_literal` reader.
use super::item::StringLiteralItem;
use crate::domain::literal_facts::interface::LiteralFactsServicePort;
use crate::domain::model_view::interface::ModelViewServicePort;
use crate::domain::model_view::types::PythonFile;
use ryo_language::Instruments;
use ryo_language::StringLiteral;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;
use std::sync::Arc;

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, M, W>(
    view: Arc<M>,
    instruments: I,
    writer: W,
) -> impl for<'a> FillBindingServicePort<
    Instruments = I,
    Relation = StringLiteral,
    File<'a> = PythonFile<'a>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
    M: ModelViewServicePort + Send + Sync + 'static,
    W: LiteralFactsServicePort + Send + Sync + 'static,
{
    StringLiteralItem::new(view, instruments, writer)
}
