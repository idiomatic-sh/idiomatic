//! Activate the selected stop policy over one open file.
use super::interface::DecisionServicePort;
use super::service::DecisionService;
use crate::compare::concepts::evaluation_binding::interface::EvaluationBindingServicePort;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prefix::interface::PrefixServicePort;
use crate::run::types::FileBuffers;
use crate::stops::concepts::sets_binding::interface::SetsBindingServicePort;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Borrow the policy, input providers and active frame together.
pub(crate) fn new<'a, S>(
    instruments: &'a impl Instruments,
    prefix: &'a impl PrefixServicePort,
    owner: &'a (impl EvaluationBindingServicePort + SetsBindingServicePort<S>),
    buffers: &'a mut FileBuffers<S>,
    inputs: &'a impl PlanInputsServicePort<S>,
    resources: &'a mut impl FileResourcesServicePort,
) -> impl DecisionServicePort + 'a
where
    S: Tables,
{
    DecisionService::new(instruments, prefix, owner, buffers, inputs, resources)
}
