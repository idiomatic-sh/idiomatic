//! Collect physical provider demands from reachable inputs.
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::types::{LogicalProgram, PreparedProgram};
use crate::steps::types::PlanNodeId;
use rustc_hash::FxHashMap;

/// Summarize each step and collect the input columns needed by emitted rules.
pub(crate) trait DemandsServicePort {
    /// Traverse demanded predecessors independently for each rule without allocating dense rule IDs.
    fn collect_demands(
        &self,
        graph: &mut PreparedProgram,
        logical: &LogicalProgram<'_>,
        admission_faults: &FxHashMap<PlanNodeId, OperatorFault>,
    ) -> Result<(), OperatorFault>;
    /// Retain conservative literal tests for screening an input before execution.
    fn tests(
        &self,
        select: &crate::operator_catalog::types::SelectArguments,
        shapes: &[&ryo_table::table::schema::Shape],
        expr: &crate::compare::types::PlanExpression,
        symbols: &mut ryo_symbols::intern::types::Dictionary,
        output: &mut Vec<crate::prepare::types::StepTest>,
    ) where
        Self: crate::compare::concepts::select_binding::interface::SelectBindingServicePort;
    /// Summarize only facts representable by the public screen contract; the screen owns witness algebra.
    fn describe(
        &self,
        call: &crate::operator_catalog::types::OperatorCall,
        inputs: &[&ryo_table::table::schema::Shape],
        output: &ryo_table::table::schema::Shape,
        scope: crate::prepare::types::StepScope,
        symbols: &mut ryo_symbols::intern::types::Dictionary,
    ) -> crate::prepare::types::StepSummary
    where
        Self: crate::compare::concepts::select_binding::interface::SelectBindingServicePort;
}
