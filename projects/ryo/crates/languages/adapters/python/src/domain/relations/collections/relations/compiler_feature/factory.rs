//! Construct the worker's `compiler_feature` reader.

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I>(
    lookup: impl ryo_language::TreeLookup,
    spelling: impl crate::domain::model_names::interface::NameBatchServicePort,
    instruments: I,
) -> impl for<'a> ryo_language::FillItem<
    Instruments = I,
    Relation = ryo_language::CompilerFeature,
    File<'a> = crate::types::IndexedFile<'a, I>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
{
    super::item::CompilerFeatureItem::new(lookup, spelling, instruments)
}
