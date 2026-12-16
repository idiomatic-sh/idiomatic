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
    /// Probe pending matchers within the configured speculative budget.
    fn is_known_empty(&mut self, program: &PreparedProgram, node: PlanNodeId) -> Presence;

    /// Return the resolved table, or decline to the ordinary kernel.
    ///
    /// # Errors
    /// Returns the projection fault if a selected hit cannot be represented.
    fn try_materialize(
        &mut self,
        program: &PreparedProgram,
        node: PlanNodeId,
    ) -> Result<PrefixResolution<NodeTable<Self::Table>>, OperatorFault>;
}
