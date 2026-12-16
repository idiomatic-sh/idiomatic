//! Choose the predicates and scalar vocabulary used for early emptiness.
use super::service::{DecisionFactory, DecisionService};
use crate::compare::concepts::evaluation_binding::interface::EvaluationBindingServicePort;
use crate::compare::concepts::scalar_bindings::interface::ScalarBindingsServicePort;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort as _;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prefix::interface::PrefixServicePort;
use crate::run::types::FileBuffers;
use crate::stop_file::interface::StopFileServicePort;
use crate::stops::concepts::sets_binding::interface::SetsBindingServicePort;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Retain the evaluator, read-only probes and observer across files.
pub fn new<E>(
    evaluation: E,
    sets: impl SetsBindingServicePort + Clone,
    instruments: impl Instruments,
) -> impl StopFileServicePort<Selection = E::Selection> + Clone
where
    E: EvaluationBindingServicePort + ScalarBindingsServicePort + Clone + Send + Sync,
{
    DecisionFactory::new(evaluation, sets, instruments)
}

impl<
    I: Instruments,
    E: EvaluationBindingServicePort + ScalarBindingsServicePort + Send + Sync,
    B: SetsBindingServicePort,
> StopFileServicePort for DecisionFactory<I, E, B>
{
    type Selection = E::Selection;
    type File<'a, Prefix, S, P, R>
        = DecisionService<'a, Prefix, I, E, B, S, P, R>
    where
        Self: 'a,
        Prefix: PrefixServicePort + 'a,
        S: Tables + 'a,
        P: PlanInputsServicePort<S> + 'a,
        R: FileResourcesServicePort + 'a;
}
impl<'a, Prefix, I: Instruments, E, B, S: Tables, P, R>
    From<(
        &'a DecisionFactory<I, E, B>,
        &'a Prefix,
        &'a mut FileBuffers<S>,
        &'a P,
        &'a mut R,
    )> for DecisionService<'a, Prefix, I, E, B, S, P, R>
{
    fn from(
        (owner, prefix, buffers, inputs, resources): (
            &'a DecisionFactory<I, E, B>,
            &'a Prefix,
            &'a mut FileBuffers<S>,
            &'a P,
            &'a mut R,
        ),
    ) -> Self {
        Self::new(
            owner.operation_observer(),
            &owner.evaluation,
            &owner.sets,
            prefix,
            buffers,
            inputs,
            resources,
        )
    }
}
