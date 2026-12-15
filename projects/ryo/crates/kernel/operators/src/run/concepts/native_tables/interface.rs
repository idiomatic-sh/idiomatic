//! Materialize visible positions of a native tree.
use super::schema::Projection;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::run::interface::PlanInputs;
use crate::run::types::{FileBuffers, NativeExtent};
use ryo_table::{
    table::types::CellWord, worker_tables::interface::WorkerTablesServicePort as Tables,
};

/// Project native file input into worker-owned storage.
pub(crate) trait NativeTablesServicePort {
    /// Project only the requested physical columns. Text interning can borrow a decoded spelling from
    /// the tree. A source spelling crosses the two different borrows of `FileResourcesServicePort` in reusable scratch.
    fn materialize<S>(
        &self,
        buffers: &mut FileBuffers<S>,
        inputs: &impl PlanInputs<S>,
        resources: &mut impl FileResourcesServicePort,
        projection: Projection<'_>,
        extent: NativeExtent,
        file: CellWord,
    ) -> Result<S::Table, OperatorFault>
    where
        S: Tables;
}
