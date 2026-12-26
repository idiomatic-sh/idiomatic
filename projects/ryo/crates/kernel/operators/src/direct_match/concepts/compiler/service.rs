//! Compact pack compiler lowering `&[MatchPlan]` into a fused `DispatchTrie` `DirectProgram`.

use super::interface::CompilerServicePort;
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::DirectProgram;
use instrumentation::{Instruments, PointName};
use ryo_language::GrammarClosure;
use ryo_plan::pattern_plan::types::MatchPlan;

mod clause;
mod conditions;
mod edge_order;
mod gates;
mod gates_fast_gate;
mod classify;
mod join_pushdown;
mod pack;
mod profile;
mod pushdown;
mod pushdown_facts;
mod regex_opt;
mod screening;
mod screening_admit;
mod screening_policy;
mod shape;
mod shape_validate;
mod trie;
mod trie_select;
mod trie_splits;
mod vm;
mod vm_analysis;
mod vm_edge;

pub(super) struct CompilerService<I> {
    instruments: I,
}

impl<I: Instruments> CompilerService<I> {
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> CompilerServicePort for CompilerService<I> {
    fn compile(
        &self,
        grammar: &[GrammarClosure],
        plans: &[MatchPlan],
    ) -> Result<DirectProgram, DirectCompileError> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                pack::compile_pack(grammar, plans)
            })
    }
}
