//! Construct the worker's `language_target` reader.
use super::item::LanguageTargetItem;
use crate::domain::model_view::types::PythonFile;
use ryo_language::Instruments;
use ryo_language::LanguageTarget;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I>(
    instruments: I,
) -> impl for<'a> FillBindingServicePort<
    Instruments = I,
    Relation = LanguageTarget,
    File<'a> = PythonFile<'a>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
{
    LanguageTargetItem::new(instruments)
}
