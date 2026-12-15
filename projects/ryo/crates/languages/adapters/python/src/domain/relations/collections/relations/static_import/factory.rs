//! Construct the worker's `static_import` reader.

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, G, W>(
    spelling: impl crate::domain::model_names::interface::NameBatchServicePort,
    instruments: I,
    nodes: G,
    writer: W,
) -> impl for<'a> ryo_language::FillItem<
    Instruments = I,
    Relation = ryo_language::StaticImport,
    File<'a> = crate::types::IndexedFile<'a, I>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
    G: crate::domain::node::interface::NodeServicePort + Send + Sync + 'static,
    W: crate::domain::name_facts::interface::WriteNameFacts + Send + Sync + 'static,
{
    super::item::StaticImportItem::new(spelling, instruments, nodes, writer)
}
