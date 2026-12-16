//! Borrow one active worker and its file for a native read.
use crate::file_resources::interface::FileResourcesServicePort;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::run::concepts::native_rows::interface::NativeRowsServicePort;
use crate::run::types::FileBuffers;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Select the materializer before opening native input.
pub trait NativeTablesServicePort {
    /// Bind the active file and the store that will own the resulting temporary.
    fn bind<'a, S, P, R>(
        &'a self,
        buffers: &'a mut FileBuffers<S>,
        inputs: &'a P,
        resources: &'a mut R,
    ) -> impl NativeRowsServicePort<Table = S::Table> + 'a
    where
        S: Tables,
        P: PlanInputsServicePort<S>,
        R: FileResourcesServicePort;
}
