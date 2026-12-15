//! Construct the worker's `comment` reader.

/// Bind the worker's collaborators to the reader.
pub(crate) fn new<I>(
    instruments: I,
    view: impl crate::domain::file_view::interface::FileViewServicePort<Instruments = I>,
) -> impl for<'f> ryo_language::FillItem<
    Instruments = I,
    Relation = ryo_language::Comment,
    File<'f> = crate::domain::file_view::types::TomlFile<'f>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
{
    super::item::CommentItem::new(instruments, view)
}
