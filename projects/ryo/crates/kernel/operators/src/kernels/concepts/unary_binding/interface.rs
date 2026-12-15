//! Bind the worker, primary reader and destination once before dispatch.
/// Loan a worker to the current unary operation.
pub(crate) trait UnaryBindingServicePort {
    /// Borrow active file and table state together for this operation.
    fn unary<'scan, Source, File, Writer>(
        &'scan self,
        source: &'scan Source,
        file: &'scan mut File,
        writer: &'scan mut Writer,
    ) -> impl crate::kernels::concepts::unary::interface::UnaryServicePort<'scan, Writer = Writer> + 'scan
    where
        Source: ryo_table::table_read::interface::TableReadServicePort,
        File: crate::run::concepts::resources::interface::Resources,
        Writer: crate::operator_catalog::concepts::columns::interface::RowWriteServicePort;
}
