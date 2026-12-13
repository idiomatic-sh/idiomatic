//! Read the results and counters of the current worker.

use crate::prepare::types::PlanNodeId;
use crate::run::types::{NodeRows, NodeTable, RunCounts};
use ryo_table::Tables;

/// Read the results and counters of the current worker.
pub trait WorkerResults<S: Tables> {
    /// The observed worker counters, independent of the installed instruments.
    fn counts(&self) -> RunCounts;
    /// Retrieve the current result with a borrowed view; distinguish zero rows from an unrequested node.
    fn rows(&self, node: PlanNodeId) -> NodeRows<'_, S>;
    /// Retain a shared handle to the node without copying cells.
    fn table(&self, node: PlanNodeId) -> NodeTable<S::Table>;
}
