//! A worker-selected reader for each relation demand.
use crate::fact_reader::interface::FactReaderServicePort;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::frame_owner::types::FrameLoan;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::run::types::FileBuffers;
use crate::write_policy::interface::WritePolicyServicePort;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Retain one policy across recursive requests and borrow it for a single demand.
pub trait FactSelectionServicePort: Sync {
    /// Recorder for the first acquisition of each relation.
    type Kit: Instruments;
    /// Policy used when the provider is actually needed.
    type Writes: WritePolicyServicePort<Kit = Self::Kit>;
    /// Borrow the same write policy across cache misses.
    fn writes(&self) -> &Self::Writes;
    /// Borrow the recorder chosen alongside the worker.
    fn observer(&self) -> &Self::Kit;
    /// The frame and file are exclusive for the duration of the demand only.
    type Session<'a, S, P, R>: FactReaderServicePort<S>
        + From<(
            &'a Self,
            FrameLoan<&'a mut FileBuffers<S>>,
            &'a mut P,
            &'a mut R,
        )> + 'a
    where
        Self: 'a,
        S: Tables + 'a,
        P: PlanInputsServicePort<S> + 'a,
        R: FileResourcesServicePort + 'a;
}
