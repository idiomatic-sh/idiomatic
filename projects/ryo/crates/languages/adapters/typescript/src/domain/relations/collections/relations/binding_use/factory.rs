//! Construct the worker's `binding_use` reader.
use super::item::BindingUseItem;
use crate::domain::bindings::interface::BindingsServicePort;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::scopes::interface::ScopesServicePort;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use ryo_language::{BindingUse, FillItem, Instruments};

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    views: impl FileViewServicePort<Instruments = I>,
    syntax: impl SyntaxReadingServicePort<Instruments = I>,
    scopes: impl ScopesServicePort<Instruments = I>,
    bindings: impl BindingsServicePort<Instruments = I>,
) -> impl for<'f> FillItem<Instruments = I, Relation = BindingUse, File<'f> = TypeScriptFile<'f>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    BindingUseItem::new(instruments, views, syntax, scopes, bindings)
}
