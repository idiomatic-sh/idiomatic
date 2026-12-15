//! Bind the worker, primary reader and destination once before dispatch.
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::unary::interface::UnaryServicePort;
use crate::operator_catalog::concepts::columns::interface::RowWriteServicePort;
use ryo_table::table_read::interface::TableReadServicePort;
/// Loan a worker to the current unary operation.
pub(crate) trait UnaryBindingServicePort {
    /// Borrow active file and table state together for this operation.
    fn unary<'scan, Source, File, Writer>(
        &'scan self,
        source: &'scan Source,
        file: &'scan mut File,
        writer: &'scan mut Writer,
    ) -> impl UnaryServicePort<'scan, Writer = Writer> + 'scan
    where
        Source: TableReadServicePort,
        File: FileResourcesServicePort,
        Writer: RowWriteServicePort;
}
