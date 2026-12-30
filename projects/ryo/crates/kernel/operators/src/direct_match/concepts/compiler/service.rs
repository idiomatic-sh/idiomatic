//! Compact pack compiler lowering `&[MatchPlan]` into a fused `DispatchTrie` `DirectProgram`.

use super::interface::CompilerServicePort;
#[cfg(test)]
use crate::direct_match::concepts::vm_search::schema::{
    ByteNeedles, CompiledMultiNeedle, SearchBuildError,
};
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::DirectProgram;
use instrumentation::{Instruments, PointName};
use ryo_language::GrammarClosure;
use ryo_plan::pattern_plan::types::MatchPlan;
use ryo_relations::description::types::ProviderCapabilities;
use ryo_table::table::types::Count;

mod classify;
mod clause;
mod clause_meta;
mod clause_semantic;
mod conditions;
mod dag_emit_vm;
mod dag_emit_vm_restore;
mod dag_emit_vm_tables;
mod dag_ir;
mod dag_ir_extract;
mod edge_order;
mod fused_dispatch;
mod fused_dispatch_hir;
mod fused_dispatch_literals;
mod fused_dispatch_patterns;
mod fused_dispatch_synth;
mod gates;
mod gates_fast_gate;
mod gates_needles;
mod gates_needles_facts;
mod ir_builders;
mod join_pushdown;
mod pack;
mod pack_finalize;
mod pack_prune;
mod pack_slots;
mod profile;
mod pushdown;
mod pushdown_facts;
mod pushdown_facts_ci_words;
mod regex_opt;
mod regex_opt_ci_words;
mod regex_opt_first_bytes;
mod regex_opt_screen;
mod scoped_guards;
mod screening;
mod screening_admit;
mod screening_admit_deltas;
mod screening_compact;
mod screening_facts;
mod screening_policy;
mod shape;
mod shape_validate;
mod shape_wrapper;
mod syntax_indep;
mod trie;
mod trie_select;
mod trie_select_fields;
mod trie_splits;
mod trie_splits_drain;
mod trie_splits_field;
mod trie_splits_regex_and_child;
mod trie_splits_root;
mod trie_splits_structural;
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

    fn compile_with_exports(
        &self,
        grammar: &[GrammarClosure],
        capabilities: ProviderCapabilities,
        plans: &[MatchPlan],
        extra_exported: &[Box<[Count]>],
    ) -> Result<DirectProgram, DirectCompileError> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                pack::compile_pack_with_exports(grammar, capabilities, plans, extra_exported)
            })
    }
}

#[cfg(test)]
pub(super) fn build_multi_needle_for_test(
    input: ByteNeedles<'_>,
) -> Result<CompiledMultiNeedle, SearchBuildError> {
    screening::build_multi_needle(input)
}
