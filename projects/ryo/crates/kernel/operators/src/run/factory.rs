//! Bind the evaluator, kernels, and stop policy before opening a run.
use super::concepts::evaluate;
use super::interface::RunServicePort;
use super::service::RunService;
use crate::compare::collections::functions::interface::ScalarFamily;
use crate::kernels::interface::KernelsServicePort;
use crate::stops::interface::Stops;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Bind a worker-local store to the selected kernel, stop policy, and recorder.
pub fn new<S, K, T, I>(
    kernels: K,
    stops: T,
    store: S,
    instruments: I,
) -> impl RunServicePort<S, Prefix = T::Prefix>
where
    S: Tables,
    K: KernelsServicePort<S> + ScalarFamily,
    T: Stops<S> + ScalarFamily<Selection = K::Selection>,
    I: Instruments,
{
    let evaluator = evaluate::factory::new(instruments.clone());
    RunService::new(kernels, stops, store, evaluator, instruments)
}
