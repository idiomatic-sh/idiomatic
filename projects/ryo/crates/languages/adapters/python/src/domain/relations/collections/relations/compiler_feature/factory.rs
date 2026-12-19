//! Construct the worker's `compiler_feature` reader.
use super::item::CompilerFeatureItem;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::model_view::types::PythonFile;
use ryo_language::CompilerFeature;
use ryo_language::Instruments;
use ryo_language::TreeLookupServicePort as TreeLookup;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I>(
    lookup: impl TreeLookup,
    spelling: impl NameBatchServicePort,
    instruments: I,
) -> impl for<'a> FillBindingServicePort<
    Instruments = I,
    Relation = CompilerFeature,
    File<'a> = PythonFile<'a>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
{
    CompilerFeatureItem::new(lookup, spelling, instruments)
}
