//! Construct this worker's `defines` reader.
use super::item::DefinesItem;
use crate::domain::declarations::interface::DeclarationsServicePort;
use crate::domain::file_view::types::FileParts;
use ryo_language::Defines;
use ryo_language::Instruments;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;

/// Bind the reader to the worker's instruments and collaborators.
pub(crate) fn new<I>(
    instruments: I,
    writer: impl DeclarationsServicePort + Send + Sync + 'static,
) -> impl for<'a> FillBindingServicePort<Instruments = I, Relation = Defines, File<'a> = FileParts<'a>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    DefinesItem::new(instruments, writer)
}
