//! Early emptiness uses already-established facts, without filling an unrequested relation.
use crate::compare::concepts::expression_binding::interface::ExpressionBindingServicePort;
use crate::compare::concepts::glob_compiler::interface::GlobCompilerServicePort;
use crate::compare::concepts::glob_matching::interface::GlobMatchingServicePort;
use crate::compare::concepts::scalar_bindings::interface::ScalarBindingsServicePort;
use crate::compare::concepts::scalar_dispatch::interface::ScalarDispatchServicePort as _;
use crate::compare::concepts::scalar_selection::interface::ScalarSelectionServicePort;
use crate::compare::types::PredicateOutcome;
use crate::compare::types::{BoundComparison, Function};
use crate::file_resources::interface::FileResourcesServicePort;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prefix::interface::PrefixServicePort;
use crate::run::types::FileBuffers;
use crate::stops::concepts::decision::interface::DecisionServicePort;
use crate::stops::concepts::sets::interface::SetsServicePort;
use crate::stops::concepts::sets_binding::interface::SetsBindingServicePort;
use crate::stops::interface::StopsServicePort;
use instrumentation::Instruments;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
/// Static stop checks selected by the worker constructor.
#[derive(Clone, Debug)]
pub(super) struct StopsService<I, Prefix, Fns, G> {
    /// Observer supplied by the composition root.
    instruments: I,
    /// Scalar selection supplied by the caller for this worker.
    items: Fns,
    /// Compiler selected for single and list patterns.
    globs: G,
    /// Shared matcher for this worker.
    prefix: Prefix,
}
impl<
    I: Instruments,
    Prefix: PrefixServicePort,
    Fns: ScalarSelectionServicePort,
    G: GlobMatchingServicePort,
> ObservationServicePort for StopsService<I, Prefix, Fns, G>
{
    type Kit = I;
    fn operation_observer(&self) -> &I {
        &self.instruments
    }
}
impl<
    I: Instruments,
    Prefix: PrefixServicePort,
    Fns: ScalarSelectionServicePort,
    G: GlobMatchingServicePort,
> StopsService<I, Prefix, Fns, G>
{
    /// Observe each stop decision through the same worker recorder.
    pub(super) fn new(items: Fns, prefix: Prefix, globs: G, instruments: I) -> Self {
        Self {
            instruments,
            items,
            globs,
            prefix,
        }
    }
}
impl<
    S: Tables,
    I: Instruments,
    Prefix: PrefixServicePort,
    Fns: ScalarSelectionServicePort + Send + Sync,
    G: GlobMatchingServicePort + Send + Sync,
> StopsServicePort<S> for StopsService<I, Prefix, Fns, G>
{
    type Selection = <Self as ScalarBindingsServicePort>::Selection;
    type Prefix = Prefix;
    fn prefix(&self) -> &Self::Prefix {
        &self.prefix
    }

    fn for_file<'a, P, R>(
        &'a self,
        buffers: &'a mut FileBuffers<S>,
        inputs: &'a P,
        resources: &'a mut R,
    ) -> impl DecisionServicePort + 'a
    where
        P: PlanInputsServicePort<S>,
        R: FileResourcesServicePort,
    {
        let start = self.instruments.enter(crate::stops::constants::BIND.into());
        let decision = crate::stops::concepts::decision::factory::new(
            &self.instruments,
            &self.prefix,
            self,
            buffers,
            inputs,
            resources,
        );
        self.instruments.leave(start, &[]);
        decision
    }
}
impl<I, Prefix, Fns, G: GlobMatchingServicePort> GlobCompilerServicePort
    for StopsService<I, Prefix, Fns, G>
{
    fn glob_compiler(&self) -> &impl GlobMatchingServicePort {
        &self.globs
    }
}

impl<I, Prefix, Fns, G> ScalarBindingsServicePort for StopsService<I, Prefix, Fns, G> {
    type Selection = Fns;
    fn selected_functions(&self) -> &Fns {
        &self.items
    }
}

impl<
    I: Instruments,
    Prefix: PrefixServicePort,
    Fns: ScalarSelectionServicePort,
    G: GlobMatchingServicePort,
> ExpressionBindingServicePort for StopsService<I, Prefix, Fns, G>
{
    fn bind_expression(
        &self,
        function: Function,
        right: TextBytes<'_>,
    ) -> Result<BoundComparison, OperatorFault> {
        self.bind_literal(function, right)
    }
    fn evaluate_bound(
        &self,
        comparison: &BoundComparison,
        text: TextBytes<'_>,
    ) -> PredicateOutcome {
        crate::compare::service::holds(comparison, text)
    }
}

impl<S: Tables, I: Instruments, Prefix, Fns, G> SetsBindingServicePort<S>
    for StopsService<I, Prefix, Fns, G>
{
    fn sets<'a>(
        &'a self,
        buffers: &'a FileBuffers<S>,
        inputs: &'a impl PlanInputsServicePort<S>,
    ) -> impl SetsServicePort + 'a {
        crate::stops::concepts::sets::factory::new(&self.instruments, buffers, inputs)
    }
}
