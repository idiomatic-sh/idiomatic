//! Construct the worker's `decorates` reader.
use super::item::DecoratesItem;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::model_view::types::PythonFile;
use crate::domain::name_facts::interface::NameFactsServicePort;
use crate::domain::node::interface::NodeServicePort;
use ryo_language::Decorates;
use ryo_language::Instruments;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, G, W>(
    spelling: impl NameBatchServicePort,
    instruments: I,
    nodes: G,
    writer: W,
) -> impl for<'a> FillBindingServicePort<
    Instruments = I,
    Relation = Decorates,
    File<'a> = PythonFile<'a>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
    G: NodeServicePort + Send + Sync + 'static,
    W: NameFactsServicePort + Send + Sync + 'static,
{
    DecoratesItem::new(spelling, instruments, nodes, writer)
}
