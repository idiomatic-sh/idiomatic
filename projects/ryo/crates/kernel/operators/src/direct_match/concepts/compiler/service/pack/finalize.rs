//! Final `DirectProgramBody` assembly from lowered clauses, tries, dispatch buckets, and screens.

use super::{
    KindBuckets, PackScreens, build_flat_token_dispatch, build_kind_clause_sets,
    build_node_token_dispatch, slots,
};
use crate::direct_match::concepts::compiler::service::dag_patch::PatchedDagTables;
use crate::direct_match::concepts::compiler::service::{
    fused_dispatch, screening_admit, syntax_indep,
};
use crate::direct_match::concepts::compiler::types::{AdmitTables, BuiltTries};
use crate::direct_match::concepts::vm_ir::schema::ClauseFastGate;
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::internal::{RegexScreen, RegexScreenEntry, TokenRootPresence};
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
    /// Patched direct-emit plans, resume specs, and multi-leaf overrides.
    pub(super) dag_tables: PatchedDagTables,
    /// Compiled pack-wide literal, regex, and comment screens.
    pub(super) screens: PackScreens,
}

/// Reports whether `regex_screen` contains at least one live `MinLineLen` entry.
fn regex_screen_has_min_line_len(regex_screen: &RegexScreen) -> Flag {
    match regex_screen {
        RegexScreen::Disabled => Flag::Lowered,
        RegexScreen::Patterns { entries, .. } => {
            if entries
                .iter()
                .any(|entry| matches!(entry, RegexScreenEntry::MinLineLen(_)))
            {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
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
        dag_tables,
        screens,
    } = inputs;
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
    let any_semantic_summary = if clauses
        .iter()
        .any(|cl| cl.required_semantic.is_empty() == Flag::Lowered)
    {
        Flag::Raised
    } else {
        Flag::Lowered
    };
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
    let syntax_independent_rules = syntax_indep::compute_syntax_independent_rules(
        rule_count,
        &clauses,
        &buckets.file_clauses,
        &buckets.line_clauses,
        &buckets.rule_exclude_clauses,
    );
    let has_anc_count_queries = if clauses.iter().any(|cl| !cl.anc_count_queries.is_empty()) {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    let has_min_line_len = regex_screen_has_min_line_len(&screens.regex_screen);
    Ok(DirectProgramBody {
        clauses: clauses.into_boxed_slice(),
        fast_gates,
        trie_arena: built.arena.into_boxed_slice(),
        direct_plans: dag_tables.direct_plans,
        resume_specs: dag_tables.resume_specs,
        leaf_overrides: dag_tables.leaf_overrides,
        kind_tries: built.kind_tries,
        exclude_kind_tries: built.exclude_kind_tries,
        rule_exclude_clauses: buckets
            .rule_exclude_clauses
            .into_iter()
            .map(Vec::into_boxed_slice)
            .collect(),
        binding_root_clauses: buckets.binding_root_clauses.into_boxed_slice(),
        any_semantic_summary,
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
        has_min_line_len,
        comment_grammar: screens.comment_grammar,
        syntax_independent_rules,
        has_anc_count_queries,
    })
}
