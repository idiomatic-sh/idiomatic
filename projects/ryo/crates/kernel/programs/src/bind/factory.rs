//! Bind a planner, shared word operations, and file classification to a binding owner.
use super::concepts::binding_merge::interface::BindingMergeServicePort;
use super::concepts::classification::interface::ClassificationServicePort;
use super::interface::BindServicePort;
use super::service::BindService;
use instrumentation::Instruments;
use ryo_operators::Prepare;
use ryo_plan::lower::interface::LowerServicePort;
use ryo_symbols::intern::interface::InternServicePort;

/// Configure the selected services once for all requests.
pub(crate) fn new<I>(
    lower: impl LowerServicePort,
    prepare: impl Prepare + Send,
    classifier: impl ClassificationServicePort,
    publisher: impl BindingMergeServicePort,
    dictionaries: impl InternServicePort<Instruments = I>,
    instruments: I,
) -> impl BindServicePort
where
    I: Instruments,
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
