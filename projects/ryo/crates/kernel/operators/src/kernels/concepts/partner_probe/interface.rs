//! Resolve a partner while retaining suspended probes.
use crate::kernels::concepts::execute::schema::{
    ExecuteNodeDemand, KernelState, PairPartner, PairProbeOutcome, PairProbeState, RestrictedTable,
    SubgraphDescent,
};
use crate::kernels::concepts::partition_binding::schema::PartitionEntry;
use crate::operator_catalog::collections::operators::select::types::Selection;
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::types::BoundNode;
use crate::steps::types::SourceOrdinal;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Resolve a partner while retaining suspended probes.
pub(in crate::kernels) trait PartnerProbeServicePort<'r, Store: Tables + 'r, I: Instruments> {
    /// Execute the restricted boundary `Select` of a closed partition-keyed subgraph.
    fn run_partition_entry_select(
        &mut self,
        entry: &PartitionEntry<'_>,
        filtered_source: &Store::Table,
    ) -> Result<RestrictedTable<Store::Table>, OperatorFault>;
    /// Restrict and install the boundary `Select` entry of a closed partition-keyed subgraph.
    fn descend_partition_subgraph(
        &mut self,
        probe: &mut PairProbeState<'r, Store>,
        descent: SubgraphDescent<Store>,
        entry: PartitionEntry<'r>,
    ) -> Result<ExecuteNodeDemand, OperatorFault>;
    /// Advance iterative keyed partner restriction for a two-source `Call::Select`.
    fn advance_pair_probe(
        &mut self,
        probe: &mut PairProbeState<'r, Store>,
    ) -> Result<PairProbeOutcome<Store::Table>, OperatorFault>;
    /// Attempt or resume keyed restriction of a derived partner node for a two-source `Select`.
    fn try_select_pair_probe(
        &mut self,
        node: &'r BoundNode,
        select: &Selection,
        partner: SourceOrdinal,
        kept_ord: SourceOrdinal,
        state: &mut KernelState<'r, Store, I>,
    ) -> Result<PairProbeOutcome<Store::Table>, OperatorFault>;
    /// Resolve the non-native pair partner reader via bucket scan, heavy partition probe, or pull.
    fn resolve_pair_partner(
        &mut self,
        node: &'r BoundNode,
        select: &Selection,
        partner: SourceOrdinal,
        state: &mut KernelState<'r, Store, I>,
    ) -> Result<PairPartner<'r, Store>, OperatorFault>;
}
