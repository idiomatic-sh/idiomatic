//! Construct the worker's `call_argument` reader.
use super::item::CallArgumentItem;
use crate::domain::model_view::types::PythonFile;
use crate::domain::name_facts::interface::NameFactsServicePort;
use ryo_language::CallArgument;
use ryo_language::Instruments;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, W>(
    instruments: I,
    writer: W,
) -> impl for<'a> FillBindingServicePort<
    Instruments = I,
    Relation = CallArgument,
    File<'a> = PythonFile<'a>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
    W: NameFactsServicePort + Send + Sync + 'static,
{
    CallArgumentItem::new(instruments, writer)
}
