//! Forward the caller-selected components to the worker.
use crate::compare::concepts::evaluation_binding::interface::EvaluationBindingServicePort;
use crate::compare::concepts::expression_binding::interface::ExpressionBindingServicePort;
use crate::compare::concepts::scalar_bindings::interface::ScalarBindingsServicePort;
use crate::compare::concepts::scalar_evaluation::interface::ScalarEvaluationServicePort;
use crate::compare::concepts::scalar_selection::interface::ScalarSelectionServicePort;
use crate::compare::concepts::scalar_words::interface::ScalarWordsServicePort;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::prefix::interface::PrefixServicePort;
use crate::snapshot::interface::SnapshotServicePort;
use crate::worker::interface::WorkerServicePort;
use instrumentation::Instruments;

/// Forward both lazy constructors. The worker passes its recorder to the selected constructor.
///
/// ```compile_fail,E0061
/// let _ = ryo_operators::factory::new(instrumentation::Off);
/// ```
#[must_use = "select the worker operation"]
pub fn new<I, C, P, S, F>(recorder: I, codec: C, prefix: P) -> impl WorkerServicePort
where
    I: Instruments,
    C: FnOnce(I) -> S,
    P: FnOnce(I) -> F,
    S: SnapshotServicePort + Clone + Send + Sync,
    F: PrefixServicePort,
{
    crate::worker::factory::new(recorder, codec, prefix)
}

impl<Owner> EvaluationBindingServicePort for Owner
where
    Owner: ScalarBindingsServicePort + ObservationServicePort + ExpressionBindingServicePort,
    Owner::Selection: ScalarSelectionServicePort,
{
    fn evaluation<'a>(
        &'a self,
        words: &'a mut impl ScalarWordsServicePort,
    ) -> impl ScalarEvaluationServicePort + 'a {
        crate::compare::concepts::scalar_evaluation::factory::new(
            self.operation_observer(),
            self.selected_functions(),
            self,
            words,
        )
    }
}
