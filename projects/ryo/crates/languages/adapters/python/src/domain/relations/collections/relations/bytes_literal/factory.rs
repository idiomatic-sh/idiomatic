//! Construct the worker's `bytes_literal` reader.
use super::item::BytesLiteralItem;
use crate::domain::literal_facts::interface::LiteralFactsServicePort;
use crate::domain::model_view::interface::ModelViewServicePort;
use crate::domain::model_view::types::PythonFile;
use ryo_language::BytesLiteral;
use ryo_language::Instruments;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;
use std::sync::Arc;

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, M, W>(
    view: Arc<M>,
    instruments: I,
    writer: W,
) -> impl for<'a> FillBindingServicePort<
    Instruments = I,
    Relation = BytesLiteral,
    File<'a> = PythonFile<'a>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
    M: ModelViewServicePort + Send + Sync + 'static,
    W: LiteralFactsServicePort + Send + Sync + 'static,
{
    BytesLiteralItem::new(view, instruments, writer)
}
