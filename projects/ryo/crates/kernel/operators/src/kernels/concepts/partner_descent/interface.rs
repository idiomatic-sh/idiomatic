//! Bind the restricted pair descent and its unwind frames.
use crate::kernels::concepts::execute::schema::PairProbeState;
use crate::kernels::concepts::selection_scan::types::SelectSpec;
use crate::kernels::schema::PairDescent;
use crate::kernels::schema::PairProbeOutcome;
use crate::kernels::schema::RestrictedSelectFrame;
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
    ) -> Result<Option<PlanNodeId>, OperatorFault>;
    /// Descend one two-source `Form::Select` node during `Select` keyed partner restriction.
    fn descend_pair_select(
        &mut self,
        probe: &mut PairProbeState<'r, Store>,
        descent: PairDescent<'r, Store>,
        sel_key: crate::kernels::concepts::keyed::schema::SelectedKey<'r>,
    ) -> Result<Option<PlanNodeId>, OperatorFault>;
    /// Execute one restricted derived two-source select frame into a temporary owned table.
    fn run_restricted_pair_table<'t>(
        &mut self,
        frame: RestrictedSelectFrame<'_>,
        spec: SelectSpec<'_>,
        filtered_source: &'t Store::Table,
        other_read: Store::Reader<'t>,
    ) -> Result<Store::Table, OperatorFault>
    where
        Store: 't;
    /// Unwind one `PendingPairFrame::Anti` frame, releasing its owned restricted tables.
    fn unwind_pair_anti(
        &mut self,
        id: PlanNodeId,
        node: &BoundNode,
        args: &AntijoinArguments,
        filtered_left: Store::Table,
        current: Option<Store::Table>,
    ) -> Result<Store::Table, OperatorFault>;
    /// Unwind one `PendingPairFrame::Select` frame, releasing its owned restricted tables.
    fn unwind_pair_select(
        &mut self,
        frame: RestrictedSelectFrame<'_>,
        filtered_source: Store::Table,
        current: Option<Store::Table>,
    ) -> Result<Store::Table, OperatorFault>;
    /// Unwind one top frame of `probe.stack`, returning `NeedNode` if a fallback input is absent.
    fn unwind_one_pair_frame(
        &mut self,
        probe: &mut PairProbeState<'r, Store>,
        current: Option<Store::Table>,
    ) -> Result<Option<PairProbeOutcome<Store::Table>>, OperatorFault>;
}
