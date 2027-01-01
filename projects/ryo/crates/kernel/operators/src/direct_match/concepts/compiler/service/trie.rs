//! Iterative stack-safe per-kind `DispatchTrie` builder consuming single-IR `DagAtom`s exhaustively.

use super::super::types::{DraftClause, TrieBuildState};
use super::{
    trie_select_fields, trie_splits, trie_splits_drain, trie_splits_regex_and_child,
    trie_splits_root, trie_splits_structural,
};
use crate::direct_match::concepts::compiler_dag_ir::schema::ClauseIr;
use crate::direct_match::concepts::compiler_trie::constants::{
    ARENA_INIT_CAP, MIN_HAS_BYTE_GROUP, MIN_HAS_BYTE_RARITY, USED_BINDING_READS_ZERO,
    USED_BINDING_VALUE_READS_ZERO, USED_EXPRESSION_PURE_ZERO, USED_FLOW_IMPLICIT_RETURN_ZERO,
    USED_FLOW_REACHABLE_ZERO, USED_HAS_SHADOWED, USED_NUMERIC_EXACT_ZERO, USED_STRING_ESCAPED_ZERO,
};
use crate::direct_match::concepts::compiler_trie::schema::{
    BuildStep, BuiltTries, Entry, SplitPlan, TriePackInputs, TrieWorklist,
};
use crate::direct_match::concepts::compiler_trie::types::{
    FactZeroSpec, NotInSplitKind, OwnedBuildCtx, SplitKind,
};
use crate::direct_match::concepts::vm_ir::schema::{TRIE_EMPTY, TrieId};
use crate::direct_match::errors::DirectCompileError;
use ryo_language::walk::concepts::syntax_tree::schema::SemanticEdge;
use ryo_language::{Count, FieldCode, Flag, SyntaxProperty};

/// Pure syntactic zero-valued fact split specifications tried before semantic splits.
const SYNTAX_FACT_ZERO_SPECS: [FactZeroSpec; 3] = [
    FactZeroSpec {
        property: SyntaxProperty::NumericExact,
        used_bit: USED_NUMERIC_EXACT_ZERO,
    },
    FactZeroSpec {
        property: SyntaxProperty::StringEscaped,
        used_bit: USED_STRING_ESCAPED_ZERO,
    },
    FactZeroSpec {
        property: SyntaxProperty::ExpressionPure,
        used_bit: USED_EXPRESSION_PURE_ZERO,
    },
];

/// Semantic zero-valued fact split specifications.
const SEMANTIC_FACT_ZERO_SPECS: [FactZeroSpec; 2] = [
    FactZeroSpec {
        property: SyntaxProperty::BindingReads,
        used_bit: USED_BINDING_READS_ZERO,
    },
    FactZeroSpec {
        property: SyntaxProperty::BindingValueReads,
        used_bit: USED_BINDING_VALUE_READS_ZERO,
    },
];

/// Flow-analysis zero-valued fact split specifications tried only after all cheaper splits.
const FLOW_FACT_ZERO_SPECS: [FactZeroSpec; 2] = [
    FactZeroSpec {
        property: SyntaxProperty::FlowReachable,
        used_bit: USED_FLOW_REACHABLE_ZERO,
    },
    FactZeroSpec {
        property: SyntaxProperty::FlowImplicitReturn,
        used_bit: USED_FLOW_IMPLICIT_RETURN_ZERO,
    },
];

/// Try mid-priority fact, semantic, parent-ascent, `HasByte`, and flow-zero splits.
fn choose_mid_split<'a>(
    entries: &[Entry<'a>],
    ctx: OwnedBuildCtx,
    inputs: &TriePackInputs<'_>,
    arena_len: Count,
) -> SplitPlan<'a> {
    for spec in SYNTAX_FACT_ZERO_SPECS {
        if let SplitPlan::Branch(branch) = trie_splits::plan_fact_zero_split(entries, ctx, spec) {
            return SplitPlan::Branch(branch);
        }
    }
    if let SplitPlan::Branch(branch) = trie_splits::plan_has_semantic_edge_split(
        entries,
        ctx,
        SemanticEdge::Shadowed,
        USED_HAS_SHADOWED,
    ) {
        return SplitPlan::Branch(branch);
    }
    for spec in SEMANTIC_FACT_ZERO_SPECS {
        if let SplitPlan::Branch(branch) = trie_splits::plan_fact_zero_split(entries, ctx, spec) {
            return SplitPlan::Branch(branch);
        }
    }
    if let SplitPlan::Branch(branch) = trie_splits::plan_fact_cmp_span_split(entries, ctx) {
        return SplitPlan::Branch(branch);
    }
    for kind in [
        SplitKind::QualifiedName,
        SplitKind::BindingTarget,
        SplitKind::BindingState,
        SplitKind::BindingKind,
        SplitKind::BindingAccess,
    ] {
        if let SplitPlan::Branch(branch) = trie_splits::plan_text_split(entries, ctx, kind) {
            return SplitPlan::Branch(branch);
        }
    }
    if let SplitPlan::Branch(branch) =
        trie_splits_structural::plan_parent_ascend_split(entries, ctx, inputs, arena_len)
    {
        return SplitPlan::Branch(branch);
    }
    if let SplitPlan::Branch(branch) = trie_splits_structural::plan_has_byte_split(
        entries,
        ctx,
        MIN_HAS_BYTE_GROUP,
        MIN_HAS_BYTE_RARITY,
    ) {
        return SplitPlan::Branch(branch);
    }
    for spec in FLOW_FACT_ZERO_SPECS {
        if let SplitPlan::Branch(branch) = trie_splits::plan_fact_zero_split(entries, ctx, spec) {
            return SplitPlan::Branch(branch);
        }
    }
    SplitPlan::Leaf
}

impl TrieBuildState {
    /// Try early syntactic splits (`Tag`, `Text`/`Op`, `NotInText`, `ParentKind`, `FirstByte`, `StaticName`, `NotIn`, uniform guards, `Field`, `ChildKind`).
    fn choose_early_split<'a>(
        &mut self,
        entries: &[Entry<'a>],
        ctx: OwnedBuildCtx,
        inputs: &TriePackInputs<'_>,
        used_fields: &[FieldCode],
    ) -> SplitPlan<'a> {
        if let SplitPlan::Branch(branch) = trie_splits_root::plan_tag_split(entries, ctx) {
            return SplitPlan::Branch(branch);
        }
        if let SplitPlan::Branch(branch) =
            trie_splits::plan_text_split(entries, ctx, SplitKind::Text)
        {
            return SplitPlan::Branch(branch);
        }
        if let SplitPlan::Branch(branch) = trie_splits::plan_text_split(entries, ctx, SplitKind::Op)
        {
            return SplitPlan::Branch(branch);
        }
        if let SplitPlan::Branch(branch) =
            trie_splits::plan_not_in_split(entries, ctx, NotInSplitKind::Text)
        {
            return SplitPlan::Branch(branch);
        }
        if let SplitPlan::Branch(branch) =
            trie_splits_root::plan_parent_kind_split(entries, ctx, inputs)
        {
            return SplitPlan::Branch(branch);
        }
        if let SplitPlan::Branch(branch) =
            trie_splits_structural::plan_first_byte_split(entries, ctx)
        {
            return SplitPlan::Branch(branch);
        }
        if let SplitPlan::Branch(branch) =
            trie_splits::plan_text_split(entries, ctx, SplitKind::StaticName)
        {
            return SplitPlan::Branch(branch);
        }
        if let SplitPlan::Branch(branch) =
            trie_splits::plan_not_in_split(entries, ctx, NotInSplitKind::StaticName)
        {
            return SplitPlan::Branch(branch);
        }
        if let SplitPlan::Branch(branch) =
            trie_splits::plan_not_in_split(entries, ctx, NotInSplitKind::StringDecoded)
        {
            return SplitPlan::Branch(branch);
        }
        if let SplitPlan::Branch(branch) =
            trie_splits_regex_and_child::plan_uniform_scoped_guards_split(
                entries,
                ctx,
                Count(self.arena.len()),
            )
        {
            return SplitPlan::Branch(branch);
        }
        if let SplitPlan::Branch(branch) =
            trie_splits::plan_field_split_step(self, entries, ctx, inputs, used_fields)
        {
            return SplitPlan::Branch(branch);
        }
        trie_splits_structural::plan_child_kind_split(entries, ctx, inputs)
    }

    /// Try tail splits (scoped guards, regex, child scan, exhaustive drain, second field pass, reset).
    fn choose_tail_split<'a>(
        &mut self,
        entries: &[Entry<'a>],
        ctx: OwnedBuildCtx,
        inputs: &TriePackInputs<'_>,
        used_fields: &[FieldCode],
        root_used_fields: &[FieldCode],
    ) -> SplitPlan<'a> {
        let arena_len = Count(self.arena.len());
        if let SplitPlan::Branch(branch) =
            trie_splits_regex_and_child::plan_any_scoped_guards_split(entries, ctx, arena_len)
        {
            return SplitPlan::Branch(branch);
        }
        if let SplitPlan::Branch(branch) =
            trie_splits_regex_and_child::plan_fact_regex_match_split(entries, ctx, arena_len)
        {
            return SplitPlan::Branch(branch);
        }
        if let SplitPlan::Branch(branch) =
            trie_splits_regex_and_child::plan_fact_regex_exclude_split(entries, ctx, arena_len)
        {
            return SplitPlan::Branch(branch);
        }
        if let SplitPlan::Branch(branch) =
            trie_splits_regex_and_child::plan_text_regex_match_split(entries, ctx, arena_len)
        {
            return SplitPlan::Branch(branch);
        }
        if let SplitPlan::Branch(branch) =
            trie_splits_regex_and_child::plan_text_regex_exclude_split(entries, ctx, arena_len)
        {
            return SplitPlan::Branch(branch);
        }
        if let SplitPlan::Branch(branch) =
            trie_splits_regex_and_child::plan_child_fact_scan_exists_split(entries, ctx, arena_len)
        {
            return SplitPlan::Branch(branch);
        }
        if let SplitPlan::Branch(branch) =
            trie_splits_regex_and_child::plan_child_fact_scan_absent_split(entries, ctx, arena_len)
        {
            return SplitPlan::Branch(branch);
        }
        if let SplitPlan::Branch(branch) =
            trie_splits_drain::plan_drain_remaining_dag_atom(entries, ctx)
        {
            return SplitPlan::Branch(branch);
        }
        if let SplitPlan::Branch(branch) =
            trie_splits::plan_field_split_step(self, entries, ctx, inputs, used_fields)
        {
            return SplitPlan::Branch(branch);
        }
        trie_splits_root::plan_reset_to_root(entries, ctx, inputs, root_used_fields)
    }

    /// Select the highest-priority split plan for `entries` under `ctx` (or `SplitPlan::Leaf`).
    fn choose_split_plan<'a>(
        &mut self,
        entries: &[Entry<'a>],
        ctx: OwnedBuildCtx,
        inputs: &TriePackInputs<'_>,
        used_fields: &[FieldCode],
        root_used_fields: &[FieldCode],
    ) -> SplitPlan<'a> {
        if let SplitPlan::Branch(branch) =
            self.choose_early_split(entries, ctx, inputs, used_fields)
        {
            return SplitPlan::Branch(branch);
        }
        if let SplitPlan::Branch(branch) =
            choose_mid_split(entries, ctx, inputs, Count(self.arena.len()))
        {
            return SplitPlan::Branch(branch);
        }
        self.choose_tail_split(entries, ctx, inputs, used_fields, root_used_fields)
    }
}

/// Finalize accumulated trie arena, per-kind root IDs, and text-indexing flags into [`BuiltTries`].
fn finalize_built_tries(
    state: TrieBuildState,
    results: &[TrieId],
    emit_len: Count,
    total_roots: Count,
) -> Result<BuiltTries, DirectCompileError> {
    if state.overflow == Flag::Raised || state.unconsumed_atom_bug == Flag::Raised {
        return Err(DirectCompileError::InvalidCapture);
    }
    let kind_tries: Box<[TrieId]> = match results.get(..emit_len.0) {
        Some(slice) => Box::from(slice),
        None => Box::new([]),
    };
    let exclude_kind_tries: Box<[TrieId]> = match results.get(emit_len.0..total_roots.0) {
        Some(slice) => Box::from(slice),
        None => Box::new([]),
    };
    let fully_text_indexed = state
        .fully_text_indexed
        .iter()
        .zip(&state.non_text_path)
        .map(|(&indexed, &non_text)| {
            if indexed == Flag::Raised && non_text == Flag::Lowered {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        })
        .collect();
    Ok(BuiltTries {
        arena: state.arena,
        node_live: state.node_live,
        kind_tries,
        exclude_kind_tries,
        fully_text_indexed,
        field_bindings: state.field_bindings,
        leaf_bindings: state.leaf_bindings,
    })
}

/// Builds fused emit and exclude dispatch tries for all syntax kinds in the pack from [`ClauseIr`].
pub(super) fn build_all_tries(
    drafts: &[DraftClause],
    clause_irs: &[ClauseIr],
    inputs: &TriePackInputs<'_>,
) -> Result<BuiltTries, DirectCompileError> {
    let clause_count = drafts.len();
    let emit_len = inputs.emit_by_kind.len();
    let total_roots = emit_len + inputs.exclude_by_kind.len();
    let mut state = TrieBuildState {
        arena: Vec::with_capacity(ARENA_INIT_CAP),
        node_live: Vec::with_capacity(ARENA_INIT_CAP),
        fully_text_indexed: vec![Flag::Lowered; clause_count],
        non_text_path: vec![Flag::Lowered; clause_count],
        field_bindings: Vec::with_capacity(ARENA_INIT_CAP),
        leaf_bindings: Vec::with_capacity(ARENA_INIT_CAP),
        overflow: Flag::Lowered,
        unconsumed_atom_bug: Flag::Lowered,
    };
    let mut work = TrieWorklist {
        steps: Vec::with_capacity(total_roots.max(ARENA_INIT_CAP)),
        results: vec![TRIE_EMPTY; total_roots],
        entry_buf: Vec::with_capacity(ARENA_INIT_CAP),
        used_field_nodes: Vec::with_capacity(ARENA_INIT_CAP),
        used_fields_scratch: Vec::with_capacity(16),
        root_used_fields_scratch: Vec::with_capacity(4),
    };
    trie_splits_root::seed_root_worklist(&mut work, drafts, clause_irs, inputs)?;
    while let Some(step) = work.steps.pop() {
        match step {
            BuildStep::Expand { entries, ctx, dest } => {
                if entries.len.0 == 0 {
                    trie_select_fields::write_result(&mut work.results, dest, TRIE_EMPTY);
                    continue;
                }
                trie_select_fields::prepare_used_fields(&mut work, ctx);
                let Some(slice) = work
                    .entry_buf
                    .get(entries.start.0..entries.start.0 + entries.len.0)
                else {
                    trie_select_fields::write_result(&mut work.results, dest, TRIE_EMPTY);
                    continue;
                };
                match state.choose_split_plan(
                    slice,
                    ctx,
                    inputs,
                    &work.used_fields_scratch,
                    &work.root_used_fields_scratch,
                ) {
                    SplitPlan::Leaf => {
                        let id = state.record_leaf(slice);
                        trie_select_fields::write_result(&mut work.results, dest, id);
                    }
                    SplitPlan::Branch(branch) => {
                        trie_select_fields::schedule_split_branch(
                            *branch,
                            dest,
                            inputs.binding_target_source,
                            &mut work,
                        );
                    }
                }
            }
            BuildStep::Assemble { pending, dest } => {
                let id = trie_splits_root::assemble_split_node(&mut state, pending, &work.results);
                trie_select_fields::write_result(&mut work.results, dest, id);
            }
            BuildStep::TruncateEntries { mark } => {
                trie_select_fields::truncate_entry_buf(&mut work, mark);
            }
        }
    }
    finalize_built_tries(state, &work.results, Count(emit_len), Count(total_roots))
}
