//! Per-file requests contain only the graph, target node and query data.
use crate::operator_catalog::errors::OperatorFault;
use crate::prefix::types::PrefixResolution;
use crate::prepare::types::PreparedProgram;
use crate::run::types::NodeTable;
use crate::steps::types::PlanNodeId;
use crate::stops::types::StopAnswer;
use instrumentation::Instruments;
use ryo_table::table::types::CellWord;
use ryo_tree::tree_read::types::Presence;

/// A worker with its input provider and file resources borrowed for the same scope.
///
/// A request cannot swap out the bound file resources.
///
/// ```compile_fail,E0061
/// use ryo_operators::file_run::interface::FileSessionServicePort;
/// use ryo_operators::prepare::types::PreparedProgram;
/// use ryo_operators::steps::types::PlanNodeId;
/// fn change<F: FileSessionServicePort, R>(file: &mut F, plan: &PreparedProgram, node: PlanNodeId, other: &mut R) {
///     let _ = file.run(plan, node, other);
/// }
/// ```
pub trait FileSessionServicePort {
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
    /// Return the prefix table when available. A declined prefix (`PrefixResolution::Fallback`) leaves the physical kernel responsible.
    ///
    /// # Errors
    /// Returns a projection error if a hit cannot be represented.
    fn try_materialize(
        &mut self,
        program: &PreparedProgram,
        node: PlanNodeId,
    ) -> Result<PrefixResolution<NodeTable<Self::Table>>, OperatorFault>;
}

/// Binds an execution demand to the recorder chosen when the worker was opened.
pub trait FileRunServicePort {
    /// Recorder retained by the worker.
    type Kit: Instruments;
    /// The worker and its sessions use the same observer.
    fn observer(&self) -> &Self::Kit;
    /// Borrow a session without selecting another policy.
    type Session<'a, D>: FileSessionServicePort<Table = D::Table> + From<(&'a Self, D)> + 'a
    where
        Self: 'a,
        D: FileSessionServicePort + 'a;
}
