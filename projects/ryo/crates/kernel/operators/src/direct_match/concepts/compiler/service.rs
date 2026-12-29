//! Compact pack compiler lowering `&[MatchPlan]` into a fused `DispatchTrie` `DirectProgram`.

use super::interface::CompilerServicePort;
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::DirectProgram;
use instrumentation::{Instruments, PointName};
use ryo_language::GrammarClosure;
use ryo_plan::pattern_plan::types::MatchPlan;
use ryo_relations::description::types::ProviderCapabilities;

mod classify;
mod clause;
mod conditions;
mod dag_emit_vm;
pub(super) mod dag_ir;
mod edge_order;
mod fused_dispatch;
mod gates;
mod gates_fast_gate;
mod join_pushdown;
pub(crate) mod pack;
mod profile;
mod pushdown;
mod pushdown_facts;
mod regex_opt;
pub(super) mod scoped_guards;
mod screening;
mod screening_admit;
mod screening_policy;
mod shape;
mod shape_validate;
mod syntax_indep;
mod trie;
mod trie_select;
mod trie_splits;
mod vm;
mod vm_analysis;
mod vm_edge;

/// Measured implementation of [`CompilerServicePort`].
pub(super) struct CompilerService<I> {
    /// Instrumentation sink measuring pack compilation latency.
    instruments: I,
}

impl<I: Instruments> CompilerService<I> {
    /// Create a new pack compiler service with the given instruments.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> CompilerServicePort for CompilerService<I> {
    fn compile_with_capabilities(
        &self,
        grammar: &[GrammarClosure],
        capabilities: ProviderCapabilities,
        plans: &[MatchPlan],
    ) -> Result<DirectProgram, DirectCompileError> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                pack::compile_pack(grammar, capabilities, plans)
            })
    }
}
