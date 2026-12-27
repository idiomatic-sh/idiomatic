//! Precomputed file-guard deduplication groups and base-admit bitsets + trie/kind deltas.

use super::super::constants::{KF_ACTIVE, KF_CACHE_TOKS, WORD_BITS, WORD_MASK, WORD_SHIFT};
use super::super::types::AdmitTables;
use crate::direct_match::concepts::vm_ir::trie::ClauseSet;
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::internal::{
    BaseAdmitState, CompactNodeScreen, CompactTokenScreen, FileGuardGroup, FlatLitClause,
    FlatRegexClause, SC_DESCEND_UNKNOWN, SC_HAS_TOKEN_ROOT, SC_IS_EXCLUDE, SC_NEEDS_ANCESTORS,
    SC_NEEDS_CFG, SC_NEEDS_TOKENS, ScreenId, ScreenedClauseDelta, ScreenedClauseMeta,
    TokenRootPresence,
};
use crate::direct_match::schema::{
    AdmittedMask, BitWord, ClauseId, CompiledClause, CompiledCondition, CompiledOrGroup,
    DescendBits, RequiredAdjacentToken,
};
use ryo_language::{Count, Flag};
use ryo_plan::pattern_plan::types::MatchExtent;

/// Inputs required to precompute base-admit bitsets and per-clause screening deltas.
pub(super) struct AdmitTableInputs<'a> {
    /// Total number of rules in the compiled pack.
    pub(super) rule_count: Count,
    /// All compiled clauses in ordinal order.
    pub(super) clauses: &'a [CompiledClause],
    /// Live clause sets per dispatch trie node.
    pub(super) node_live: &'a [ClauseSet],
    /// Emit clauses indexed by root syntax kind.
    pub(super) emit_by_kind: &'a [Vec<ClauseId>],
    /// Exclude clauses indexed by root syntax kind.
    pub(super) exclude_by_kind: &'a [Vec<ClauseId>],
    /// All active clauses indexed by root syntax kind.
    pub(super) kind_clause_sets: &'a [ClauseSet],
    /// Clauses requiring root tokens indexed by root syntax kind.
    pub(super) kind_token_sets: &'a [ClauseSet],
    /// Clauses reusing root tokens indexed by root syntax kind.
    pub(super) kind_reuse_tok_sets: &'a [ClauseSet],
}

/// Mutable accumulators collected while partitioning clauses into base-admitted and screened sets.
struct ClausePartitionState {
    /// Bitset of unconditionally admitted emit clauses.
    base_admitted_bits: Vec<u64>,
    /// Per-rule flag indicating an unconditionally admitted emit clause exists.
    base_rule_has_emit: Vec<Flag>,
    /// Union of descent masks across all base-admitted clauses.
    base_descend: DescendBits,
    /// Whether any base-admitted clause has an unknown descent mask.
    base_descend_unknown: Flag,
    /// Whether any base-admitted clause has a token root.
    base_has_token_roots: Flag,
    /// Whether any base-admitted clause requires token streams.
    base_needs_tokens: Flag,
    /// Whether any base-admitted clause requires control-flow analysis.
    base_needs_cfg: Flag,
    /// Whether any base-admitted clause requires ancestor tracking.
    base_needs_ancestors: Flag,
    /// Whether at least one unscreened emit clause exists.
    any_unscreened: Flag,
    /// Clause IDs evaluated dynamically during file screening.
    screened_clauses: Vec<ClauseId>,
    /// Deduplicated descent-mask pool for screened clauses.
    descend_pool: Vec<DescendBits>,
    /// Metadata for screened emit clauses.
    emit_screened_meta: Vec<ScreenedClauseMeta>,
    /// Metadata for screened exclude clauses.
    exclude_screened_meta: Vec<ScreenedClauseMeta>,
    /// Flattened literal-group headers for screened clauses.
    flat_lit_clauses: Vec<FlatLitClause>,
    /// Flattened `(start, len)` spans into `flat_lit_ids`.
    flat_lit_groups: Vec<(u32, u16)>,
    /// Flattened literal screen IDs referenced by `flat_lit_groups`.
    flat_lit_ids: Vec<u32>,
    /// Flattened regex-screen headers for screened clauses.
    flat_regex_clauses: Vec<FlatRegexClause>,
    /// Flattened regex screen IDs referenced by `flat_regex_clauses`.
    flat_regex_ids: Vec<u32>,
    /// Compact node-kind tree-screen entries.
    node_tree_screens: Vec<CompactNodeScreen>,
    /// Compact token-kind tree-screen entries.
    token_tree_screens: Vec<CompactTokenScreen>,
    /// Deduplicated file-guard equivalence groups.
    file_guard_groups: Vec<FileGuardGroup>,
}

/// Invokes `visit` for every clause ordinal set inside `set`.
fn for_each_clause_in_set(set: &ClauseSet, mut visit: impl FnMut(usize)) {
    let mut emit_word = |word_idx: u16, mut mask: u64| {
        let base = usize::from(word_idx) << usize::from(WORD_SHIFT);
        while mask != 0 {
            let Ok(bit) = usize::try_from(mask.trailing_zeros()) else {
                break;
            };
            mask &= mask - 1;
            visit(base | bit);
        }
    };
    if set.mask0 != 0 {
        emit_word(set.word0, set.mask0);
    }
    for &(word_idx, mask) in &set.extra {
        if mask != 0 {
            emit_word(word_idx, mask);
        }
    }
}

/// Tests whether `set` intersects the `admitted` bitmask.
fn clause_set_intersects(set: &ClauseSet, admitted: AdmittedMask<'_>) -> Flag {
    if set.mask0 == 0 {
        return Flag::Lowered;
    }
    if admitted
        .0
        .get(usize::from(set.word0))
        .is_some_and(|&word| (word & set.mask0) != 0)
    {
        return Flag::Raised;
    }
    if set.extra.is_empty() {
        return Flag::Lowered;
    }
    if set.extra.iter().any(|&(word_idx, mask)| {
        admitted
            .0
            .get(usize::from(word_idx))
            .is_some_and(|&word| (word & mask) != 0)
    }) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Counts how many clauses in `set` are set in `admitted`.
fn clause_set_count_live(set: &ClauseSet, admitted: AdmittedMask<'_>) -> Count {
    if set.mask0 == 0 {
        return Count(0);
    }
    let mut total = admitted
        .0
        .get(usize::from(set.word0))
        .map_or(0_usize, |&word| {
            usize::try_from((word & set.mask0).count_ones()).unwrap_or(0)
        });
    for &(word_idx, mask) in &set.extra {
        if let Some(&word) = admitted.0.get(usize::from(word_idx)) {
            total += usize::try_from((word & mask).count_ones()).unwrap_or(0);
        }
    }
    Count(total)
}

/// Returns [`Flag::Raised`] if two condition slices have identical underlying conditions in order.
fn same_condition_slice(left: &[CompiledCondition], right: &[CompiledCondition]) -> Flag {
    if left.len() != right.len() {
        return Flag::Lowered;
    }
    for (lhs, rhs) in left.iter().zip(right) {
        if lhs.condition != rhs.condition {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Returns [`Flag::Raised`] if two file-OR groups have identical branches in order.
fn same_file_or_group(left: &CompiledOrGroup, right: &CompiledOrGroup) -> Flag {
    if left.0.len() != right.0.len() {
        return Flag::Lowered;
    }
    for (lhs_alt, rhs_alt) in left.0.iter().zip(&right.0) {
        if same_condition_slice(lhs_alt, rhs_alt) == Flag::Lowered {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Returns whether two clauses have identical file guards and file-OR groups.
fn same_file_guards(left: &CompiledClause, right: &CompiledClause) -> Flag {
    if left.file_or_groups.len() != right.file_or_groups.len()
        || same_condition_slice(&left.file_guards, &right.file_guards) == Flag::Lowered
    {
        return Flag::Lowered;
    }
    for (lhs_group, rhs_group) in left.file_or_groups.iter().zip(&right.file_or_groups) {
        if same_file_or_group(lhs_group, rhs_group) == Flag::Lowered {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Inserts `cid` into an existing matching file-guard group or creates a new group.
fn record_file_guard_group(
    groups: &mut Vec<FileGuardGroup>,
    clauses: &[CompiledClause],
    cid: ClauseId,
    clause: &CompiledClause,
) {
    if clause.file_guards.is_empty() && clause.file_or_groups.is_empty() {
        return;
    }
    let existing = groups.iter_mut().find(|group| {
        clauses
            .get(group.representative.0)
            .is_some_and(|rep| same_file_guards(rep, clause) == Flag::Raised)
    });
    if let Some(group) = existing {
        let mut members = group.members.to_vec();
        members.push(cid);
        group.members = members.into_boxed_slice();
    } else {
        groups.push(FileGuardGroup {
            representative: cid,
            members: Box::new([cid]),
        });
    }
}

/// Splits a kind-mask slice into its first 4 words and a flag for nonzero upper words.
fn split_compact_mask(words: &[u64]) -> ([u64; 4], Flag) {
    let head = match words {
        [w0, w1, w2, w3, ..] => [*w0, *w1, *w2, *w3],
        _ => [0; 4],
    };
    let hi_nonzero = words
        .get(4..)
        .is_some_and(|tail| tail.iter().any(|&val| val != 0));
    let tail_flag = if hi_nonzero {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    (head, tail_flag)
}

/// Records compact node-kind and token-kind tree-screen entries for an emit clause.
fn record_tree_screens(
    clause: &CompiledClause,
    cid16: u16,
    node_screens: &mut Vec<CompactNodeScreen>,
    token_screens: &mut Vec<CompactTokenScreen>,
) {
    if clause.req_node_mask_any == Flag::Raised || !clause.required_node_kinds.is_empty() {
        let (mask, hi_flag) = split_compact_mask(clause.req_node_mask.as_ref());
        node_screens.push(CompactNodeScreen {
            cid: cid16,
            has_extra: if hi_flag == Flag::Raised || !clause.required_node_kinds.is_empty() {
                Flag::Raised
            } else {
                Flag::Lowered
            },
            mask,
        });
    }
    if clause.req_token_mask_any == Flag::Raised
        || !clause.required_token_kinds.is_empty()
        || clause.required_adj_token_kind != RequiredAdjacentToken::Any
    {
        let (mask, hi_flag) = split_compact_mask(clause.req_token_mask.as_ref());
        token_screens.push(CompactTokenScreen {
            cid: cid16,
            adj_tok: clause.required_adj_token_kind,
            has_extra: if hi_flag == Flag::Raised || !clause.required_token_kinds.is_empty() {
                Flag::Raised
            } else {
                Flag::Lowered
            },
            mask,
        });
    }
}

/// Compile-time clause role specialization distinguishing emit vs exclude screened clauses.
trait ScreenedClauseRole {
    /// Bitmask contribution (`0` for emit, `SC_IS_EXCLUDE` for exclude).
    const EXCLUDE_BIT: u8;

    /// Appends `meta` to the appropriate screened metadata vector.
    fn push_meta(state: &mut ClausePartitionState, meta: ScreenedClauseMeta);
}

/// Screened emit clause role.
struct EmitClauseRole;

impl ScreenedClauseRole for EmitClauseRole {
    const EXCLUDE_BIT: u8 = 0;

    fn push_meta(state: &mut ClausePartitionState, meta: ScreenedClauseMeta) {
        state.emit_screened_meta.push(meta);
    }
}

/// Screened exclude clause role.
struct ExcludeClauseRole;

impl ScreenedClauseRole for ExcludeClauseRole {
    const EXCLUDE_BIT: u8 = SC_IS_EXCLUDE;

    fn push_meta(state: &mut ClausePartitionState, meta: ScreenedClauseMeta) {
        state.exclude_screened_meta.push(meta);
    }
}

/// Appends one flattened literal-screen disjunction group into `flat_lit_ids` and `flat_lit_groups`.
fn push_flat_lit_group(
    group: &[ScreenId],
    flat_lit_ids: &mut Vec<u32>,
    flat_lit_groups: &mut Vec<(u32, u16)>,
) -> Result<(), DirectCompileError> {
    let istart = u32::try_from(flat_lit_ids.len())
        .ok()
        .ok_or(DirectCompileError::LiteralAutomaton)?;
    for id in group {
        let id32 = u32::try_from(id.0)
            .ok()
            .ok_or(DirectCompileError::LiteralAutomaton)?;
        flat_lit_ids.push(id32);
    }
    let glen = u16::try_from(group.len())
        .ok()
        .ok_or(DirectCompileError::LiteralAutomaton)?;
    flat_lit_groups.push((istart, glen));
    Ok(())
}

/// Bitwise-ORs `src` descent bits into `dst`.
fn or_descend_bits(dst: &mut DescendBits, src: &DescendBits) {
    for (dst_word, &src_word) in dst.0.iter_mut().zip(&src.0) {
        *dst_word |= src_word;
    }
}

/// Records a screened clause's metadata, descent-pool index, and flattened screen IDs.
fn record_screened_clause<R>(
    state: &mut ClausePartitionState,
    idx: usize,
    clause: &CompiledClause,
) -> Result<(), DirectCompileError>
where
    R: ScreenedClauseRole,
{
    state.screened_clauses.push(ClauseId(idx));
    let descend_idx = state
        .descend_pool
        .iter()
        .position(|desc| *desc == clause.descend_bits)
        .unwrap_or_else(|| {
            state.descend_pool.push(clause.descend_bits);
            state.descend_pool.len() - 1
        });
    let mut flags = R::EXCLUDE_BIT;
    if clause.descend_unknown == Flag::Raised {
        flags |= SC_DESCEND_UNKNOWN;
    }
    if matches!(clause.token_root, TokenRootPresence::Token(_)) {
        flags |= SC_HAS_TOKEN_ROOT;
    }
    if clause.needs_tokens == Flag::Raised {
        flags |= SC_NEEDS_TOKENS;
    }
    if clause.needs_cfg == Flag::Raised {
        flags |= SC_NEEDS_CFG;
    }
    if clause.needs_ancestors == Flag::Raised {
        flags |= SC_NEEDS_ANCESTORS;
    }
    let cid16 = u16::try_from(idx)
        .ok()
        .filter(|&val| val < u16::MAX)
        .ok_or(DirectCompileError::InvalidCapture)?;
    let rule = u16::try_from(clause.rule.0)
        .ok()
        .ok_or(DirectCompileError::InvalidCapture)?;
    let descend_u16 = u16::try_from(descend_idx)
        .ok()
        .ok_or(DirectCompileError::InvalidCapture)?;
    R::push_meta(
        state,
        ScreenedClauseMeta {
            cid: cid16,
            rule,
            descend_idx: descend_u16,
            flags,
        },
    );
    if !clause.literal_groups.is_empty() {
        let gstart = u32::try_from(state.flat_lit_groups.len())
            .ok()
            .ok_or(DirectCompileError::LiteralAutomaton)?;
        for group in &clause.literal_groups {
            push_flat_lit_group(group, &mut state.flat_lit_ids, &mut state.flat_lit_groups)?;
        }
        let group_len = u16::try_from(clause.literal_groups.len())
            .ok()
            .ok_or(DirectCompileError::LiteralAutomaton)?;
        state.flat_lit_clauses.push(FlatLitClause {
            cid: cid16,
            group_start: gstart,
            group_len,
        });
    }
    if !clause.regex_ids.is_empty() {
        let rstart = u32::try_from(state.flat_regex_ids.len())
            .ok()
            .ok_or(DirectCompileError::LiteralAutomaton)?;
        for id in &clause.regex_ids {
            let id32 = u32::try_from(id.0)
                .ok()
                .ok_or(DirectCompileError::LiteralAutomaton)?;
            state.flat_regex_ids.push(id32);
        }
        let id_len = u16::try_from(clause.regex_ids.len())
            .ok()
            .ok_or(DirectCompileError::LiteralAutomaton)?;
        state.flat_regex_clauses.push(FlatRegexClause {
            cid: cid16,
            id_start: rstart,
            id_len,
        });
    }
    Ok(())
}

/// Partitions clauses into unconditionally admitted base clauses and dynamically screened clauses.
fn partition_clauses(
    rule_count: Count,
    clauses: &[CompiledClause],
) -> Result<ClausePartitionState, DirectCompileError> {
    let mut state = ClausePartitionState {
        base_admitted_bits: vec![0_u64; clauses.len().div_ceil(WORD_BITS)],
        base_rule_has_emit: vec![Flag::Lowered; rule_count.0],
        base_descend: DescendBits::empty(),
        base_descend_unknown: Flag::Lowered,
        base_has_token_roots: Flag::Lowered,
        base_needs_tokens: Flag::Lowered,
        base_needs_cfg: Flag::Lowered,
        base_needs_ancestors: Flag::Lowered,
        any_unscreened: Flag::Lowered,
        screened_clauses: Vec::new(),
        descend_pool: Vec::new(),
        emit_screened_meta: Vec::new(),
        exclude_screened_meta: Vec::new(),
        flat_lit_clauses: Vec::new(),
        flat_lit_groups: Vec::new(),
        flat_lit_ids: Vec::new(),
        flat_regex_clauses: Vec::new(),
        flat_regex_ids: Vec::new(),
        node_tree_screens: Vec::new(),
        token_tree_screens: Vec::new(),
        file_guard_groups: Vec::new(),
    };
    for (idx, clause) in clauses.iter().enumerate() {
        let cid = ClauseId(idx);
        record_file_guard_group(&mut state.file_guard_groups, clauses, cid, clause);
        let is_exclude = if matches!(
            clause.extent,
            MatchExtent::Exclude(_) | MatchExtent::ExcludeSpan(_)
        ) {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        if is_exclude == Flag::Lowered {
            let cid16 = u16::try_from(idx)
                .ok()
                .filter(|&val| val < u16::MAX)
                .ok_or(DirectCompileError::InvalidCapture)?;
            record_tree_screens(
                clause,
                cid16,
                &mut state.node_tree_screens,
                &mut state.token_tree_screens,
            );
        }
        if is_exclude == Flag::Lowered
            && clause.file_guards.is_empty()
            && clause.file_or_groups.is_empty()
            && clause.literal_groups.is_empty()
            && clause.regex_ids.is_empty()
        {
            state.any_unscreened = Flag::Raised;
            if let Some(slot) = state.base_rule_has_emit.get_mut(clause.rule.0) {
                *slot = Flag::Raised;
            }
            if let Some(word) = state
                .base_admitted_bits
                .get_mut(idx >> u32::from(WORD_SHIFT))
            {
                *word |= 1_u64 << (idx & usize::from(WORD_MASK));
            }
            or_descend_bits(&mut state.base_descend, &clause.descend_bits);
            if clause.descend_unknown == Flag::Raised {
                state.base_descend_unknown = Flag::Raised;
            }
            if matches!(clause.token_root, TokenRootPresence::Token(_)) {
                state.base_has_token_roots = Flag::Raised;
            }
            if clause.needs_tokens == Flag::Raised {
                state.base_needs_tokens = Flag::Raised;
            }
            if clause.needs_cfg == Flag::Raised {
                state.base_needs_cfg = Flag::Raised;
            }
            if clause.needs_ancestors == Flag::Raised {
                state.base_needs_ancestors = Flag::Raised;
            }
        } else if is_exclude == Flag::Raised {
            record_screened_clause::<ExcludeClauseRole>(&mut state, idx, clause)?;
        } else {
            record_screened_clause::<EmitClauseRole>(&mut state, idx, clause)?;
        }
    }
    Ok(state)
}

/// Appends `k16` into every clause bucket listed in `bucket`.
fn push_kind_for_bucket(k16: u16, bucket: &[ClauseId], clause_kinds: &mut [Vec<u16>]) {
    for &cid in bucket {
        if let Some(list) = clause_kinds.get_mut(cid.0) {
            list.push(k16);
        }
    }
}

/// Inverts a kind-to-clauses table into a clause-to-kinds table.
fn invert_kind_buckets(
    clause_count: Count,
    by_kind: &[Vec<ClauseId>],
) -> Result<Vec<Vec<u16>>, DirectCompileError> {
    let mut clause_kinds: Vec<Vec<u16>> = vec![Vec::new(); clause_count.0];
    for (kidx, bucket) in by_kind.iter().enumerate() {
        if bucket.is_empty() {
            continue;
        }
        let k16 = u16::try_from(kidx)
            .ok()
            .ok_or(DirectCompileError::InvalidCapture)?;
        push_kind_for_bucket(k16, bucket, &mut clause_kinds);
    }
    Ok(clause_kinds)
}

/// Precomputed delta lists emitted when dynamically admitting screened clauses.
struct DeltaTables {
    /// Concatenated trie node IDs activated by screened clauses.
    delta_trie_nodes: Vec<u32>,
    /// Concatenated root syntax kinds activated by screened clauses.
    delta_kinds: Vec<u16>,
    /// Per-clause delta headers for screened emit clauses.
    screened_deltas: Vec<ScreenedClauseDelta>,
    /// Per-clause delta headers for screened exclude clauses.
    exclude_deltas: Vec<ScreenedClauseDelta>,
}

/// Builds per-screened-clause trie-node and root-kind delta tables via a linear reverse incidence index.
fn build_delta_tables(
    inputs: &AdmitTableInputs<'_>,
    screened_clauses: &[ClauseId],
    base_trie_live: &[BitWord],
) -> Result<DeltaTables, DirectCompileError> {
    let clause_count = Count(inputs.clauses.len());
    let emit_clause_kinds = invert_kind_buckets(clause_count, inputs.emit_by_kind)?;
    let exclude_clause_kinds = invert_kind_buckets(clause_count, inputs.exclude_by_kind)?;
    let mut is_screened = vec![Flag::Lowered; clause_count.0];
    let mut is_exclude_flag = vec![Flag::Lowered; clause_count.0];
    for &cid in screened_clauses {
        if let Some(slot) = is_screened.get_mut(cid.0) {
            *slot = Flag::Raised;
        }
        if let Some(clause) = inputs.clauses.get(cid.0)
            && matches!(
                clause.extent,
                MatchExtent::Exclude(_) | MatchExtent::ExcludeSpan(_)
            )
            && let Some(slot) = is_exclude_flag.get_mut(cid.0)
        {
            *slot = Flag::Raised;
        }
    }
    let mut clause_trie_nodes: Vec<Vec<u32>> = vec![Vec::new(); clause_count.0];
    for (nid, set) in inputs.node_live.iter().enumerate() {
        let n32 = u32::try_from(nid)
            .ok()
            .ok_or(DirectCompileError::InvalidCapture)?;
        let base_live = base_trie_live
            .get(nid >> u32::from(WORD_SHIFT))
            .is_some_and(|word| (word.0 & (1_u64 << (nid & usize::from(WORD_MASK)))) != 0);
        for_each_clause_in_set(set, |cidx| {
            if is_screened.get(cidx).copied() == Some(Flag::Raised)
                && (!base_live || is_exclude_flag.get(cidx).copied() == Some(Flag::Raised))
                && let Some(list) = clause_trie_nodes.get_mut(cidx)
            {
                list.push(n32);
            }
        });
    }

    let mut delta_trie_nodes = Vec::new();
    let mut delta_kinds = Vec::new();
    let mut screened_deltas = Vec::with_capacity(screened_clauses.len());
    let mut exclude_deltas = Vec::new();

    for &cid in screened_clauses {
        let Some(clause) = inputs.clauses.get(cid.0) else {
            continue;
        };
        let is_exclude = is_exclude_flag.get(cid.0).copied() == Some(Flag::Raised);
        let trie_start = u32::try_from(delta_trie_nodes.len())
            .ok()
            .ok_or(DirectCompileError::InvalidCapture)?;
        let nodes = clause_trie_nodes.get(cid.0).map_or(&[][..], Vec::as_slice);
        delta_trie_nodes.extend_from_slice(nodes);
        let trie_len = u32::try_from(nodes.len())
            .ok()
            .ok_or(DirectCompileError::InvalidCapture)?;
        let kind_start = u32::try_from(delta_kinds.len())
            .ok()
            .ok_or(DirectCompileError::InvalidCapture)?;
        let src_kinds: &[u16] = if is_exclude {
            exclude_clause_kinds.get(cid.0).map_or(&[], Vec::as_slice)
        } else {
            emit_clause_kinds.get(cid.0).map_or(&[], Vec::as_slice)
        };
        delta_kinds.extend_from_slice(src_kinds);
        let kind_len = u16::try_from(src_kinds.len())
            .ok()
            .ok_or(DirectCompileError::InvalidCapture)?;
        let delta = ScreenedClauseDelta {
            clause: cid,
            trie_start,
            trie_len,
            kind_start,
            kind_len,
            root_needs_tokens: clause.root_needs_tokens,
            reuses_root_tokens: clause.reuses_root_tokens,
        };
        if is_exclude {
            exclude_deltas.push(delta);
        } else {
            screened_deltas.push(delta);
        }
    }

    Ok(DeltaTables {
        delta_trie_nodes,
        delta_kinds,
        screened_deltas,
        exclude_deltas,
    })
}

/// Builds deduplicated file-guard groups, base-admit bitsets, and per-clause screening deltas.
pub(super) fn build_admit_tables(
    inputs: &AdmitTableInputs<'_>,
) -> Result<AdmitTables, DirectCompileError> {
    let kind_count = inputs.emit_by_kind.len();
    let state = partition_clauses(inputs.rule_count, inputs.clauses)?;
    let descend_words = state.base_descend.0.len();

    let mut base_trie_live = vec![BitWord(0); inputs.node_live.len().div_ceil(WORD_BITS)];
    for (nid, set) in inputs.node_live.iter().enumerate() {
        if clause_set_intersects(set, AdmittedMask(&state.base_admitted_bits)) == Flag::Raised
            && let Some(word) = base_trie_live.get_mut(nid >> u32::from(WORD_SHIFT))
        {
            word.0 |= 1_u64 << (nid & usize::from(WORD_MASK));
        }
    }
    let mut base_kind_flags = Vec::with_capacity(kind_count);
    let mut base_kind_tok_counts = Vec::with_capacity(kind_count);
    for (kidx, cset) in inputs.kind_clause_sets.iter().enumerate() {
        let tok_count = inputs.kind_token_sets.get(kidx).map_or(Count(0), |tset| {
            clause_set_count_live(tset, AdmittedMask(&state.base_admitted_bits))
        });
        let tok_u16 = u16::try_from(tok_count.0)
            .ok()
            .ok_or(DirectCompileError::InvalidCapture)?;
        base_kind_tok_counts.push(tok_u16);
        let mut kf = 0_u8;
        if clause_set_intersects(cset, AdmittedMask(&state.base_admitted_bits)) == Flag::Raised {
            kf |= KF_ACTIVE;
            let reuses = inputs.kind_reuse_tok_sets.get(kidx).is_some_and(|rset| {
                clause_set_intersects(rset, AdmittedMask(&state.base_admitted_bits)) == Flag::Raised
            });
            if tok_count.0 >= 2 || reuses {
                kf |= KF_CACHE_TOKS;
            }
        }
        base_kind_flags.push(kf);
    }

    let deltas = build_delta_tables(inputs, &state.screened_clauses, &base_trie_live)?;

    let base_admit = BaseAdmitState {
        admitted_bits: state.base_admitted_bits.into_boxed_slice(),
        base_rule_has_emit: state.base_rule_has_emit.into_boxed_slice(),
        descend_bits: state.base_descend,
        descend_words,
        descend_unknown: state.base_descend_unknown,
        has_token_roots: state.base_has_token_roots,
        needs_tokens: state.base_needs_tokens,
        needs_cfg: state.base_needs_cfg,
        needs_ancestors: state.base_needs_ancestors,
        any_unscreened: state.any_unscreened,
        trie_live: base_trie_live.into_boxed_slice(),
        kind_flags: base_kind_flags.into_boxed_slice(),
        kind_tok_counts: base_kind_tok_counts.into_boxed_slice(),
        descend_pool: state.descend_pool.into_boxed_slice(),
        emit_screened_meta: state.emit_screened_meta.into_boxed_slice(),
        exclude_screened_meta: state.exclude_screened_meta.into_boxed_slice(),
        flat_lit_clauses: state.flat_lit_clauses.into_boxed_slice(),
        flat_lit_groups: state.flat_lit_groups.into_boxed_slice(),
        flat_lit_ids: state.flat_lit_ids.into_boxed_slice(),
        flat_regex_clauses: state.flat_regex_clauses.into_boxed_slice(),
        flat_regex_ids: state.flat_regex_ids.into_boxed_slice(),
        node_tree_screens: state.node_tree_screens.into_boxed_slice(),
        token_tree_screens: state.token_tree_screens.into_boxed_slice(),
        delta_trie_nodes: deltas.delta_trie_nodes.into_boxed_slice(),
        delta_kinds: deltas.delta_kinds.into_boxed_slice(),
        screened_deltas: deltas.screened_deltas.into_boxed_slice(),
        exclude_deltas: deltas.exclude_deltas.into_boxed_slice(),
    };
    Ok(AdmitTables {
        file_guard_groups: state.file_guard_groups.into_boxed_slice(),
        base_admit,
    })
}
