//! Precomputed file-guard deduplication groups and base-admit bitsets + trie/kind deltas.

use super::screening_admit_deltas;
use crate::direct_match::concepts::compiler_screening::constants::{
    KF_ACTIVE, KF_CACHE_TOKS, KF_DESCEND,
};
use crate::direct_match::concepts::compiler_screening::schema::{
    AdmitTableInputs, AdmitTables, BaseTrieAndKindState, ClauseBitWords, ClausePartitionState,
    ClauseSlotU16, CompactKindWords, CompactMaskSplit, DeltaBuffers, DescendKey, FileGuardMember,
    FlatLitSpans, FlatScreenIds, InitialClauseMasks, SemanticAdmitMasks, WordBitset,
};
use crate::direct_match::concepts::compiler_shape::constants::{
    KIND_MASK_BITS, WORD_BITS, WORD_MASK, WORD_SHIFT,
};
use crate::direct_match::concepts::program_ir::constants::{
    SC_DESCEND_UNKNOWN, SC_HAS_TOKEN_ROOT, SC_IS_EXCLUDE, SC_NEEDS_ANCESTORS, SC_NEEDS_CFG,
    SC_NEEDS_TOKENS,
};
use crate::direct_match::concepts::program_ir::schema::{
    BaseAdmitState, CompactNodeScreen, CompactTokenScreen, FileGuardGroup, FlatLitClause,
    FlatRegexClause, ScreenedClauseMeta, TokenRootPresence,
};
use crate::direct_match::concepts::screen_ir::schema::ScreenId;
use crate::direct_match::concepts::vm_ir::schema::{
    AdmittedMask, BitWord, ClauseId, DESCEND_BITS_EMPTY, KindFlagBits, KindTokCount,
    RequiredAdjacentToken,
};
use crate::direct_match::concepts::vm_trie::schema::ClauseSet;
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::CompiledClause;
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, SEMANTIC_SUMMARY_EMPTY};
use ryo_language::{Count, Flag};
use ryo_plan::pattern_plan::types::{LineSpatialFilter, MatchExtent};

/// Tests whether `set` intersects the `admitted` bitmask.
fn clause_set_intersects(set: &ClauseSet, admitted: AdmittedMask<'_>) -> Flag {
    if set.mask0 == 0 {
        return Flag::Lowered;
    }
    if let Some(&word) = admitted.0.get(usize::from(set.word0))
        && (word & set.mask0) != 0
    {
        return Flag::Raised;
    }
    for &(word_idx, mask) in &set.extra {
        if let Some(&word) = admitted.0.get(usize::from(word_idx))
            && (word & mask) != 0
        {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Counts how many clauses in `set` are set in `admitted`.
fn clause_set_count_live(set: &ClauseSet, admitted: AdmittedMask<'_>) -> Count {
    if set.mask0 == 0 {
        return Count(0);
    }
    let mut total = 0_usize;
    if let Some(&word) = admitted.0.get(usize::from(set.word0))
        && let Ok(cnt) = usize::try_from((word & set.mask0).count_ones())
    {
        total += cnt;
    }
    for &(word_idx, mask) in &set.extra {
        if let Some(&word) = admitted.0.get(usize::from(word_idx))
            && let Ok(cnt) = usize::try_from((word & mask).count_ones())
        {
            total += cnt;
        }
    }
    Count(total)
}

/// Splits a kind mask into its first 4 words and a flag for nonzero upper words.
fn split_compact_mask(mask: &KindMask) -> CompactMaskSplit {
    let words = mask.as_ref();
    let head = CompactKindWords([words[0], words[1], words[2], words[3]]);
    let mut hi_nonzero = false;
    if let Some(tail) = words.get(4..) {
        for &val in tail {
            if val != 0 {
                hi_nonzero = true;
                break;
            }
        }
    }
    let tail_flag = if hi_nonzero {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    CompactMaskSplit {
        head,
        hi_nonzero: tail_flag,
    }
}

/// Initializes empty partition accumulators sized for `rule_count` and `clause_count`.
fn new_partition_state(rule_count: Count, clause_count: Count) -> ClausePartitionState {
    ClausePartitionState {
        base_admitted_bits: ClauseBitWords(vec![0_u64; clause_count.0.div_ceil(WORD_BITS)]),
        base_rule_has_emit: vec![Flag::Lowered; rule_count.0],
        base_descend: DESCEND_BITS_EMPTY,
        base_descend_unknown: Flag::Lowered,
        base_has_token_roots: Flag::Lowered,
        base_needs_tokens: Flag::Lowered,
        base_needs_cfg: Flag::Lowered,
        base_needs_ancestors: Flag::Lowered,
        any_unscreened: Flag::Lowered,
        screened_clauses: Vec::with_capacity(clause_count.0),
        descend_masks: Vec::with_capacity(clause_count.0),
        descend_index: FxHashMap::with_hasher(FxBuildHasher),
        emit_screened_meta: Vec::with_capacity(clause_count.0),
        exclude_screened_meta: Vec::with_capacity(clause_count.0),
        flat_lit_clauses: Vec::with_capacity(clause_count.0),
        flat_lit_groups: FlatLitSpans(Vec::with_capacity(clause_count.0)),
        flat_lit_ids: FlatScreenIds(Vec::with_capacity(clause_count.0)),
        flat_regex_clauses: Vec::with_capacity(clause_count.0),
        flat_regex_ids: FlatScreenIds(Vec::with_capacity(clause_count.0)),
        node_tree_screens: Vec::with_capacity(clause_count.0),
        token_tree_screens: Vec::with_capacity(clause_count.0),
        file_guard_reps: Vec::with_capacity(clause_count.0),
        file_guard_members: Vec::with_capacity(clause_count.0),
    }
}

/// Inserts `cid` into an existing matching file-guard group or creates a new group.
pub(super) fn record_file_guard_group(
    clauses: &[CompiledClause],
    cid: ClauseId,
    clause: &CompiledClause,
    state: &mut ClausePartitionState,
) {
    if clause.file_guards.is_empty() && clause.file_or_groups.is_empty() {
        return;
    }
    for (group_idx, &rep_id) in state.file_guard_reps.iter().enumerate() {
        if let Some(rep) = clauses.get(rep_id.0)
            && screening_admit_deltas::same_file_guards(rep, clause) == Flag::Raised
        {
            state.file_guard_members.push(FileGuardMember {
                group: Count(group_idx),
                clause: cid,
            });
            return;
        }
    }
    let group_idx = Count(state.file_guard_reps.len());
    state.file_guard_reps.push(cid);
    state.file_guard_members.push(FileGuardMember {
        group: group_idx,
        clause: cid,
    });
}

/// Records compact node-kind and token-kind tree-screen entries for an emit clause.
pub(super) fn record_tree_screens(
    clause: &CompiledClause,
    cid16: ClauseSlotU16,
    state: &mut ClausePartitionState,
) {
    if clause.req_node_mask_any == Flag::Raised || !clause.required_node_kinds.is_empty() {
        let split = split_compact_mask(&clause.req_node_mask);
        state.node_tree_screens.push(CompactNodeScreen {
            cid: cid16.0,
            has_extra: if split.hi_nonzero == Flag::Raised || !clause.required_node_kinds.is_empty()
            {
                Flag::Raised
            } else {
                Flag::Lowered
            },
            mask: split.head.0,
        });
    }
    if clause.req_token_mask_any == Flag::Raised
        || !clause.required_token_kinds.is_empty()
        || clause.required_adj_token_kind != RequiredAdjacentToken::Any
    {
        let split = split_compact_mask(&clause.req_token_mask);
        state.token_tree_screens.push(CompactTokenScreen {
            cid: cid16.0,
            adj_tok: clause.required_adj_token_kind,
            has_extra: if split.hi_nonzero == Flag::Raised
                || !clause.required_token_kinds.is_empty()
            {
                Flag::Raised
            } else {
                Flag::Lowered
            },
            mask: split.head.0,
        });
    }
}

/// Appends one flattened literal-screen disjunction group into `flat_lit_ids` and `flat_lit_groups`.
pub(super) fn push_flat_lit_group(
    group: &[ScreenId],
    state: &mut ClausePartitionState,
) -> Result<(), DirectCompileError> {
    let istart = match u32::try_from(state.flat_lit_ids.0.len()) {
        Ok(val) => val,
        Err(..) => return Err(DirectCompileError::LiteralAutomaton),
    };
    for id in group {
        let id32 = match u32::try_from(id.0) {
            Ok(val) => val,
            Err(..) => return Err(DirectCompileError::LiteralAutomaton),
        };
        state.flat_lit_ids.0.push(id32);
    }
    let glen = match u16::try_from(group.len()) {
        Ok(val) => val,
        Err(..) => return Err(DirectCompileError::LiteralAutomaton),
    };
    state.flat_lit_groups.0.push((istart, glen));
    Ok(())
}

/// Appends flattened literal-group and regex-ID screen records for a screened clause.
pub(super) fn append_clause_flat_screens(
    cid16: ClauseSlotU16,
    clause: &CompiledClause,
    state: &mut ClausePartitionState,
) -> Result<(), DirectCompileError> {
    if !clause.literal_groups.is_empty() {
        let gstart = match u32::try_from(state.flat_lit_groups.0.len()) {
            Ok(val) => val,
            Err(..) => return Err(DirectCompileError::LiteralAutomaton),
        };
        for group in &clause.literal_groups {
            push_flat_lit_group(group, state)?;
        }
        let group_len = match u16::try_from(clause.literal_groups.len()) {
            Ok(val) => val,
            Err(..) => return Err(DirectCompileError::LiteralAutomaton),
        };
        state.flat_lit_clauses.push(FlatLitClause {
            cid: cid16.0,
            group_start: gstart,
            group_len,
        });
    }
    if !clause.regex_ids.is_empty() {
        let rstart = match u32::try_from(state.flat_regex_ids.0.len()) {
            Ok(val) => val,
            Err(..) => return Err(DirectCompileError::LiteralAutomaton),
        };
        for id in &clause.regex_ids {
            let id32 = match u32::try_from(id.0) {
                Ok(val) => val,
                Err(..) => return Err(DirectCompileError::LiteralAutomaton),
            };
            state.flat_regex_ids.0.push(id32);
        }
        let id_len = match u16::try_from(clause.regex_ids.len()) {
            Ok(val) => val,
            Err(..) => return Err(DirectCompileError::LiteralAutomaton),
        };
        state.flat_regex_clauses.push(FlatRegexClause {
            cid: cid16.0,
            id_start: rstart,
            id_len,
        });
    }
    Ok(())
}

/// Records common screened-clause state and builds its base `ScreenedClauseMeta` (without `SC_IS_EXCLUDE`).
pub(super) fn record_screened_clause_common(
    cid: ClauseId,
    clause: &CompiledClause,
    state: &mut ClausePartitionState,
) -> Result<ScreenedClauseMeta, DirectCompileError> {
    state.screened_clauses.push(cid);
    let key = DescendKey(clause.descend_bits.0);
    let descend_idx = if let Some(&existing) = state.descend_index.get(&key) {
        existing.0
    } else {
        let mask_idx = state.descend_masks.len();
        state.descend_masks.push(clause.descend_bits);
        state.descend_index.extend([(key, Count(mask_idx))]);
        mask_idx
    };
    let mut flags = 0_u8;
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
    let cid16 = match u16::try_from(cid.0) {
        Ok(val) if val < u16::MAX => ClauseSlotU16(val),
        Ok(_) | Err(..) => return Err(DirectCompileError::InvalidCapture),
    };
    let rule = match u16::try_from(clause.rule.0) {
        Ok(val) => val,
        Err(..) => return Err(DirectCompileError::InvalidCapture),
    };
    let descend_u16 = match u16::try_from(descend_idx) {
        Ok(val) => val,
        Err(..) => return Err(DirectCompileError::InvalidCapture),
    };
    append_clause_flat_screens(cid16, clause, state)?;
    Ok(ScreenedClauseMeta {
        cid: cid16.0,
        rule,
        descend_idx: descend_u16,
        flags,
    })
}

/// Records a screened emit clause into `state.emit_screened_meta` and flattened screen arrays.
pub(super) fn record_screened_emit_clause(
    cid: ClauseId,
    clause: &CompiledClause,
    state: &mut ClausePartitionState,
) -> Result<(), DirectCompileError> {
    let meta = record_screened_clause_common(cid, clause, state)?;
    state.emit_screened_meta.push(meta);
    Ok(())
}

/// Records a screened exclude clause into `state.exclude_screened_meta` and flattened screen arrays.
pub(super) fn record_screened_exclude_clause(
    cid: ClauseId,
    clause: &CompiledClause,
    state: &mut ClausePartitionState,
) -> Result<(), DirectCompileError> {
    let mut meta = record_screened_clause_common(cid, clause, state)?;
    meta.flags |= SC_IS_EXCLUDE;
    state.exclude_screened_meta.push(meta);
    Ok(())
}

/// Records an unconditionally admitted emit clause into the base-admit bitsets and flags.
pub(super) fn record_base_admitted_clause(
    cid: ClauseId,
    clause: &CompiledClause,
    state: &mut ClausePartitionState,
) {
    state.any_unscreened = Flag::Raised;
    if let Some(slot) = state.base_rule_has_emit.get_mut(clause.rule.0) {
        *slot = Flag::Raised;
    }
    if let Some(word) = state
        .base_admitted_bits
        .0
        .get_mut(cid.0 >> u32::from(WORD_SHIFT))
    {
        *word |= 1_u64 << (cid.0 & usize::from(WORD_MASK));
    }
    for (dst_word, &src_word) in state.base_descend.0.iter_mut().zip(&clause.descend_bits.0) {
        *dst_word |= src_word;
    }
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
}

/// Computes base-admitted trie liveness and per-kind token/descend flags and counts.
fn build_base_trie_and_kind_tables(
    inputs: &AdmitTableInputs<'_>,
    state: &ClausePartitionState,
) -> Result<BaseTrieAndKindState, DirectCompileError> {
    let admitted = AdmittedMask(&state.base_admitted_bits.0);
    let kind_count = inputs.emit_by_kind.len();
    let mut trie_live = vec![BitWord(0); inputs.node_live.len().div_ceil(WORD_BITS)];
    for (nid, set) in inputs.node_live.iter().enumerate() {
        if clause_set_intersects(set, admitted) == Flag::Raised
            && let Some(word) = trie_live.get_mut(nid >> u32::from(WORD_SHIFT))
        {
            word.0 |= 1_u64 << (nid & usize::from(WORD_MASK));
        }
    }
    let mut kind_flags = Vec::with_capacity(kind_count);
    let mut kind_tok_counts = Vec::with_capacity(kind_count);
    for (kidx, cset) in inputs.kind_clause_sets.iter().enumerate() {
        let tok_count = match inputs.kind_token_sets.get(kidx) {
            Some(tset) => clause_set_count_live(tset, admitted),
            None => Count(0),
        };
        let tok_u16 = match u16::try_from(tok_count.0) {
            Ok(val) => val,
            Err(..) => return Err(DirectCompileError::InvalidCapture),
        };
        kind_tok_counts.push(KindTokCount(tok_u16));
        let mut kf = 0_u8;
        if kidx < KIND_MASK_BITS {
            if state
                .base_descend
                .0
                .get(kidx >> u32::from(WORD_SHIFT))
                .is_some_and(|&word| (word & (1_u64 << (kidx & usize::from(WORD_MASK)))) != 0)
            {
                kf |= KF_DESCEND;
            }
        } else if state.base_descend_unknown == Flag::Raised {
            kf |= KF_DESCEND;
        } else {
            // Kind >= KIND_MASK_BITS without unknown descend flag stays non-descending in base.
        }
        if clause_set_intersects(cset, admitted) == Flag::Raised {
            kf |= KF_ACTIVE;
            let reuses = inputs
                .kind_reuse_tok_sets
                .get(kidx)
                .is_some_and(|rset| clause_set_intersects(rset, admitted) == Flag::Raised);
            if tok_count.0 >= 2 || reuses {
                kf |= KF_CACHE_TOKS;
            }
        }
        kind_flags.push(KindFlagBits(kf));
    }
    Ok(BaseTrieAndKindState {
        trie_live,
        kind_flags,
        kind_tok_counts,
    })
}

/// Precomputes initial binding-root and AST-traversal bitmasks before partitioning clauses.
fn collect_initial_clause_masks(
    inputs: &AdmitTableInputs<'_>,
    word_count: Count,
) -> InitialClauseMasks {
    let mut is_binding_root = vec![Flag::Lowered; inputs.clauses.len()];
    let mut binding_root_bits = vec![0_u64; word_count.0];
    for br in inputs.binding_root_clauses {
        if let Some(flag) = is_binding_root.get_mut(br.cid.0) {
            *flag = Flag::Raised;
        }
        if let Some(word) = binding_root_bits.get_mut(br.cid.0 >> u32::from(WORD_SHIFT)) {
            *word |= 1_u64 << (br.cid.0 & usize::from(WORD_MASK));
        }
    }
    let mut ast_clause_bits = vec![0_u64; word_count.0];
    for &cid in inputs.emit_by_kind.iter().flat_map(|bucket| bucket.iter()) {
        if let Some(word) = ast_clause_bits.get_mut(cid.0 >> u32::from(WORD_SHIFT)) {
            *word |= 1_u64 << (cid.0 & usize::from(WORD_MASK));
        }
    }
    InitialClauseMasks {
        is_binding_root,
        binding_root_bits: ClauseBitWords(binding_root_bits),
        semantic_screen_bits: ClauseBitWords(vec![0_u64; word_count.0]),
        ast_clause_bits: ClauseBitWords(ast_clause_bits),
    }
}

/// Finalizes partitioned clause state, base tables, and screening deltas into `AdmitTables`.
fn assemble_admit_tables(
    state: ClausePartitionState,
    base_tables: BaseTrieAndKindState,
    deltas: DeltaBuffers,
    clause_count: Count,
    trie_count: Count,
    sem_masks: SemanticAdmitMasks,
) -> Result<AdmitTables, DirectCompileError> {
    let descend_words = state.base_descend.0.len();
    let word_count = Count(state.base_admitted_bits.0.len());
    let node_idx = screening_admit_deltas::build_clause_slot_index(
        clause_count,
        word_count,
        state
            .node_tree_screens
            .iter()
            .map(|entry| ClauseId(usize::from(entry.cid))),
    )?;
    let token_idx = screening_admit_deltas::build_clause_slot_index(
        clause_count,
        word_count,
        state
            .token_tree_screens
            .iter()
            .map(|entry| ClauseId(usize::from(entry.cid))),
    )?;
    let delta_idx = screening_admit_deltas::build_clause_slot_index(
        clause_count,
        word_count,
        deltas.screened_deltas.iter().map(|delta| delta.clause),
    )?;
    let admitted_bits: Box<[BitWord]> = state
        .base_admitted_bits
        .0
        .into_iter()
        .map(BitWord)
        .collect();
    let mut guard_members = state.file_guard_members;
    guard_members.sort_unstable_by_key(|member| (member.group, member.clause));
    let file_guard_groups: Box<[FileGuardGroup]> = state
        .file_guard_reps
        .into_iter()
        .enumerate()
        .map(|(group_idx, representative)| {
            let gid = Count(group_idx);
            let start = guard_members.partition_point(|member| member.group < gid);
            let end = guard_members.partition_point(|member| member.group <= gid);
            let members: Box<[ClauseId]> = match guard_members.get(start..end) {
                Some(slice) => slice.iter().map(|member| member.clause).collect(),
                None => Box::from([]),
            };
            FileGuardGroup {
                representative,
                members,
            }
        })
        .collect();

    let mut base_admit = BaseAdmitState {
        program_id: 0,
        admitted_bits,
        base_rule_has_emit: state.base_rule_has_emit.into_boxed_slice(),
        descend_bits: state.base_descend,
        descend_words,
        descend_unknown: state.base_descend_unknown,
        has_token_roots: state.base_has_token_roots,
        needs_tokens: state.base_needs_tokens,
        needs_cfg: state.base_needs_cfg,
        needs_ancestors: state.base_needs_ancestors,
        any_unscreened: state.any_unscreened,
        trie_live: base_tables.trie_live.into_boxed_slice(),
        kind_flags: base_tables.kind_flags.into_boxed_slice(),
        kind_tok_counts: base_tables.kind_tok_counts.into_boxed_slice(),
        descend_pool: state.descend_masks.into_boxed_slice(),
        emit_screened_meta: state.emit_screened_meta.into_boxed_slice(),
        exclude_screened_meta: state.exclude_screened_meta.into_boxed_slice(),
        flat_lit_clauses: state.flat_lit_clauses.into_boxed_slice(),
        flat_lit_groups: state.flat_lit_groups.0.into_boxed_slice(),
        flat_lit_ids: state.flat_lit_ids.0.into_boxed_slice(),
        flat_regex_clauses: state.flat_regex_clauses.into_boxed_slice(),
        flat_regex_ids: state.flat_regex_ids.0.into_boxed_slice(),
        node_tree_screens: state.node_tree_screens.into_boxed_slice(),
        node_screen_bits: node_idx.bits.0,
        node_screen_slot: node_idx.slots.0,
        token_tree_screens: state.token_tree_screens.into_boxed_slice(),
        token_screen_bits: token_idx.bits.0,
        token_screen_slot: token_idx.slots.0,
        delta_trie_words: deltas.delta_trie_words.into_boxed_slice(),
        delta_kinds: deltas.delta_kinds.0.into_boxed_slice(),
        screened_deltas: deltas.screened_deltas.into_boxed_slice(),
        screened_delta_bits: delta_idx.bits.0,
        screened_delta_slot: delta_idx.slots.0,
        semantic_screen_bits: sem_masks.semantic_screen.0,
        binding_root_bits: sem_masks.binding_root.0,
        ast_clause_bits: sem_masks.ast_clauses.0,
        exclude_deltas: deltas.exclude_deltas.into_boxed_slice(),
    };
    base_admit.program_id = screening_admit_deltas::compute_program_id(
        &base_admit,
        &file_guard_groups,
        clause_count,
        trie_count,
    )
    .0;
    Ok(AdmitTables {
        file_guard_groups,
        base_admit,
    })
}

/// Builds deduplicated file-guard groups, base-admit bitsets, and per-clause screening deltas.
pub(super) fn build_admit_tables(
    inputs: &AdmitTableInputs<'_>,
) -> Result<AdmitTables, DirectCompileError> {
    let clause_count = Count(inputs.clauses.len());
    let mut state = new_partition_state(inputs.rule_count, clause_count);
    let word_count = Count(state.base_admitted_bits.0.len());
    let mut initial = collect_initial_clause_masks(inputs, word_count);
    for (idx, clause) in inputs.clauses.iter().enumerate() {
        let cid = ClauseId(idx);
        record_file_guard_group(inputs.clauses, cid, clause, &mut state);
        let is_exclude = if matches!(
            clause.extent,
            MatchExtent::Exclude(_)
                | MatchExtent::ExcludeSpan(_)
                | MatchExtent::ExcludeLine
                | MatchExtent::ExcludeBounds(..)
        ) {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        let has_semantic = if clause.required_semantic != SEMANTIC_SUMMARY_EMPTY {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        if is_exclude == Flag::Lowered {
            let cid16 = match u16::try_from(idx) {
                Ok(val) if val < u16::MAX => ClauseSlotU16(val),
                Ok(_) | Err(..) => return Err(DirectCompileError::InvalidCapture),
            };
            record_tree_screens(clause, cid16, &mut state);
            if has_semantic == Flag::Raised
                && let Some(word) = initial
                    .semantic_screen_bits
                    .0
                    .get_mut(idx >> u32::from(WORD_SHIFT))
            {
                *word |= 1_u64 << (idx & usize::from(WORD_MASK));
            }
            let needs_preorder_other = matches!(
                &clause.token_root,
                TokenRootPresence::Token(tr) if tr.flat_scope == Flag::Lowered
            ) || !matches!(clause.line_spatial, LineSpatialFilter::Any);
            if needs_preorder_other
                && let Some(word) = initial
                    .ast_clause_bits
                    .0
                    .get_mut(idx >> u32::from(WORD_SHIFT))
            {
                *word |= 1_u64 << (idx & usize::from(WORD_MASK));
            }
        }
        let is_br = initial.is_binding_root.get(idx).copied() == Some(Flag::Raised);
        if is_exclude == Flag::Lowered
            && has_semantic == Flag::Lowered
            && !is_br
            && clause.file_guards.is_empty()
            && clause.file_or_groups.is_empty()
            && clause.literal_groups.is_empty()
            && clause.regex_ids.is_empty()
        {
            record_base_admitted_clause(cid, clause, &mut state);
        } else if is_exclude == Flag::Raised {
            record_screened_exclude_clause(cid, clause, &mut state)?;
        } else {
            record_screened_emit_clause(cid, clause, &mut state)?;
        }
    }
    let base_tables = build_base_trie_and_kind_tables(inputs, &state)?;
    let deltas = screening_admit_deltas::build_delta_tables(
        inputs,
        &state.screened_clauses,
        &base_tables.trie_live,
        &base_tables.kind_flags,
    )?;
    assemble_admit_tables(
        state,
        base_tables,
        deltas,
        clause_count,
        Count(inputs.node_live.len()),
        SemanticAdmitMasks {
            semantic_screen: WordBitset(initial.semantic_screen_bits.0.into_boxed_slice()),
            binding_root: WordBitset(initial.binding_root_bits.0.into_boxed_slice()),
            ast_clauses: WordBitset(initial.ast_clause_bits.0.into_boxed_slice()),
        },
    )
}
