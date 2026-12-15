//! Construct the worker's `scope` reader.
use super::item::ScopeItem;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::MarkdownFile;
use crate::domain::model::interface::ModelServicePort;
use crate::domain::walked_model::interface::WalkedModelServicePort;
use ryo_language::{FillItem, Instruments, Scope};

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    view: impl FileViewServicePort<Instruments = I>,
    model: impl WalkedModelServicePort<I>,
    scopes: impl ModelServicePort,
) -> impl for<'f> FillItem<Instruments = I, Relation = Scope, File<'f> = MarkdownFile<'f>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    ScopeItem::new(instruments, view, model, scopes)
}
