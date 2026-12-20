//! Bind a planner, shared word operations, and file classification to a binding owner.
use super::concepts::binding_merge::interface::BindingMergeServicePort;
use super::concepts::classification::interface::ClassificationServicePort;
use super::interface::BindServicePort;
use super::service::BindService;
use crate::selection::interface::SelectedServicePort;
use instrumentation::Instruments;
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort;
use ryo_operators::prepare::interface::PrepareServicePort as Prepare;
use ryo_plan::lower::interface::LowerServicePort;
use ryo_symbols::intern::interface::InternServicePort;

/// Configure the selected services once for all requests.
pub fn new<I>(
    lower: impl LowerServicePort,
    logical: impl LogicalProgramServicePort + Send + Sync,
    prepare: impl Prepare + Send,
    classifier: impl ClassificationServicePort,
    publisher: impl BindingMergeServicePort,
    dictionaries: impl InternServicePort<Instruments = I>,
    instruments: I,
) -> impl BindServicePort + SelectedServicePort
where
    I: Instruments,
{
    BindService::new(
        lower,
        logical,
        prepare,
        classifier,
        publisher,
        dictionaries,
        instruments,
    )
}
