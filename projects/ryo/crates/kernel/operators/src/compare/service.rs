//! Profiled `CompareServicePort` implementation composing compilation, SCC graph analysis, and hash-indexed execution.

use super::errors::{CompareCompileError, CompareExecError};
use super::interface::CompareServicePort;
use super::schema::{CompareHit, CompareProgram, ExtractProgram, RelationTable};
use instrumentation::{Instruments, PointName};
use ryo_language::GrammarClosure;
use ryo_language::walk::concepts::syntax_tree_provider::interface::ProviderCapabilities;
use ryo_plan::compare_plan::types::{ComparePlan, ExtractPlan};

mod compile;
mod compile_clause;
mod compile_expr;
mod compile_extract;
mod compile_extract_clause;
mod compile_join;
mod compile_liveness;
mod compile_pred;
mod eval;
mod eval_ops;
pub(super) mod exec;
mod exec_budget;
mod exec_clause;
mod exec_index;
mod exec_join;
mod exec_pred;
mod graph;

/// Profiled Stage-2 comparison compiler and executor.
pub(super) struct CompareService<I> {
    /// Exclusive measurement kit injected at construction.
    instruments: I,
}

impl<I: Instruments> CompareService<I> {
    /// Bind caller instrumentation into the comparison service.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> CompareServicePort for CompareService<I> {
    fn compile(&self, plans: &[ComparePlan]) -> Result<CompareProgram, CompareCompileError> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                compile::compile_compare_plans(plans)
            })
    }

    fn compile_extract_with_capabilities(
        &self,
        grammar: &[GrammarClosure],
        capabilities: ProviderCapabilities,
        plan: &ExtractPlan,
    ) -> Result<ExtractProgram, CompareCompileError> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                compile_extract::compile_extract_plan_with_capabilities(
                    grammar,
                    capabilities,
                    plan,
                    &self.instruments,
                )
            })
    }

    fn execute(
        &self,
        program: &CompareProgram,
        tables: &[RelationTable],
    ) -> Result<Vec<CompareHit>, CompareExecError> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                exec::execute_program(program, tables)
            })
    }
}
