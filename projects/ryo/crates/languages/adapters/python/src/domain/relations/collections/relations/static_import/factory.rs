//! Construct the worker's `static_import` reader.
use super::item::StaticImportItem;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::model_view::interface::ModelViewServicePort;
use crate::domain::model_view::types::PythonFile;
use crate::domain::name_facts::interface::NameFactsServicePort;
use crate::domain::node::interface::NodeServicePort;
use ryo_language::Instruments;
use ryo_language::StaticImport;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;
use std::sync::Arc;

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, M, G, W>(
    view: Arc<M>,
    spelling: impl NameBatchServicePort,
    instruments: I,
    nodes: G,
    writer: W,
) -> impl for<'a> FillBindingServicePort<
    Instruments = I,
    Relation = StaticImport,
    File<'a> = PythonFile<'a>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
    M: ModelViewServicePort + Send + Sync + 'static,
    G: NodeServicePort + Send + Sync + 'static,
    W: NameFactsServicePort + Send + Sync + 'static,
{
    StaticImportItem::new(view, spelling, instruments, nodes, writer)
}
