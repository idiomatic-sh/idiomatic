//! Final `DirectProgramBody` assembly from lowered clauses, tries, dispatch buckets, and screens.

use super::super::schema::{
    FinalizeInputs, KindClauseSets, RuleClassInputs, RuleClassification, TokenDispatchPair,
};
use super::super::types::FlatTokenBuckets;
use super::super::types::RawClauseIds;
use super::ir_builders;
use super::{fused_dispatch, pack_slots, scoped_guards, screening_admit, syntax_indep};
use crate::direct_match::concepts::compiler_screening::schema::{
    AdmitTableInputs, AdmitTables, FinishedScopedGuards,
};
use crate::direct_match::concepts::compiler_screening::types::BucketScope;
use crate::direct_match::concepts::compiler_vm::schema::ChunkStreamInputs;
use crate::direct_match::concepts::program_ir::schema::TokenRootPresence;
use crate::direct_match::concepts::vm_fused::schema::FusedBucket;
use crate::direct_match::concepts::vm_ir::schema::{ClauseFastGate, ClauseId};
use crate::direct_match::concepts::vm_trie::schema::ClauseSet;
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::{CompiledClause, DirectProgramBody};
use ryo_language::walk::concepts::syntax_tree::schema::SEMANTIC_SUMMARY_EMPTY;
use ryo_language::{Flag, KindBits};
use ryo_relations::table::types::Count;

impl FlatTokenBuckets {
    /// Appends `id` to every syntax kind bucket listed in `kinds`.
    fn push_kinds(&mut self, id: ClauseId, kinds: &[KindBits]) {
        for &kind in kinds {
            if let Some(bucket) = self.by_kind.get_mut(usize::from(u16::from(kind))) {
                bucket.push(id);
            }
        }
    }
}

/// Builds per-kind and wildcard flat token-root fused dispatch buckets.
fn build_flat_token_dispatch(
    clauses: &[CompiledClause],
    fast_gates: &[ClauseFastGate],
    max_kind: Count,
) -> Result<TokenDispatchPair, DirectCompileError> {
    let mut flat = FlatTokenBuckets {
        by_kind: vec![Vec::new(); max_kind.0],
        any: Vec::with_capacity(clauses.len()),
    };
    for (idx, clause) in clauses.iter().enumerate() {
        if let TokenRootPresence::Token(tr) = &clause.token_root
            && tr.flat_scope == Flag::Raised
        {
            if tr.kinds.is_empty() {
                flat.any.push(ClauseId(idx));
            } else {
                flat.push_kinds(ClauseId(idx), &tr.kinds);
            }
        }
    }
    let by_kind: Box<[FusedBucket]> = flat
        .by_kind
        .iter()
        .map(|bucket| {
            fused_dispatch::build_fused_bucket(
                clauses,
                fast_gates,
                bucket,
                BucketScope::KindIndexed,
            )
        })
        .collect::<Result<Box<[_]>, _>>()?;
    let any =
        fused_dispatch::build_fused_bucket(clauses, fast_gates, &flat.any, BucketScope::Unkinded)?;
    Ok(TokenDispatchPair { by_kind, any })
}

/// Builds per-kind and wildcard AST-owned (non-flat) token-root fused dispatch buckets.
fn build_node_token_dispatch(
    clauses: &[CompiledClause],
    fast_gates: &[ClauseFastGate],
    tok_by_kind: &[Vec<ClauseId>],
    any_tok: &[ClauseId],
) -> Result<TokenDispatchPair, DirectCompileError> {
    let by_kind: Box<[FusedBucket]> = tok_by_kind
        .iter()
        .map(|bucket| {
            fused_dispatch::build_fused_bucket(
                clauses,
                fast_gates,
                bucket,
                BucketScope::KindIndexed,
            )
        })
        .collect::<Result<Box<[_]>, _>>()?;
    let any =
        fused_dispatch::build_fused_bucket(clauses, fast_gates, any_tok, BucketScope::Unkinded)?;
    Ok(TokenDispatchPair { by_kind, any })
}

/// Converts a slice of `ClauseId`s into a `ClauseSet`, rejecting overflow loudly.
fn clause_set_from_ids(
    ids: impl Iterator<Item = ClauseId>,
) -> Result<ClauseSet, DirectCompileError> {
    let mut raw_ids = Vec::with_capacity(ids.size_hint().0);
    for id in ids {
        let Ok(raw) = u16::try_from(id.0) else {
            return Err(DirectCompileError::InvalidCapture);
        };
        raw_ids.push(raw);
    }
    Ok(ir_builders::build_clause_set(RawClauseIds(raw_ids)))
}

/// Builds the three per-kind clause-set bitmasks used by `screening_admit`.
fn build_kind_clause_sets(
    emit_by_kind: &[Vec<ClauseId>],
    clauses: &[CompiledClause],
) -> Result<KindClauseSets, DirectCompileError> {
    let all: Box<[ClauseSet]> = emit_by_kind
        .iter()
        .map(|bucket| clause_set_from_ids(bucket.iter().copied()))
        .collect::<Result<Box<[_]>, _>>()?;
    let token: Box<[ClauseSet]> = emit_by_kind
        .iter()
        .map(|bucket| {
            clause_set_from_ids(bucket.iter().copied().filter(|&id| {
                clauses
                    .get(id.0)
                    .is_some_and(|clause| clause.root_needs_tokens == Flag::Raised)
            }))
        })
        .collect::<Result<Box<[_]>, _>>()?;
    let reuse_tok: Box<[ClauseSet]> = emit_by_kind
        .iter()
        .map(|bucket| {
            clause_set_from_ids(bucket.iter().copied().filter(|&id| {
                clauses
                    .get(id.0)
                    .is_some_and(|clause| clause.reuses_root_tokens == Flag::Raised)
            }))
        })
        .collect::<Result<Box<[_]>, _>>()?;
    Ok(KindClauseSets {
        all,
        token,
        reuse_tok,
    })
}

/// Collects ordinals of all clauses whose root element is a token root.
fn collect_token_root_clauses(clauses: &[CompiledClause]) -> Box<[ClauseId]> {
    clauses
        .iter()
        .enumerate()
        .filter_map(|(idx, cl)| {
            matches!(cl.token_root, TokenRootPresence::Token(_)).then_some(ClauseId(idx))
        })
        .collect()
}

/// Compute per-rule syntax-independence and chunk-streaming flags for the compiled pack.
fn classify_rules(inputs: &RuleClassInputs<'_>) -> RuleClassification {
    let syntax_independent = syntax_indep::compute_syntax_independent_rules(
        inputs.rule_count,
        inputs.clauses,
        &inputs.buckets.file_clauses,
        &inputs.buckets.line_clauses,
        &inputs.buckets.rule_exclude_clauses,
    );
    let chunk_streamable = syntax_indep::compute_chunk_streamable_rules(&ChunkStreamInputs {
        rule_count: inputs.rule_count,
        clauses: inputs.clauses,
        slot0_only_on_root: inputs.slot0_only_on_root,
        binding_root_clauses: &inputs.buckets.binding_root_clauses,
        file_clauses: &inputs.buckets.file_clauses,
        line_dispatch: &inputs.line_buckets.current,
        line_prev_dispatch: &inputs.line_buckets.prev,
        line_next_dispatch: &inputs.line_buckets.next,
        rule_exclude_clauses: &inputs.buckets.rule_exclude_clauses,
    });
    let any_semantic_summary = if inputs
        .clauses
        .iter()
        .any(|cl| cl.required_semantic != SEMANTIC_SUMMARY_EMPTY)
    {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    let has_anc_count_queries = if inputs
        .clauses
        .iter()
        .any(|cl| !cl.anc_count_queries.is_empty())
    {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    RuleClassification {
        syntax_independent,
        chunk_streamable,
        any_semantic_summary,
        has_anc_count_queries,
    }
}

/// Assemble the final `DirectProgramBody` from lowered clauses, built tries, and screens.
pub(super) fn finalize_program_body(
    inputs: FinalizeInputs,
) -> Result<DirectProgramBody, DirectCompileError> {
    let FinalizeInputs {
        rule_count,
        max_kind,
        mut clauses,
        fast_gates,
        buckets,
        built,
        direct_plans,
        resume_specs,
        slot0_only_on_root,
        screens,
        scoped_guards,
    } = inputs;
    let FinishedScopedGuards {
        guards: scoped_guards,
        kind_masks: scoped_guard_kind_masks,
    } = scoped_guards::finish_catalog(scoped_guards, max_kind);
    let kind_sets = build_kind_clause_sets(&buckets.emit_by_kind, &clauses)?;
    let AdmitTables {
        file_guard_groups,
        base_admit,
    } = screening_admit::build_admit_tables(&AdmitTableInputs {
        rule_count,
        clauses: &clauses,
        node_live: &built.node_live,
        emit_by_kind: &buckets.emit_by_kind,
        exclude_by_kind: &buckets.exclude_by_kind,
        kind_clause_sets: &kind_sets.all,
        kind_token_sets: &kind_sets.token,
        kind_reuse_tok_sets: &kind_sets.reuse_tok,
        binding_root_clauses: &buckets.binding_root_clauses,
    })?;
    let token_root_clauses = collect_token_root_clauses(&clauses);
    let spatial_sets = pack_slots::intern_spatial_sets(&mut clauses)?;
    let node_token = build_node_token_dispatch(
        &clauses,
        &fast_gates,
        &buckets.tok_by_kind,
        &buckets.any_tok,
    )?;
    let flat_token = build_flat_token_dispatch(&clauses, &fast_gates, max_kind)?;
    let line_buckets =
        fused_dispatch::build_line_dispatch(&clauses, &fast_gates, &buckets.line_clauses)?;
    let rule_class = classify_rules(&RuleClassInputs {
        rule_count,
        clauses: &clauses,
        slot0_only_on_root: &slot0_only_on_root,
        buckets: &buckets,
        line_buckets: &line_buckets,
    });
    let rule_exclude_clauses = buckets
        .rule_exclude_clauses
        .into_iter()
        .map(Vec::into_boxed_slice)
        .collect();
    Ok(DirectProgramBody {
        clauses: clauses.into_boxed_slice(),
        fast_gates,
        trie_arena: built.arena.into_boxed_slice(),
        direct_plans,
        resume_specs,
        leaf_overrides: Box::new([]),
        kind_tries: built.kind_tries,
        exclude_kind_tries: built.exclude_kind_tries,
        rule_exclude_clauses,
        binding_root_clauses: buckets.binding_root_clauses.into_boxed_slice(),
        any_semantic_summary: rule_class.any_semantic_summary,
        node_token_dispatch: node_token.by_kind,
        node_any_token_dispatch: node_token.any,
        flat_token_dispatch: flat_token.by_kind,
        flat_any_token_dispatch: flat_token.any,
        token_root_clauses,
        file_clauses: buckets.file_clauses.into_boxed_slice(),
        line_dispatch: line_buckets.current,
        line_prev_dispatch: line_buckets.prev,
        line_next_dispatch: line_buckets.next,
        spatial_sets,
        file_guard_groups,
        base_admit,
        directory_gate: screens.directory_gate,
        literal_screen: screens.literal_screen,
        regex_screen: screens.regex_screen,
        comment_grammar: screens.comment_grammar,
        syntax_independent_rules: rule_class.syntax_independent,
        rule_chunk_streamable: rule_class.chunk_streamable,
        has_anc_count_queries: rule_class.has_anc_count_queries,
        scoped_guards,
        scoped_guard_kind_masks: scoped_guard_kind_masks.0,
    })
}
