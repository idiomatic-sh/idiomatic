//! Bind the evaluator, kernels, and stop policy before opening a run.
use super::concepts::evaluate;
use super::interface::RunServicePort;
use super::service::RunService;
use crate::compare::collections::functions::interface::ScalarFamily;
use crate::kernels::interface::KernelsServicePort;
use crate::stops::interface::Stops;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Share one evaluator between two physical stores with identical syntax and scalar policies.
pub fn new<S, U, K, T, I>(
    kernels: K,
    stops: T,
    instruments: I,
) -> impl RunServicePort<S, Prefix = <T as Stops<S>>::Prefix>
+ RunServicePort<U, Prefix = <T as Stops<S>>::Prefix>
where
    S: Tables,
    U: Tables,
    K: KernelsServicePort<S> + KernelsServicePort<U> + ScalarFamily,
    T: Stops<S>
        + Stops<U, Prefix = <T as Stops<S>>::Prefix>
        + ScalarFamily<Selection = K::Selection>,
    I: Instruments,
{
    let evaluator = evaluate::factory::new(instruments.clone());
    RunService::new(kernels, stops, evaluator, instruments)
}
