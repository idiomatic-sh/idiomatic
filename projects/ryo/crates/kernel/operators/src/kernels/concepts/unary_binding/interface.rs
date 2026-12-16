//! Bind the worker, primary reader and destination once before dispatch.
use super::types::{UnaryContext, UnaryScratch, UnaryStep};
use crate::file_resources::interface::FileResourcesServicePort;
use crate::operator_catalog::concepts::columns::interface::RowWriteServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::RenderSyntaxArguments;
use ryo_table::table::schema::Shape;
use ryo_table::table_read::interface::TableReadServicePort;
use ryo_table::table_write::interface::TableWriteServicePort;
/// Loan a worker to the current unary operation.
pub trait UnaryBindingServicePort {
    /// Borrow active file and table state together for this operation.
    fn unary<'scan, Source, File, Writer>(
        &'scan self,
        source: &'scan Source,
        file: &'scan mut File,
        writer: &'scan mut Writer,
        scratch: UnaryScratch<'scan>,
    ) -> impl UnaryDispatchServicePort<Writer = Writer> + 'scan
    where
        Source: TableReadServicePort,
        File: FileResourcesServicePort,
        Writer: RowWriteServicePort;
}

/// A single dispatch bound to the worker, source, file, destination and scratch.
pub trait UnaryDispatchServicePort: Sized {
    /// The bound destination.
    type Writer: RowWriteServicePort;

    /// Render the syntax column of the active source.
    ///
    /// # Errors
    /// Returns any renderer or output failure.
    fn render(self, args: &RenderSyntaxArguments, shape: &Shape) -> Result<(), OperatorFault>
    where
        Self::Writer: TableWriteServicePort;

    /// Append or reorder whole columns on an eager destination.
    ///
    /// # Errors
    /// Returns a binding or output failure.
    fn columns(self, step: UnaryStep<'_>, shape: &Shape) -> Result<(), OperatorFault>
    where
        Self::Writer: TableWriteServicePort;

    /// Produce rows from the bound source.
    ///
    /// # Errors
    /// Returns any evaluation failure before publication.
    fn rows(self, step: UnaryStep<'_>, context: &UnaryContext<'_>) -> Result<(), OperatorFault>;
}
