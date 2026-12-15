//! Complete a projection with the current worker.
use crate::kernels::concepts::execute::schema::KernelProgress;
use crate::kernels::concepts::keyed::schema::SelectProbe;
use crate::operator_catalog::collections::operators::select::types::Selection;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::SelectArguments;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::KeyReach;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::cell::OnceCell;

/// Complete a projection with the current worker.
pub(in crate::kernels) trait KernelProjectionServicePort<Store: Tables> {
    /// Run a restricted select for keyed antijoin probing over already-opened source readers.
    fn finish_restricted_select(
        &mut self,
        probe: SelectProbe<'_, Store>,
        readers: &[Store::Reader<'_>],
        handles: &[OnceCell<Store::Table>],
    ) -> Result<Option<Store::Table>, OperatorFault>;
    /// Write and publish a select result over opened `sources`, timing any probed band.
    fn finish_select_readers(
        &mut self,
        select: &Selection,
        args: &SelectArguments,
        sources: &[Store::Reader<'_>],
        bucketed: [Option<ColumnNumber>; 2],
        reaches: [KeyReach; 2],
    ) -> Result<KernelProgress, OperatorFault>;
}
