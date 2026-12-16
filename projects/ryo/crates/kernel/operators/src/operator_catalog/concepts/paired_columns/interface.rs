//! The `paired_columns` contract.

use crate::kernels::concepts::composite_probe_binding::interface::CompositeProbeBindingServicePort;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::operator_catalog::errors::OperatorFault;
use instrumentation::Instruments;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::RowHit;
use ryo_table::table_columns::interface::TableColumnsServicePort;

/// Disjoint column and sink reborrows from the same paired step.
#[derive(Debug)]
pub struct PairIo<
    'a,
    'write,
    L: TableColumnsServicePort,
    R: TableColumnsServicePort,
    W: RowWriteServicePort,
    const N: usize,
> {
    /// Left reader in encounter order.
    pub left: &'a L,
    /// Right reader, which may provide an index.
    pub right: &'a R,
    /// Additional traversal sources in role order.
    pub related: [&'a R; N],
    /// Sink owned by this step.
    pub writer: &'write mut W,
}

/// Inspect the bound columns, match ordered groups or emit distinct membership results.
pub trait PairedColumnsServicePort<'scan, const N: usize> {
    /// Selected instruments.
    type Kit: Instruments + 'scan;
    /// Selected ordered pairing strategy.
    type Matcher: 'scan;
    /// Composite antijoin policy installed before opening either reader.
    type Probes: CompositeProbeBindingServicePort + 'scan;
    /// Borrow the worker policy independently of the mutable writer.
    fn probes(&self) -> &'scan Self::Probes;
    /// Outer input.
    type Left: TableColumnsServicePort + 'scan;
    /// Lookup input.
    type Right: TableColumnsServicePort + 'scan;
    /// Sink retained for the operation.
    type Writer: RowWriteServicePort;
    /// Instrument a complete operation including any nested membership pass.
    fn recorder(&self) -> &'scan Self::Kit;
    /// Use the worker's group matcher.
    fn matcher(&self) -> &'scan Self::Matcher;
    /// Lend disjoint access to the inputs and sink as a unit.
    fn active_pair(&mut self) -> PairIo<'scan, '_, Self::Left, Self::Right, Self::Writer, N>;
    /// Keep the first left row with the expected membership in the aligned right columns.
    ///
    /// # Errors
    /// Returns a fault if a column or row cannot be aligned across the two readers.
    fn copy_matching(
        &mut self,
        order: &[ColumnNumber],
        expected: RowHit,
    ) -> Result<(), OperatorFault>;
}
