//! Final `DirectProgramBody` assembly from lowered clauses, tries, dispatch buckets, and screens.

use super::{
    KindBuckets, PackScreens, build_flat_token_dispatch, build_kind_clause_sets,
    build_node_token_dispatch, slots,
};
use crate::direct_match::concepts::compiler::service::scoped_guards::ScopedGuardTable;
use crate::direct_match::concepts::compiler::service::{
    fused_dispatch, screening_admit, syntax_indep,
};
use crate::direct_match::concepts::compiler::types::{AdmitTables, BuiltTries};
use crate::direct_match::concepts::vm_ir::schema::ClauseFastGate;
use crate::direct_match::concepts::vm_ir::trie::{DagResumeSpec, DirectPlan, LeafOverride};
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::internal::TokenRootPresence;
use crate::direct_match::schema::{ClauseId, CompiledClause, DirectProgramBody};
use ryo_language::Flag;
use ryo_table::table::types::Count;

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

/// Bundled inputs required to assemble the final `DirectProgramBody`.
pub(super) struct FinalizeInputs {
    /// Total number of compiled rules.
    pub(super) rule_count: usize,
    /// Maximum AST kind code across the pack.
    pub(super) max_kind: Count,
    /// Lowered per-clause bytecode and screening metadata.
    pub(super) clauses: Vec<CompiledClause>,
    /// Pre-matcher compact fast gates indexed by `ClauseId`.
    pub(super) fast_gates: Box<[ClauseFastGate]>,
    /// Partitioned kind and token dispatch buckets.
    pub(super) buckets: KindBuckets,
    /// Compiled `DispatchTrie` arena and liveness masks.
    pub(super) built: BuiltTries,
    /// Direct-emit slot-binding plans indexed by `plan_id`.
    pub(super) direct_plans: Box<[DirectPlan]>,
    /// Prefix-handoff resume specs indexed by `spec_id`.
    pub(super) resume_specs: Box<[DagResumeSpec]>,
    /// Flat arena of sorted `(cid, LeafOverride)` slices indexed by `MultiLeafData`.
    pub(super) leaf_overrides: Box<[(u16, LeafOverride)]>,
    /// Per-clause flag raised iff capture slot `0` is bound strictly on root node `0`.
    pub(super) slot0_only_on_root: Box<[Flag]>,
    /// Compiled pack-wide literal, regex, and comment screens.
    pub(super) screens: PackScreens,
    /// Pack-wide deduplicated table of hoisted closed ancestor guards.
    pub(super) scoped_guards: ScopedGuardTable,
}

/// Precomputed per-rule syntax-independence and chunk-streaming metadata tables.
struct RuleClassification {
    /// Per-rule syntax-independence flags for rejected files.
    syntax_independent: Box<[Flag]>,
    /// Per-rule chunk-streaming eligibility flags.
    chunk_streamable: Box<[Flag]>,
    /// Raised iff any clause requires semantic summary facts.
    any_semantic_summary: Flag,
    /// Raised iff any clause carries ancestor-count queries.
    has_anc_count_queries: Flag,
}

/// Compute per-rule syntax-independence and chunk-streaming flags for the compiled pack.
fn classify_rules(
    rule_count: usize,
    clauses: &[CompiledClause],
    slot0_only_on_root: &[Flag],
    buckets: &KindBuckets,
    line_buckets: &fused_dispatch::LineDispatchBuckets,
) -> RuleClassification {
    let syntax_independent = syntax_indep::compute_syntax_independent_rules(
        rule_count,
        clauses,
        &buckets.file_clauses,
        &buckets.line_clauses,
        &buckets.rule_exclude_clauses,
    );
    let chunk_streamable =
        syntax_indep::compute_chunk_streamable_rules(&syntax_indep::ChunkStreamInputs {
            rule_count,
            clauses,
            slot0_only_on_root,
            binding_root_clauses: &buckets.binding_root_clauses,
            file_clauses: &buckets.file_clauses,
            line_dispatch: &line_buckets.current,
            line_prev_dispatch: &line_buckets.prev,
            line_next_dispatch: &line_buckets.next,
            rule_exclude_clauses: &buckets.rule_exclude_clauses,
        });
    let any_semantic_summary = if clauses
        .iter()
        .any(|cl| cl.required_semantic.is_empty() == Flag::Lowered)
    {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    let has_anc_count_queries = if clauses.iter().any(|cl| !cl.anc_count_queries.is_empty()) {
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
        leaf_overrides,
        slot0_only_on_root,
        screens,
        scoped_guards,
    } = inputs;
    let (scoped_guards, scoped_guard_kind_masks) = scoped_guards.finish(max_kind);
    let kind_sets = build_kind_clause_sets(&buckets.emit_by_kind, &clauses);
    let AdmitTables {
        file_guard_groups,
        base_admit,
    } = screening_admit::build_admit_tables(&screening_admit::AdmitTableInputs {
        rule_count: Count(rule_count),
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
    let spatial_sets = slots::intern_spatial_sets(&mut clauses)?;
    let (node_token_dispatch, node_any_token_dispatch) = build_node_token_dispatch(
        &clauses,
        &fast_gates,
        &buckets.tok_by_kind,
        &buckets.any_tok,
    )?;
    let (flat_token_dispatch, flat_any_token_dispatch) =
        build_flat_token_dispatch(&clauses, &fast_gates, max_kind)?;
    let line_buckets =
        fused_dispatch::build_line_dispatch(&clauses, &fast_gates, &buckets.line_clauses)?;
    let rule_class = classify_rules(
        rule_count,
        &clauses,
        &slot0_only_on_root,
        &buckets,
        &line_buckets,
    );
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
        leaf_overrides,
        kind_tries: built.kind_tries,
        exclude_kind_tries: built.exclude_kind_tries,
        rule_exclude_clauses,
        binding_root_clauses: buckets.binding_root_clauses.into_boxed_slice(),
        any_semantic_summary: rule_class.any_semantic_summary,
        node_token_dispatch,
        node_any_token_dispatch,
        flat_token_dispatch,
        flat_any_token_dispatch,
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
        scoped_guard_kind_masks,
    })
}
