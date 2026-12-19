//! Lazy prefix operations over one active file.
use crate::operator_catalog::errors::OperatorFault;
use crate::prefix::types::PrefixResolution;
use crate::prepare::types::PreparedProgram;
use crate::run::types::NodeTable;
use crate::steps::types::PlanNodeId;
use ryo_tree::tree_read::types::Presence;

/// A file loan keeps speculative checks and materialization on the same worker.
pub trait PrefixFileServicePort {
    /// Physical table of the bound worker.
    type Table;
    /// Report whether the active matcher is provably empty within the speculative budget.
    fn probe_active_matcher(&mut self, program: &PreparedProgram, node: PlanNodeId) -> Presence;

    /// Return the resolved table, or decline to the ordinary kernel.
    ///
    /// # Errors
    /// Returns the projection fault if a selected hit cannot be represented.
    fn materialize_active_matcher(
        &mut self,
        program: &PreparedProgram,
        node: PlanNodeId,
    ) -> Result<PrefixResolution<NodeTable<Self::Table>>, OperatorFault>;
}
