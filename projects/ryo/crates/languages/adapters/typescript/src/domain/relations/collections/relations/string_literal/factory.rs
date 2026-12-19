//! Construct the worker's `string_literal` reader.
use super::item::StringLiteralItem;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFactsServicePort;
use crate::domain::scopes::interface::ScopesServicePort;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use ryo_language::Instruments;
use ryo_language::StringLiteral;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    views: impl FileViewServicePort<Instruments = I>,
    syntax: impl SyntaxReadingServicePort<Instruments = I>,
    names: impl NameFactsServicePort<Instruments = I>,
    scopes: impl ScopesServicePort<Instruments = I>,
) -> impl for<'f> FillBindingServicePort<
    Instruments = I,
    Relation = StringLiteral,
    File<'f> = TypeScriptFile<'f>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
{
    StringLiteralItem::new(instruments, views, syntax, names, scopes)
}
