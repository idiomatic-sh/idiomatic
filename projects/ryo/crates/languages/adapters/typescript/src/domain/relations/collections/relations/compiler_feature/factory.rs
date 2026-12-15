//! Construct the worker's `compiler_feature` reader.
use super::item::CompilerFeatureItem;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use ryo_language::{CompilerFeature, FillItem, Instruments};

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    views: impl FileViewServicePort<Instruments = I>,
    syntax: impl SyntaxReadingServicePort<Instruments = I>,
) -> impl for<'f> FillItem<Instruments = I, Relation = CompilerFeature, File<'f> = TypeScriptFile<'f>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    CompilerFeatureItem::new(instruments, views, syntax)
}
