//! The `inputs` contract.

use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::types::Evaluation;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::run::concepts::input_reader::interface::InputReaderServicePort;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Resolve all producers with the worker's selected native reader and recorder.
pub trait InputsServicePort {
    /// Worker instrumentation shared with the borrowed reader.
    type Kit: Instruments;
    /// Retain the same observer for each acquired input.
    fn observer(&self) -> &Self::Kit;
    /// Borrow the active evaluation for the duration of one input acquisition.
    type Reader<'a, 'p, D, S, P, R>: InputReaderServicePort<'p, S>
        + From<(&'a Self, &'a mut Evaluation<'p, D, S, P, R>)>
        + 'a
    where
        Self: 'a,
        'p: 'a,
        D: 'p,
        S: Tables + 'p,
        P: PlanInputsServicePort<S> + 'p,
        R: FileResourcesServicePort + 'p;
}
