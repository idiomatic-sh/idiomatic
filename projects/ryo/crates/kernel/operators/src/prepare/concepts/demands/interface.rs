//! Collect physical provider demands from reachable inputs.
use crate::compare::types::PlanExpression;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::{OperatorCall, SelectArguments};
use crate::prepare::types::{LogicalProgram, PreparedProgram, StepScope, StepSummary, StepTest};
use crate::steps::types::PlanNodeId;
use rustc_hash::FxHashMap;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::schema::Shape;

/// Summarize each step and collect the input columns needed by emitted rules.
pub trait DemandsServicePort: Sync {
    /// Traverse demanded predecessors independently for each rule without allocating dense rule IDs.
    ///
    /// # Errors
    /// Returns a fault if a reachable producer or one of its inputs is missing.
    fn collect_demands(
        &self,
        graph: &mut PreparedProgram,
        logical: &LogicalProgram<'_>,
        admission_faults: &FxHashMap<PlanNodeId, OperatorFault>,
    ) -> Result<(), OperatorFault>;
    /// Retain conservative literal tests for screening an input before execution.
    fn tests(
        &self,
        select: &SelectArguments,
        shapes: &[&Shape],
        expr: &PlanExpression,
        symbols: &mut Dictionary,
        output: &mut Vec<StepTest>,
    );
    /// Summarize only facts representable by the public screen contract; the screen owns witness algebra.
    fn describe(
        &self,
        call: &OperatorCall,
        inputs: &[&Shape],
        output: &Shape,
        scope: StepScope,
        symbols: &mut Dictionary,
    ) -> StepSummary;
}
