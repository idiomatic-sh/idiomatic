//! Bind the evaluator, kernels, and stop policy before opening a run.
use super::interface::RunDriverServicePort;
use super::service::RunDriverService;
use crate::compare::collections::functions::interface::ScalarFamily;
use crate::kernels::interface::KernelsServicePort;
use crate::run::concepts::evaluate;
use crate::stops::interface::Stops;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Select recursive execution with the supplied kernel and stop policies.
pub fn new<S, K, T, I>(
    kernels: K,
    stops: T,
    instruments: I,
) -> impl RunDriverServicePort<S, Prefix = T::Prefix>
where
    S: Tables,
    K: KernelsServicePort<S> + ScalarFamily,
    T: Stops<S> + ScalarFamily<Selection = K::Selection>,
    I: Instruments,
{
    let evaluator = evaluate::factory::new(instruments.clone());
    RunDriverService::new(kernels, stops, evaluator, instruments)
}
