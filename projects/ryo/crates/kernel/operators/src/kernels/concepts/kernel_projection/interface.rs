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

/// Bind opened source readers to the current worker for a projection or restricted select.
pub(crate) trait KernelProjectionServicePort<Store: Tables>: Sized {
    /// Active projection policy and frame borrowed before binding opened source readers.
    type Policy<'a>
    where
        Self: 'a;
    /// Borrow the active projection policy and frame before binding source readers.
    fn projection_policy(&mut self) -> Self::Policy<'_>;
    /// Bound projection session carrying the opened source readers.
    type Session<'a, 't>: KernelProjectionSessionServicePort<Store>
        + From<(Self::Policy<'a>, &'a [Store::Reader<'t>])>
        + 'a
    where
        Self: 'a,
        Store: 't,
        't: 'a;
}

/// Complete a projection with the current worker over bound source readers.
pub(crate) trait KernelProjectionSessionServicePort<Store: Tables> {
    /// Run a restricted select for keyed antijoin probing over the bound source readers.
    fn finish_restricted_select(
        &mut self,
        probe: SelectProbe<'_, Store>,
        handles: &[OnceCell<Store::Table>],
    ) -> Result<Option<Store::Table>, OperatorFault>;
    /// Write and publish a select result over the bound `sources`, timing any probed band.
    fn finish_select_readers(
        &mut self,
        select: &Selection,
        args: &SelectArguments,
        bucketed: [Option<ColumnNumber>; 2],
        reaches: [KeyReach; 2],
    ) -> Result<KernelProgress, OperatorFault>;
}
