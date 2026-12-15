//! Construct the worker's `defines` reader.
use super::item::DefinesItem;
use crate::domain::bindings::interface::BindingsServicePort;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFactsServicePort;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use ryo_language::{Defines, FillItem, Instruments};

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    views: impl FileViewServicePort<Instruments = I>,
    syntax: impl SyntaxReadingServicePort<Instruments = I>,
    names: impl NameFactsServicePort<Instruments = I>,
    bindings: impl BindingsServicePort<Instruments = I>,
) -> impl for<'f> FillItem<Instruments = I, Relation = Defines, File<'f> = TypeScriptFile<'f>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    DefinesItem::new(instruments, views, syntax, names, bindings)
}
