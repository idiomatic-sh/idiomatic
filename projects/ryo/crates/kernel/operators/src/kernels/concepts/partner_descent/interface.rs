//! Bind the restricted pair descent and its unwind frames.
use crate::kernels::concepts::execute::schema::{
    ExecuteNodeDemand, PairDescent, PairProbeState, PairUnwindStep, PartnerTableRef,
    RestrictedSelectFrame, RestrictedTable,
};
use crate::kernels::concepts::keyed::schema::SelectedKey;
use crate::kernels::concepts::selection_scan::types::SelectSpec;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::AntijoinArguments;
use crate::prepare::types::BoundNode;
use crate::steps::types::PlanNodeId;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Bind the restricted pair descent and its unwind frames.
pub(in crate::kernels) trait PartnerDescentServicePort<'r, Store: Tables + 'r> {
    /// Descend one `Form::Anti` node during two-source `Select` keyed partner restriction.
    fn descend_pair_anti(
        &mut self,
        probe: &mut PairProbeState<'r, Store>,
        descent: PairDescent<'r, Store>,
        anti_args: &'r AntijoinArguments,
    ) -> Result<ExecuteNodeDemand, OperatorFault>;
    /// Descend one two-source `Form::Select` node during `Select` keyed partner restriction.
    fn descend_pair_select(
        &mut self,
        probe: &mut PairProbeState<'r, Store>,
        descent: PairDescent<'r, Store>,
        sel_key: SelectedKey<'r>,
    ) -> Result<ExecuteNodeDemand, OperatorFault>;
    /// Execute one restricted derived two-source select frame into a temporary owned table.
    fn run_restricted_pair_table(
        &mut self,
        frame: RestrictedSelectFrame<'_>,
        spec: SelectSpec<'_>,
        filtered_source: &Store::Table,
        other: PartnerTableRef<'_, Store::Table>,
    ) -> Result<Store::Table, OperatorFault>;
    /// Unwind one `PendingPairFrame::Anti` frame, releasing its owned restricted tables.
    fn unwind_pair_anti(
        &mut self,
        id: PlanNodeId,
        node: &BoundNode,
        args: &AntijoinArguments,
        filtered_left: Store::Table,
        current: RestrictedTable<Store::Table>,
    ) -> Result<Store::Table, OperatorFault>;
    /// Unwind one `PendingPairFrame::Select` frame, releasing its owned restricted tables.
    fn unwind_pair_select(
        &mut self,
        frame: RestrictedSelectFrame<'_>,
        filtered_source: Store::Table,
        current: RestrictedTable<Store::Table>,
    ) -> Result<Store::Table, OperatorFault>;
    /// Unwind one top frame of `probe.stack`, returning `NeedNode` if a fallback input is absent.
    fn unwind_one_pair_frame(
        &mut self,
        probe: &mut PairProbeState<'r, Store>,
        current: RestrictedTable<Store::Table>,
    ) -> Result<PairUnwindStep<Store::Table>, OperatorFault>;
}
