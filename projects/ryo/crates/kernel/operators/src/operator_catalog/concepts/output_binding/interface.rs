//! Bind materialized and literal set outputs to their selected worker.
use crate::kernels::concepts::base_kernel::interface::BaseKernelServicePort;
use crate::kernels::concepts::rows_kernel::interface::RowsKernelServicePort;
use crate::kernels::concepts::union_kernel::interface::UnionKernelServicePort;
use crate::operator_catalog::collections::operators::union::types::UnionSource;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::run::types::FileBuffers;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Open the operation selected for each kind of set output.
pub trait OutputBindingServicePort {
    /// State shared across writes on this worker.
    type OutputPolicy;
    /// Borrow the selected policy before lending the destination.
    fn output_policy(&self) -> &Self::OutputPolicy;
    /// Publish a single ready relation through the active store.
    type Base: BaseOutput<Self::OutputPolicy>;
    /// Emit the interned literals into the active writer.
    type Rows: RowsOutput<Self::OutputPolicy>;
    /// Write aligned inputs and deduplicate them in the worker store.
    type Union: UnionOutput<Self::OutputPolicy>;
}

/// Select a borrowed base writer for each destination without opening it yet.
pub trait BaseOutput<I> {
    /// This operation borrows the configured observer and the current destination.
    type Writer<'a, S>: BaseKernelServicePort<Table = S::Table>
        + From<(&'a I, &'a mut FileBuffers<S>)>
    where
        I: 'a,
        S: Tables + 'a;
}

/// Select a literal writer for each destination without opening it yet.
pub trait RowsOutput<I> {
    /// This operation borrows the configured observer and the current destination.
    type Writer<'a, Writer>: RowsKernelServicePort + From<(&'a I, &'a mut Writer)>
    where
        I: 'a,
        Writer: RowWriteServicePort + 'a;
}

/// Select a borrowed union writer for each destination without opening it yet.
pub trait UnionOutput<I> {
    /// This operation borrows the configured observer and the current destination.
    type Writer<'a, 'table, S>: UnionKernelServicePort<Prepared = S::Prepared, Table = S::Table>
        + From<(&'a I, &'a mut S, &'a [UnionSource<S::Reader<'table>>])>
    where
        I: 'a,
        'table: 'a,
        S: Tables + 'table;
}
