//! Bind a planner, shared word operations, and file classification to a binding owner.
use super::{
    concepts::{
        classification::interface::ClassificationServicePort, merge::interface::MergeServicePort,
    },
    interface::BindServicePort,
    service::BindService,
};
/// Configure the selected services once for all requests.
pub(crate) fn new<I>(
    lower: impl ryo_plan::lower::interface::LowerServicePort,
    prepare: impl ryo_operators::Prepare + Send,
    classifier: impl ClassificationServicePort,
    publisher: impl MergeServicePort,
    dictionaries: impl ryo_symbols::intern::interface::InternServicePort<Instruments = I>,
    instruments: I,
) -> impl BindServicePort
where
    I: instrumentation::Instruments,
{
    BindService::new(
        lower,
        prepare,
        classifier,
        publisher,
        dictionaries,
        instruments,
    )
}
