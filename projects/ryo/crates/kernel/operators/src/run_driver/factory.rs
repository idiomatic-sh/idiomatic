//! Bind the policies used for recursive producer requests.
use super::interface::RunDriverServicePort;
use super::service::RunDriverService;
use crate::fact_selection::interface::FactSelectionServicePort;
use crate::kernels::interface::KernelsServicePort;
use crate::run::concepts::node_publication::interface::NodePublicationServicePort;
use crate::stops::interface::StopsServicePort;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Select recursive execution with the supplied kernel and stop policies.
///
/// Matches the scalar selection type across the binder, evaluator and stop policy.
/// This type check cannot establish that two instances share a configuration. The
/// composition root is responsible for supplying clones of one configured selection.
///
/// ```compile_fail,E0271
/// use instrumentation::Off;
/// use ryo_operators::kernels::interface::KernelsServicePort;
/// use ryo_operators::scalar_selection;
/// use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// struct OtherSelection;
/// fn mismatched<Store: WorkerTablesServicePort, K: KernelsServicePort<Store, Selection = OtherSelection>>(kernels: K,prefix:impl ryo_operators::prefix::interface::PrefixServicePort) {
///     use ryo_operators::compare::concepts::{glob_matching, glob_pattern};
///     let patterns = glob_pattern::factory::new(Off);
///     let compiler = glob_matching::factory::new(Off, patterns);
///     let scalar = ryo_operators::compare::concepts::scalar_evaluation::factory::new(Off, scalar_selection::factory::new(Off));
///     let evaluation = ryo_operators::compare::concepts::evaluation_binding::factory::new(scalar, compiler, Off);
///     let sets = ryo_operators::stops::concepts::sets::factory::new(Off);
///     let decision = ryo_operators::stops::concepts::decision::factory::new(evaluation, sets, Off);
///     let stops = ryo_operators::stops::factory::new::<_, Store, _, _>(decision, prefix, &Off);
///     let _ = ryo_operators::run_driver::factory::new::<Store,_,_,_,_,_>(
///         kernels, stops, ryo_operators::run::concepts::node_publication::factory::new(Off, ryo_operators::run::concepts::worker_recipe::factory::new(Off, ryo_operators::run::concepts::writers::factory::new(Off))), ryo_operators::fact_selection::factory::new(Off, ryo_operators::write_policy::factory::new), Off,
///     );
/// }
/// ```
pub fn new<S, K, T, E, F, I>(
    kernels: K,
    stops: T,
    evaluator: E,
    facts: F,
    instruments: I,
) -> impl RunDriverServicePort<S, Prefix = T::Prefix, Facts = F>
where
    S: Tables,
    K: KernelsServicePort<S>,
    T: StopsServicePort<S, Selection = K::Selection>,
    E: NodePublicationServicePort + Sync,
    F: FactSelectionServicePort,
    I: Instruments,
{
    RunDriverService::new(kernels, stops, evaluator, facts, instruments)
}
