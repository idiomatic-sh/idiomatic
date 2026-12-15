//! Materialize visible positions of a native tree.
use super::schema::Projection;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::run::types::{FileBuffers, NativeExtent};
use ryo_table::{
    table::types::CellWord, worker_tables::interface::WorkerTablesServicePort as Tables,
};

/// Project native file input into worker-owned storage.
pub trait NativeTablesServicePort {
    /// Project only the requested physical columns. Text interning can borrow a decoded spelling from
    /// the tree. A source spelling crosses the two different borrows of `FileResourcesServicePort` in reusable scratch.
    ///
    /// # Errors
    /// Returns the materialization fault for unavailable tree data or invalid projection columns.
    fn materialize<S>(
        &self,
        buffers: &mut FileBuffers<S>,
        inputs: &impl PlanInputsServicePort<S>,
        resources: &mut impl FileResourcesServicePort,
        projection: Projection<'_>,
        extent: NativeExtent,
        file: CellWord,
    ) -> Result<S::Table, OperatorFault>
    where
        S: Tables;
}
