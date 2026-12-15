//! Collect physical provider demands from reachable inputs.
use crate::compare::concepts::binding_words::interface::BindingWordsServicePort;
use crate::compare::types::PlanExpression;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::{OperatorCall, SelectArguments};
use crate::prepare::types::{LogicalProgram, PreparedProgram, StepScope, StepSummary, StepTest};
use crate::steps::types::PlanNodeId;
use rustc_hash::FxHashMap;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::schema::Shape;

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
        select: &SelectArguments,
        shapes: &[&Shape],
        expr: &PlanExpression,
        symbols: &mut Dictionary,
        output: &mut Vec<StepTest>,
    ) where
        Self: BindingWordsServicePort;
    /// Summarize only facts representable by the public screen contract; the screen owns witness algebra.
    fn describe(
        &self,
        call: &OperatorCall,
        inputs: &[&Shape],
        output: &Shape,
        scope: StepScope,
        symbols: &mut Dictionary,
    ) -> StepSummary
    where
        Self: BindingWordsServicePort;
}
