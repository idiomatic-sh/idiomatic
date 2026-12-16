//! Open a native worker's live borrow for one unary operation.
use crate::kernels::concepts::unary::interface::UnaryServicePort;
use crate::kernels::concepts::unary_binding::types::UnaryScratch;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;

/// The native worker and its disjoint scan inputs, released together on activation.
pub(crate) struct UnaryInputs<'a, Worker, Source, File, Writer> {
    /// Bound observer, grouping and graph policies.
    pub(crate) owner: &'a Worker,
    /// Opened primary table.
    pub(crate) source: &'a Source,
    /// Active file context.
    pub(crate) file: &'a mut File,
    /// Destination for this invocation.
    pub(crate) writer: &'a mut Writer,
    /// Exclusive scratch space for the selected operation.
    pub(crate) scratch: UnaryScratch<'a>,
}

/// Release the installed worker and the live scan as a single unit.
pub(crate) trait UnaryInputsServicePort<'scan> {
    /// Worker chosen at construction.
    type Worker: 'scan;
    /// Opened source table.
    type Source: 'scan;
    /// File resources for this invocation.
    type File: 'scan;
    /// Active destination.
    type Writer: RowWriteServicePort + 'scan;
    /// Transfer the exclusive inputs into the native operation.
    fn into_inputs(
        self,
    ) -> UnaryInputs<'scan, Self::Worker, Self::Source, Self::File, Self::Writer>;
}

/// Activation preserves the destination chosen when the table was opened.
pub(crate) trait UnaryLoanServicePort<'scan>: UnaryInputsServicePort<'scan> {
    /// Consume all of the borrowed inputs for the selected output mode.
    fn open(self) -> impl UnaryServicePort<'scan, Writer = Self::Writer> + 'scan;
}
