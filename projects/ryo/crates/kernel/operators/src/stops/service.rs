//! Early emptiness uses already-established facts, without filling an unrequested relation.
use crate::compare::concepts::evaluation_binding::interface::EvaluationBindingServicePort;
use crate::compare::concepts::scalar_bindings::interface::ScalarBindingsServicePort;
use crate::compare::concepts::scalar_evaluation::interface::ScalarEvaluationServicePort;
use crate::compare::concepts::scalar_words::interface::ScalarWordsServicePort;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prefix::interface::PrefixServicePort;
use crate::run::types::FileBuffers;
use crate::stops::concepts::decision::service::DecisionService;
use crate::stops::concepts::sets::interface::SetsServicePort;
use crate::stops::concepts::sets_binding::interface::SetsBindingServicePort;
use crate::stops::interface::StopsServicePort;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
/// Static stop checks selected by the worker constructor.
#[derive(Clone, Debug)]
pub(super) struct StopsService<I, Prefix, E> {
    /// Observer supplied by the composition root.
    instruments: I,
    /// Selected evaluator shared with comparison and row execution.
    evaluation: E,
    /// Syntax worker selected by the caller.
    prefix: Prefix,
}
impl<I: Instruments, Prefix, E> ObservationServicePort for StopsService<I, Prefix, E> {
    type Kit = I;
    fn operation_observer(&self) -> &I {
        &self.instruments
    }
}
impl<I: Instruments, Prefix: PrefixServicePort, E: EvaluationBindingServicePort>
    StopsService<I, Prefix, E>
{
    /// Retain both caller-selected policies for each stop decision.
    pub(super) const fn new(evaluation: E, prefix: Prefix, instruments: I) -> Self {
        Self {
            instruments,
            evaluation,
            prefix,
        }
    }
}
impl<I, Prefix, E: EvaluationBindingServicePort> EvaluationBindingServicePort
    for StopsService<I, Prefix, E>
{
    fn evaluation<'a>(
        &'a self,
        words: &'a mut impl ScalarWordsServicePort,
    ) -> impl ScalarEvaluationServicePort + 'a {
        self.evaluation.evaluation(words)
    }
}
impl<S: Tables, I: Instruments, Prefix: PrefixServicePort, E> StopsServicePort<S>
    for StopsService<I, Prefix, E>
where
    E: EvaluationBindingServicePort + ScalarBindingsServicePort + Send + Sync,
{
    type Selection = E::Selection;
    type Prefix = Prefix;
    fn prefix(&self) -> &Self::Prefix {
        &self.prefix
    }

    type Decision<'a, P, R>
        = DecisionService<'a, I, Prefix, Self, S, P, R>
    where
        Self: 'a,
        S: 'a,
        P: PlanInputsServicePort<S> + 'a,
        R: FileResourcesServicePort + 'a;
}

impl<
    'a,
    S: Tables,
    I: Instruments,
    Prefix: PrefixServicePort,
    E: EvaluationBindingServicePort,
    P: PlanInputsServicePort<S>,
    R: FileResourcesServicePort,
>
    From<(
        &'a StopsService<I, Prefix, E>,
        &'a mut FileBuffers<S>,
        &'a P,
        &'a mut R,
    )> for DecisionService<'a, I, Prefix, StopsService<I, Prefix, E>, S, P, R>
{
    fn from(
        (owner, buffers, inputs, resources): (
            &'a StopsService<I, Prefix, E>,
            &'a mut FileBuffers<S>,
            &'a P,
            &'a mut R,
        ),
    ) -> Self {
        let start = owner
            .instruments
            .enter(crate::stops::constants::BIND.into());
        let decision = Self::new(
            &owner.instruments,
            &owner.prefix,
            owner,
            buffers,
            inputs,
            resources,
        );
        owner.instruments.leave(start, &[]);
        decision
    }
}
impl<S: Tables, I: Instruments, Prefix, E> SetsBindingServicePort<S>
    for StopsService<I, Prefix, E>
{
    fn sets<'a>(
        &'a self,
        buffers: &'a FileBuffers<S>,
        inputs: &'a impl PlanInputsServicePort<S>,
    ) -> impl SetsServicePort + 'a {
        crate::stops::concepts::sets::factory::new(&self.instruments, buffers, inputs)
    }
}
