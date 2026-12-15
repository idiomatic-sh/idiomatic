//! Construct the worker's `scope` reader.

use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::model::interface::ModelServicePort;
use crate::domain::walked_model::interface::WalkedModelServicePort;

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    view: impl FileViewServicePort<Instruments = I>,
    model: impl WalkedModelServicePort<I>,
    scopes: impl ModelServicePort,
) -> impl for<'f> ryo_language::FillItem<
    Instruments = I,
    Relation = ryo_language::Scope,
    File<'f> = crate::domain::file_view::types::MarkdownFile<'f>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
{
    super::item::ScopeItem::new(instruments, view, model, scopes)
}
