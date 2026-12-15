//! Bind the policies used for recursive producer requests.
use super::interface::RunDriverServicePort;
use super::service::RunDriverService;
use crate::compare::collections::functions::interface::ScalarFamily;
use crate::kernels::interface::KernelsServicePort;
use crate::run::concepts::evaluate::interface::EvaluateServicePort;
use crate::stops::interface::StopsServicePort;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Select recursive execution with the supplied kernel and stop policies.
pub fn new<S, K, T, E, I>(
    kernels: K,
    stops: T,
    evaluator: E,
    instruments: I,
) -> impl RunDriverServicePort<S, Prefix = T::Prefix>
where
    S: Tables,
    K: KernelsServicePort<S> + ScalarFamily,
    T: StopsServicePort<S> + ScalarFamily<Selection = K::Selection>,
    E: EvaluateServicePort + Sync,
    I: Instruments,
{
    RunDriverService::new(kernels, stops, evaluator, instruments)
}
