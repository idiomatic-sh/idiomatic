//! Per-file requests contain only the graph, target node and query data.
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::types::PreparedProgram;
use crate::run::types::NodeTable;
use crate::steps::types::PlanNodeId;
use crate::stops::types::StopAnswer;
use ryo_table::table::types::CellWord;
use ryo_tree::tree_read::types::Presence;

/// A worker with its input provider and file resources borrowed for the same scope.
pub trait FileRunServicePort {
    /// Storage chosen by this worker.
    type Table;
    /// Evaluate the requested node on this file.
    ///
    /// # Errors
    /// Propagates failures from the requested operation or any producer it demands.
    fn run(&mut self, program: &PreparedProgram, node: PlanNodeId) -> Result<(), OperatorFault>;
    /// Evaluate an as-of selection without the excluded files, retaining the filtered output.
    ///
    /// # Errors
    /// Rejects non-as-of operations before modifying the active frame.
    fn as_of_excluding(
        &mut self,
        program: &PreparedProgram,
        node: PlanNodeId,
        excluded_files: &[CellWord],
    ) -> Result<(), OperatorFault>;
    /// Check for an early stop before demanding producers.
    fn stopped(&mut self, program: &PreparedProgram, node: PlanNodeId) -> StopAnswer;

    /// Evaluate any deferred prefix decision and report whether the node is known empty.
    fn is_known_empty(&mut self, program: &PreparedProgram, node: PlanNodeId) -> Presence;
    /// Return the prefix table when available. An absent table leaves the physical kernel responsible.
    ///
    /// # Errors
    /// Returns a projection error if a hit cannot be represented.
    fn try_materialize(
        &mut self,
        program: &PreparedProgram,
        node: PlanNodeId,
    ) -> Result<NodeTable<Self::Table>, OperatorFault>;
}
