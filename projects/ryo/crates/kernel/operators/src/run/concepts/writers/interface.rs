//! Bind a worker store to one physical or logical output.
use crate::run::concepts::worker_output::interface::WorkerOutputServicePort;
use ryo_table::table::types::RowCount;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Select how the worker opens prepared outputs throughout a request.
pub trait WritersServicePort {
    /// Lend one output from the active store for the lifetime of this kernel.
    fn output<'a, S>(
        &'a self,
        store: &'a mut S,
        shape: &'a S::Prepared,
        room: RowCount,
    ) -> impl WorkerOutputServicePort<Table = S::Table> + 'a
    where
        S: Tables;
}
