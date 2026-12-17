//! Construct the worker's `compiler_feature` reader.
use super::item::CompilerFeatureItem;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use ryo_language::CompilerFeature;
use ryo_language::Instruments;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    views: impl FileViewServicePort<Instruments = I>,
    syntax: impl SyntaxReadingServicePort<Instruments = I>,
) -> impl for<'f> FillBindingServicePort<
    Instruments = I,
    Relation = CompilerFeature,
    File<'f> = TypeScriptFile<'f>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
{
    CompilerFeatureItem::new(instruments, views, syntax)
}
