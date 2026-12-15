//! Construct the worker's `directive` reader.
use super::item::DirectiveItem;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::prologues::interface::ProloguesServicePort;
use ryo_language::{Directive, FillItem, Instruments};

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    prologues: impl ProloguesServicePort<Instruments = I>,
) -> impl for<'f> FillItem<Instruments = I, Relation = Directive, File<'f> = TypeScriptFile<'f>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    DirectiveItem::new(instruments, prologues)
}
