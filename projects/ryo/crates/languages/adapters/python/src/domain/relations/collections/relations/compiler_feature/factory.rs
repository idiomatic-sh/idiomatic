//! Construct the worker's `compiler_feature` reader.
use super::item::CompilerFeatureItem;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::types::IndexedFile;
use ryo_language::{CompilerFeature, FillItem, Instruments, TreeLookup};

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I>(
    lookup: impl TreeLookup,
    spelling: impl NameBatchServicePort,
    instruments: I,
) -> impl for<'a> FillItem<Instruments = I, Relation = CompilerFeature, File<'a> = IndexedFile<'a, I>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    CompilerFeatureItem::new(lookup, spelling, instruments)
}
