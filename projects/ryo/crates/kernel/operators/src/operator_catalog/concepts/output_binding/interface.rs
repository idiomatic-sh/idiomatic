//! Bind materialized and literal set outputs to their selected worker.
use crate::frame_owner::types::FrameLoan;
use crate::kernels::concepts::base_kernel::interface::BaseKernelServicePort;
use crate::kernels::concepts::rows_kernel::interface::RowsKernelServicePort;
use crate::kernels::concepts::union_kernel::interface::UnionKernelServicePort;
use crate::operator_catalog::collections::operators::union::types::UnionSource;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::run::types::FileBuffers;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// The observer and writer selections retained together on one worker.
/// Custom writers borrow these selections through the binding. Construct the binding
/// with [the factory](super::factory::new) so the observer and selections travel together.
///
/// ```compile_fail,E0639
/// use ryo_operators::operator_catalog::concepts::output_binding::interface::OutputPolicies;
/// fn bypass<I, B, R, U>(observer: I, base: B, rows: R, union: U) -> OutputPolicies<I, B, R, U> {
///     OutputPolicies { observer, base, rows, union }
/// }
/// ```
#[non_exhaustive]
#[derive(Clone, Debug)]
pub struct OutputPolicies<I, B, R, U> {
    /// The caller’s observer is available to all three writers.
    pub observer: I,
    /// Publication policy for an already materialized relation.
    pub base: B,
    /// Writer for bound symbol literals.
    pub rows: R,
    /// Deduplication and projection policy for ordered inputs.
    pub union: U,
}

/// Open the operation selected for each kind of set output.
pub trait OutputBindingServicePort {
    /// State shared across writes on this worker.
    type OutputPolicy;
    /// Borrow the selected policy before lending the destination.
    fn output_policy(&self) -> &Self::OutputPolicy;
    /// Publish a single ready relation through the active store.
    type Base: BaseOutputServicePort<Self::OutputPolicy>;
    /// Emit the interned literals into the active writer.
    type Rows: RowsOutputServicePort<Self::OutputPolicy>;
    /// Write aligned inputs and deduplicate them in the worker store.
    type Union: UnionOutputServicePort<Self::OutputPolicy>;
}

/// Select a borrowed base writer for each destination without opening it yet.
pub trait BaseOutputServicePort<I> {
    /// This operation borrows the configured observer and the current destination.
    type Writer<'a, S>: BaseKernelServicePort<Table = S::Table>
        + From<(&'a I, FrameLoan<&'a mut FileBuffers<S>>)>
    where
        I: 'a,
        S: Tables + 'a;
}

/// Select a literal writer for each destination without opening it yet.
pub trait RowsOutputServicePort<I> {
    /// This operation borrows the configured observer and the current destination.
    type Writer<'a, Writer>: RowsKernelServicePort + From<(&'a I, &'a mut Writer)>
    where
        I: 'a,
        Writer: RowWriteServicePort + 'a;
}

/// Select a borrowed union writer for each destination without opening it yet.
pub trait UnionOutputServicePort<I> {
    /// This operation borrows the configured observer and the current destination.
    type Writer<'a, 'table, S>: UnionKernelServicePort<Prepared = S::Prepared, Table = S::Table>
        + From<(&'a I, &'a mut S, &'a [UnionSource<S::Reader<'table>>])>
    where
        I: 'a,
        'table: 'a,
        S: Tables + 'table;
}
