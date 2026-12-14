//! Collect physical provider demands from reachable inputs.
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::types::{LogicalProgram, PreparedProgram};
use crate::steps::types::PlanNodeId;
use rustc_hash::FxHashMap;

/// Resolve the input columns needed by emitted rules.
pub(in crate::prepare) trait DemandCollection {
    /// Traverse demanded predecessors independently for each rule without allocating dense rule IDs.
    fn collect_demands(
        &self,
        graph: &mut PreparedProgram,
        logical: &LogicalProgram<'_>,
        admission_faults: &FxHashMap<PlanNodeId, OperatorFault>,
    ) -> Result<(), OperatorFault>;
}
