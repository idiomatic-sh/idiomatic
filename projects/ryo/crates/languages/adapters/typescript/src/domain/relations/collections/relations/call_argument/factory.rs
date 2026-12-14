//! Construct the worker's `call_argument` reader.

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    arguments: impl crate::domain::call_argument_reader::interface::CallArgumentReaderServicePort<
        Instruments = I,
    >,
) -> impl for<'f> ryo_language::FillItem<
    Instruments = I,
    Relation = ryo_language::CallArgument,
    File<'f> = crate::domain::file_view::types::TypeScriptFile<'f, I>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
{
    super::item::CallArgumentItem::new(instruments, arguments)
}
