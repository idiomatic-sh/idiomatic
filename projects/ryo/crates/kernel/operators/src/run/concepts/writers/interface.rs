//! Bind a worker store to one physical or logical output.
use crate::run::concepts::worker_output::interface::WorkerOutputServicePort;
use instrumentation::Instruments;
use ryo_table::table::types::RowCount;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Select how the worker opens prepared outputs throughout a request.
pub trait WritersServicePort {
    /// Recorder installed once for the worker.
    type Kit: Instruments;
    /// Attribute publication to the same worker across consecutive store loans.
    fn observer(&self) -> &Self::Kit;
    /// Each writer borrows the selected policy, active store and prepared shape until publication.
    type Writer<'a, S>: WorkerOutputServicePort<Table = S::Table>
        + From<(&'a Self, &'a mut S, &'a S::Prepared, RowCount)>
        + 'a
    where
        Self: 'a,
        S: Tables + 'a;
}
