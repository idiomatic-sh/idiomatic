//! Pure passive screening, line-gating, binding-group, and pass-setup helpers for `walk_pass`.

use super::super::types::{
    AdmittedBitset, DirectTokenEntry, LineLiveChunks, LiveGuards, PassScratch, PassSetup,
    SpatialMask,
};
use super::{guards, lines, local_helpers};
use crate::direct_match::concepts::binding_root::schema::{
    BindingFilterSummaryMask, BindingRootClause,
};
use crate::direct_match::concepts::program_ir::schema::{ClauseSpatialRef, TokenRootPresence};
use crate::direct_match::concepts::screener::constants::{KF_ACTIVE, KF_DESCEND};
use crate::direct_match::concepts::screener::types::{ActiveScreenView, TokenRootPlan};
use crate::direct_match::concepts::vm_ir::schema::{
    BitWord, ClauseId, KindFlagBits, LexicalNoNode, SourceBytes, TRIE_EMPTY, TrieId,
};
use crate::direct_match::schema::{CompiledClause, DirectProgram, FileScreenFlags};
use crate::direct_walk::schema::AncestorFrame;
use crate::walk_runner::types::{ActiveDispatch, WalkPhase};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::schema::{
    FileSemanticSummary, KindMask, NodeFacts, OperatorTag, SEMANTIC_SUMMARY_EMPTY,
};
use ryo_language::{ByteSpan, Count, FieldCode, Flag, KindBits, Offset};
use std::mem;

/// Look up the combined activity/descent flags for `kind`.
#[inline]
pub(super) fn kind_flag(
    active: ActiveScreenView<'_>,
    flags: FileScreenFlags,
    kind: KindBits,
) -> KindFlagBits {
    let kidx = usize::from(u16::from(kind));
    if let Some(&kf) = active.kind_flags.get(kidx) {
        return kf;
    }
    let desc_bit = if kidx < 1024 {
        flags
            .file_descend
            .0
            .get(kidx >> 6_u32)
            .is_some_and(|&word| (word & (1_u64 << (kidx & 63))) != 0)
    } else {
        flags.descend_unknown == Flag::Raised
    };
    KindFlagBits(if desc_bit { KF_DESCEND } else { 0_u8 })
}

/// Look up the active kind trie ID for `kidx` under `dispatch`.
#[inline]
pub(super) fn select_kind_trie(
    active: ActiveScreenView<'_>,
    kidx: Count,
    dispatch: ActiveDispatch,
) -> TrieId {
    if matches!(dispatch, ActiveDispatch::NodeOnly | ActiveDispatch::Both) {
        match active.effective_kind_trie.get(kidx.0) {
            Some(&tid) => tid,
            None => TRIE_EMPTY,
        }
    } else {
        TRIE_EMPTY
    }
}

/// Return `Flag::Raised` when Phase-2 exclude rule-hit span pruning skips `clause` at `span`.
#[inline]
pub(super) fn exclude_skips_node(
    active: ActiveScreenView<'_>,
    phase: WalkPhase,
    span: ByteSpan,
    clause: &CompiledClause,
) -> Flag {
    if matches!(phase, WalkPhase::Exclude)
        && clause.exclude_in_root == Flag::Raised
        && active.has_exclude_rule_hits == Flag::Raised
        && lines::span_contains_any_rule_hit(span, clause.rule, &active) == Flag::Lowered
    {
        return Flag::Raised;
    }
    Flag::Lowered
}

/// Test whether clause `cid` is currently admitted in `admitted_bits`.
#[inline]
pub(super) fn clause_bit_set(admitted_bits: &[BitWord], cid: ClauseId) -> Flag {
    if admitted_bits
        .get(cid.0 >> 6_u32)
        .is_some_and(|word| (word.0 & (1_u64 << (cid.0 & 63))) != 0)
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Compute the live scoped-guard bitmask and trigger `KindMask` for the current admitted pass.
pub(super) fn compute_pass_guards(
    active: ActiveScreenView<'_>,
    program: &DirectProgram,
) -> LiveGuards {
    guards::compute_live_guards(active.admitted_bits, &program.body)
}

/// Populate `active_lines` and compute per-pass walk flags and spatial collection mask.
pub(super) fn prepare_pass_setup(
    active: ActiveScreenView<'_>,
    flags: FileScreenFlags,
    program: &DirectProgram,
    phase: WalkPhase,
    token_plan: TokenRootPlan,
    active_lines: &mut Vec<ClauseId>,
) -> PassSetup {
    if local_helpers::fused_bucket_is_empty(&program.body.line_dispatch) == Flag::Lowered
        || local_helpers::fused_bucket_is_empty(&program.body.line_prev_dispatch) == Flag::Lowered
        || local_helpers::fused_bucket_is_empty(&program.body.line_next_dispatch) == Flag::Lowered
    {
        for cid in local_helpers::fused_bucket_clauses(&program.body.line_dispatch)
            .chain(local_helpers::fused_bucket_clauses(
                &program.body.line_prev_dispatch,
            ))
            .chain(local_helpers::fused_bucket_clauses(
                &program.body.line_next_dispatch,
            ))
        {
            if clause_bit_set(active.admitted_bits, cid) == Flag::Raised {
                active_lines.push(cid);
            }
        }
    }
    let spatial = if active_lines.is_empty() {
        SpatialMask {
            mask: KindMask::EMPTY,
            active: Flag::Lowered,
        }
    } else {
        lines::build_spatial_mask(program, active_lines)
    };
    let mut any_kind_active = Flag::Lowered;
    for &kf in active.kind_flags {
        if (kf.0 & KF_ACTIVE) != 0 {
            any_kind_active = Flag::Raised;
            break;
        }
    }
    let need_preorder = if token_plan.check_tokens == Flag::Raised
        || spatial.active == Flag::Raised
        || any_kind_active == Flag::Raised
    {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    let exclude_span_pruned =
        if matches!(phase, WalkPhase::Exclude) && active.has_exclude_hit_spans == Flag::Raised {
            Flag::Raised
        } else {
            Flag::Lowered
        };
    PassSetup {
        track_anc_counts: program.body.has_anc_count_queries,
        needs_ancestors: flags.file_needs_ancestors,
        exclude_span_pruned,
        spatial,
        need_preorder,
    }
}

/// Check whether a binding-root clause group has at least one admitted clause and passes summary pruning.
pub(super) fn binding_group_active(
    active: ActiveScreenView<'_>,
    group: &[BindingRootClause],
) -> Flag {
    let Some(first_br) = group.first() else {
        return Flag::Lowered;
    };
    let summary_bit = BindingFilterSummaryMask::from(first_br.filter).0;
    if summary_bit != SEMANTIC_SUMMARY_EMPTY
        && matches!(
            active.last_semantic_summary,
            FileSemanticSummary::Supported(summary) if (summary & summary_bit) != summary_bit
        )
    {
        return Flag::Lowered;
    }
    for br in group {
        if clause_bit_set(active.admitted_bits, br.cid) == Flag::Raised {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Populate line tokens and spatial CSR cache before filling live regex chunk lists.
pub(super) fn prepare_line_tokens_and_spatial(
    scratch: &mut PassScratch,
    program: &DirectProgram,
    source: SourceBytes<'_>,
) -> Result<(), WalkError> {
    scratch.collect_line_tokens(source)?;
    let spatial_spans = mem::take(&mut scratch.spatial_spans);
    scratch
        .spatial_cache
        .reset_from_collected(&spatial_spans, Count(program.body.spatial_sets.len()));
    scratch.spatial_spans = spatial_spans;
    Ok(())
}

impl LineLiveChunks {
    /// Precompute live regex chunk indices for current, previous, and next line fused buckets.
    pub(super) fn fill(&mut self, admitted_bits: &[BitWord], program: &DirectProgram) {
        let bits = AdmittedBitset(admitted_bits);
        for (ci, chunk) in program.body.line_dispatch.regex_chunks.iter().enumerate() {
            if bits.any_live(&chunk.clauses) == Flag::Raised {
                self.cur.push(Count(ci));
            }
        }
        for (ci, chunk) in program
            .body
            .line_prev_dispatch
            .regex_chunks
            .iter()
            .enumerate()
        {
            if bits.any_live(&chunk.clauses) == Flag::Raised {
                self.prev.push(Count(ci));
            }
        }
        for (ci, chunk) in program
            .body
            .line_next_dispatch
            .regex_chunks
            .iter()
            .enumerate()
        {
            if bits.any_live(&chunk.clauses) == Flag::Raised {
                self.next.push(Count(ci));
            }
        }
    }
}

/// Check whether any syntax-independent non-spatial line clause is active for lexical dispatch.
pub(super) fn has_active_lexical_lines(admitted_bits: &[BitWord], program: &DirectProgram) -> Flag {
    for cid in local_helpers::fused_bucket_clauses(&program.body.line_dispatch)
        .chain(local_helpers::fused_bucket_clauses(
            &program.body.line_prev_dispatch,
        ))
        .chain(local_helpers::fused_bucket_clauses(
            &program.body.line_next_dispatch,
        ))
    {
        if clause_bit_set(admitted_bits, cid) == Flag::Raised
            && program.body.clauses.get(cid.0).is_some_and(|clause| {
                local_helpers::is_rule_syntax_independent(program, clause.rule) == Flag::Raised
                    && matches!(clause.spatial_ref, ClauseSpatialRef::None)
            })
        {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Precompute O(1) `KindMask` entries for active lexical direct token-root clauses.
pub(super) fn prepare_lexical_direct_entries(
    active_token_roots: &[ClauseId],
    program: &DirectProgram,
    entries: &mut Vec<DirectTokenEntry>,
) {
    entries.clear();
    for &cid in active_token_roots {
        let Some(clause) = program.body.clauses.get(cid.0) else {
            continue;
        };
        let TokenRootPresence::Token(tr) = &clause.token_root else {
            continue;
        };
        let mut kind_mask = KindMask::EMPTY;
        let any_kind = if tr.kinds.is_empty() {
            Flag::Raised
        } else {
            kind_mask.extend(tr.kinds.iter().copied());
            Flag::Lowered
        };
        entries.push(DirectTokenEntry {
            cid,
            any_kind,
            kind_mask,
        });
    }
}

/// Shared root owner frame for rejected-file lexical matcher invocations.
pub(super) const LEXICAL_OWNER: AncestorFrame<LexicalNoNode> = AncestorFrame {
    node: LexicalNoNode,
    kind: KindBits(0),
};

/// Build whole-file `NodeFacts` for syntax-independent file-root clauses on rejected files.
pub(super) fn lexical_root_facts(source: SourceBytes<'_>) -> Result<NodeFacts, WalkError> {
    let end_u32 = u32::try_from(source.0.len()).map_err(|_| WalkError::Library)?;
    Ok(NodeFacts {
        kind: KindBits(0),
        field: FieldCode(0),
        span: ByteSpan {
            start: Offset(0),
            end: Offset(end_u32),
        },
        tag: OperatorTag::Absent,
    })
}
