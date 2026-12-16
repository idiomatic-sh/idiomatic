//! Bind materialized and literal set outputs to their selected worker.
use crate::kernels::concepts::rows_kernel::interface::RowsKernelServicePort;
use crate::kernels::concepts::union_kernel::interface::UnionKernelServicePort;
use crate::operator_catalog::collections::operators::union::types::UnionSource;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Open the operation selected for each kind of set output.
pub(crate) trait OutputBindingServicePort {
    /// State shared across writes on this worker.
    type Policy;
    /// Borrow the selected policy before lending the destination.
    fn output_policy(&self) -> &Self::Policy;
    /// Emit the already interned rows into the active writer.
    type Rows<'a, Writer>: RowsKernelServicePort + From<(&'a Self::Policy, &'a mut Writer)>
    where
        Self: 'a,
        Writer: RowWriteServicePort + 'a;
    /// Write aligned inputs and deduplicate them in the worker store.
    type Union<'a, 'table, S>: UnionKernelServicePort<Prepared = S::Prepared, Table = S::Table>
        + From<(
            &'a Self::Policy,
            &'a mut S,
            &'a [UnionSource<S::Reader<'table>>],
        )>
    where
        Self: 'a,
        'table: 'a,
        S: Tables + 'table;
}
