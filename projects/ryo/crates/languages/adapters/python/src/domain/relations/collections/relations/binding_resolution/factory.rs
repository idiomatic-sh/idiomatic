//! Construct the worker's `binding_resolution` reader.
use super::item::BindingResolutionItem;
use crate::domain::binding_facts::interface::BindingFactsServicePort;
use crate::domain::model_view::types::PythonFile;
use ryo_language::BindingResolution;
use ryo_language::Instruments;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;
use std::sync::Arc;

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, W>(
    instruments: I,
    bindings: Arc<W>,
) -> impl for<'a> FillBindingServicePort<
    Instruments = I,
    Relation = BindingResolution,
    File<'a> = PythonFile<'a>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
    W: BindingFactsServicePort + Send + Sync + 'static,
{
    BindingResolutionItem::new(instruments, bindings)
}
