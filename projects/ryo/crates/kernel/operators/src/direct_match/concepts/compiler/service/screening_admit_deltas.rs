//! Reverse incidence delta tables and bitset-driven clause-slot indices for `screening_admit`.

use crate::direct_match::concepts::compiler_screening::constants::{KF_ACTIVE, KF_CACHE_TOKS};
use crate::direct_match::concepts::compiler_screening::schema::{
    AdmitTableInputs, ClauseScreenClass, ClauseSlotIndex, DeltaBuffers, DeltaKindCodes,
    ProgramIdHash, SlotMapU16, TrieNodeId32, WordBitset, WordIndexU16,
};
use crate::direct_match::concepts::compiler_shape::constants::{WORD_MASK, WORD_SHIFT};
use crate::direct_match::concepts::compiler_shape::types::{KindCodeKey, MaskWord};
use crate::direct_match::concepts::program_ir::schema::{
    BaseAdmitState, FileGuardGroup, ScreenedClauseDelta, TrieWordMask,
};
use crate::direct_match::concepts::vm_ir::schema::{BitWord, ClauseId, KindFlagBits};
use crate::direct_match::concepts::vm_trie::schema::ClauseSet;
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::{CompiledClause, CompiledCondition, CompiledOrGroup};
use ryo_language::{Count, Flag};
use ryo_plan::pattern_plan::types::MatchExtent;

/// Builds a clause presence bitset and dense `cid -> slot` lookup map for bitset-driven scans.
pub(super) fn build_clause_slot_index(
    clause_count: Count,
    word_count: Count,
    cids: impl Iterator<Item = ClauseId>,
) -> Result<ClauseSlotIndex, DirectCompileError> {
    let mut bits = vec![0_u64; word_count.0];
    let mut slots = vec![u16::MAX; clause_count.0];
    for (slot_idx, cid) in cids.enumerate() {
        let slot16 = match u16::try_from(slot_idx) {
            Ok(val) if val < u16::MAX => val,
            Ok(_) | Err(..) => return Err(DirectCompileError::InvalidCapture),
        };
        if let Some(word) = bits.get_mut(cid.0 >> u32::from(WORD_SHIFT)) {
            *word |= 1_u64 << (cid.0 & usize::from(WORD_MASK));
        }
        if let Some(cell) = slots.get_mut(cid.0) {
            *cell = slot16;
        }
    }
    Ok(ClauseSlotIndex {
        bits: WordBitset(bits.into_boxed_slice()),
        slots: SlotMapU16(slots.into_boxed_slice()),
    })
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
fn same_or_group_branches(lhs_group: &CompiledOrGroup, rhs_group: &CompiledOrGroup) -> Flag {
    if lhs_group.0.len() != rhs_group.0.len() {
        return Flag::Lowered;
    }
    for (lhs_branch, rhs_branch) in lhs_group.0.iter().zip(&rhs_group.0) {
        if same_condition_slice(lhs_branch, rhs_branch) == Flag::Lowered {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Returns whether two clauses have identical file guards and file-OR groups.
pub(super) fn same_file_guards(left: &CompiledClause, right: &CompiledClause) -> Flag {
    if left.file_or_groups.len() != right.file_or_groups.len()
        || same_condition_slice(&left.file_guards, &right.file_guards) == Flag::Lowered
    {
        return Flag::Lowered;
    }
    for (lhs_group, rhs_group) in left.file_or_groups.iter().zip(&right.file_or_groups) {
        if same_or_group_branches(lhs_group, rhs_group) == Flag::Lowered {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Appends `k16` into every clause bucket listed in `bucket`.
pub(super) fn push_kind_bucket(
    k16: KindCodeKey,
    bucket: &[ClauseId],
    clause_kinds: &mut [Vec<KindCodeKey>],
) {
    for &cid in bucket {
        if let Some(list) = clause_kinds.get_mut(cid.0) {
            list.push(k16);
        }
    }
}

/// Inverts kind-to-clauses buckets into clause-to-kinds buckets for `clause_count` clauses.
fn invert_kind_buckets(
    clause_count: Count,
    by_kind: &[Vec<ClauseId>],
) -> Result<Vec<Vec<KindCodeKey>>, DirectCompileError> {
    let mut clause_kinds: Vec<Vec<KindCodeKey>> = vec![Vec::new(); clause_count.0];
    for (kidx, bucket) in by_kind.iter().enumerate() {
        if bucket.is_empty() {
            continue;
        }
        let k16 = match u16::try_from(kidx) {
            Ok(val) => KindCodeKey(val),
            Err(..) => return Err(DirectCompileError::InvalidCapture),
        };
        push_kind_bucket(k16, bucket, &mut clause_kinds);
    }
    Ok(clause_kinds)
}

/// Appends sorted trie node IDs merged into 64-node `TrieWordMask` runs.
pub(super) fn append_trie_nodes(nodes: &[TrieNodeId32], words: &mut Vec<TrieWordMask>) {
    let start = words.len();
    for &nid in nodes {
        let word = nid.0 >> u32::from(WORD_SHIFT);
        let bit = 1_u64 << (nid.0 & u32::from(WORD_MASK));
        if words.len() > start
            && let Some(last) = words.last_mut()
            && last.word == word
        {
            last.mask |= bit;
        } else {
            words.push(TrieWordMask { word, mask: bit });
        }
    }
}

/// Appends all delta kinds for one screened exclude clause.
pub(super) fn append_exclude_clause_kinds(src_kinds: &[KindCodeKey], kinds: &mut DeltaKindCodes) {
    kinds.0.extend(src_kinds.iter().map(|kind| kind.0));
}

/// Appends active delta kinds for one screened emit clause, omitting kinds already covered by `base_kind_flags`.
pub(super) fn append_emit_clause_kinds(
    src_kinds: &[KindCodeKey],
    clause: &CompiledClause,
    base_kind_flags: &[KindFlagBits],
    kinds: &mut DeltaKindCodes,
) {
    let affects_tok_cache =
        clause.root_needs_tokens == Flag::Raised || clause.reuses_root_tokens == Flag::Raised;
    for &k16 in src_kinds {
        let base_kf = match base_kind_flags.get(usize::from(k16.0)) {
            Some(flag) => flag.0,
            None => 0_u8,
        };
        let already_active = (base_kf & KF_ACTIVE) != 0;
        let already_cached = (base_kf & KF_CACHE_TOKS) != 0;
        if !already_active || (affects_tok_cache && !already_cached) {
            kinds.0.push(k16.0);
        }
    }
}

/// Records `node_id` for every screened emit or exclude clause bit set in `mask`.
pub(super) fn record_word_for_all_screened(
    word_idx: WordIndexU16,
    mask: MaskWord,
    node_id: TrieNodeId32,
    classes: &[ClauseScreenClass],
    lists: &mut [Vec<TrieNodeId32>],
) {
    let base = usize::from(word_idx.0) << usize::from(WORD_SHIFT);
    let mut rem = mask.0;
    while rem != 0 {
        let bit = match usize::try_from(rem.trailing_zeros()) {
            Ok(val) => val,
            Err(..) => break,
        };
        rem &= rem - 1;
        let cidx = base | bit;
        if matches!(
            classes.get(cidx),
            Some(ClauseScreenClass::ScreenedEmit | ClauseScreenClass::ScreenedExclude)
        ) && let Some(list) = lists.get_mut(cidx)
        {
            list.push(node_id);
        }
    }
}

/// Records `node_id` for every screened exclude clause bit set in `mask`.
pub(super) fn record_word_for_excludes_only(
    word_idx: WordIndexU16,
    mask: MaskWord,
    node_id: TrieNodeId32,
    classes: &[ClauseScreenClass],
    lists: &mut [Vec<TrieNodeId32>],
) {
    let base = usize::from(word_idx.0) << usize::from(WORD_SHIFT);
    let mut rem = mask.0;
    while rem != 0 {
        let bit = match usize::try_from(rem.trailing_zeros()) {
            Ok(val) => val,
            Err(..) => break,
        };
        rem &= rem - 1;
        let cidx = base | bit;
        if classes.get(cidx) == Some(&ClauseScreenClass::ScreenedExclude)
            && let Some(list) = lists.get_mut(cidx)
        {
            list.push(node_id);
        }
    }
}

/// Records `node_id` for all screened emit and exclude clauses in `set`.
pub(super) fn record_set_for_all_screened(
    set: &ClauseSet,
    node_id: TrieNodeId32,
    classes: &[ClauseScreenClass],
    lists: &mut [Vec<TrieNodeId32>],
) {
    if set.mask0 != 0 {
        record_word_for_all_screened(
            WordIndexU16(set.word0),
            MaskWord(set.mask0),
            node_id,
            classes,
            lists,
        );
    }
    for &(word_idx, mask) in &set.extra {
        if mask != 0 {
            record_word_for_all_screened(
                WordIndexU16(word_idx),
                MaskWord(mask),
                node_id,
                classes,
                lists,
            );
        }
    }
}

/// Records `node_id` for screened exclude clauses in `set` (base-live trie node).
pub(super) fn record_set_for_excludes_only(
    set: &ClauseSet,
    node_id: TrieNodeId32,
    classes: &[ClauseScreenClass],
    lists: &mut [Vec<TrieNodeId32>],
) {
    if set.mask0 != 0 {
        record_word_for_excludes_only(
            WordIndexU16(set.word0),
            MaskWord(set.mask0),
            node_id,
            classes,
            lists,
        );
    }
    for &(word_idx, mask) in &set.extra {
        if mask != 0 {
            record_word_for_excludes_only(
                WordIndexU16(word_idx),
                MaskWord(mask),
                node_id,
                classes,
                lists,
            );
        }
    }
}

/// Collects per-clause trie-node activation lists for all screened emit and exclude clauses.
fn collect_clause_trie_nodes(
    inputs: &AdmitTableInputs<'_>,
    classes: &[ClauseScreenClass],
    base_trie_live: &[BitWord],
) -> Result<Vec<Vec<TrieNodeId32>>, DirectCompileError> {
    let mut clause_trie_nodes: Vec<Vec<TrieNodeId32>> = vec![Vec::new(); inputs.clauses.len()];
    for (nid, set) in inputs.node_live.iter().enumerate() {
        let n32 = match u32::try_from(nid) {
            Ok(val) => TrieNodeId32(val),
            Err(..) => return Err(DirectCompileError::InvalidCapture),
        };
        let base_live = base_trie_live
            .get(nid >> u32::from(WORD_SHIFT))
            .is_some_and(|word| (word.0 & (1_u64 << (nid & usize::from(WORD_MASK)))) != 0);
        if base_live {
            record_set_for_excludes_only(set, n32, classes, &mut clause_trie_nodes);
        } else {
            record_set_for_all_screened(set, n32, classes, &mut clause_trie_nodes);
        }
    }
    Ok(clause_trie_nodes)
}

/// Classifies every clause as base-admitted, screened emit, or screened exclude.
fn classify_screened_clauses(
    clauses: &[CompiledClause],
    screened_clauses: &[ClauseId],
) -> Vec<ClauseScreenClass> {
    let mut classes = vec![ClauseScreenClass::BaseAdmitted; clauses.len()];
    for &cid in screened_clauses {
        let Some(clause) = clauses.get(cid.0) else {
            continue;
        };
        let class = if matches!(
            clause.extent,
            MatchExtent::Exclude(_)
                | MatchExtent::ExcludeSpan(_)
                | MatchExtent::ExcludeLine
                | MatchExtent::ExcludeBounds(..)
        ) {
            ClauseScreenClass::ScreenedExclude
        } else {
            ClauseScreenClass::ScreenedEmit
        };
        if let Some(slot) = classes.get_mut(cid.0) {
            *slot = class;
        }
    }
    classes
}

/// Builds per-screened-clause trie-node and root-kind delta buffers via a linear reverse incidence index.
pub(super) fn build_delta_tables(
    inputs: &AdmitTableInputs<'_>,
    screened_clauses: &[ClauseId],
    base_trie_live: &[BitWord],
    base_kind_flags: &[KindFlagBits],
) -> Result<DeltaBuffers, DirectCompileError> {
    let clause_count = Count(inputs.clauses.len());
    let emit_clause_kinds = invert_kind_buckets(clause_count, inputs.emit_by_kind)?;
    let exclude_clause_kinds = invert_kind_buckets(clause_count, inputs.exclude_by_kind)?;
    let classes = classify_screened_clauses(inputs.clauses, screened_clauses);
    let clause_trie_nodes = collect_clause_trie_nodes(inputs, &classes, base_trie_live)?;

    let mut delta_trie_words: Vec<TrieWordMask> = Vec::with_capacity(screened_clauses.len());
    let mut delta_kinds = DeltaKindCodes(Vec::with_capacity(screened_clauses.len()));
    let mut screened_deltas = Vec::with_capacity(screened_clauses.len());
    let mut exclude_deltas = Vec::with_capacity(screened_clauses.len());

    for &cid in screened_clauses {
        let Some(clause) = inputs.clauses.get(cid.0) else {
            continue;
        };
        let Some(&class) = classes.get(cid.0) else {
            continue;
        };
        let trie_start_usize = delta_trie_words.len();
        let trie_start = match u32::try_from(trie_start_usize) {
            Ok(val) => val,
            Err(..) => return Err(DirectCompileError::InvalidCapture),
        };
        let nodes = match clause_trie_nodes.get(cid.0) {
            Some(list) => list.as_slice(),
            None => &[],
        };
        append_trie_nodes(nodes, &mut delta_trie_words);
        let trie_len = match u32::try_from(delta_trie_words.len().saturating_sub(trie_start_usize))
        {
            Ok(val) => val,
            Err(..) => return Err(DirectCompileError::InvalidCapture),
        };
        let kind_start_usize = delta_kinds.0.len();
        let kind_start = match u32::try_from(kind_start_usize) {
            Ok(val) => val,
            Err(..) => return Err(DirectCompileError::InvalidCapture),
        };
        if class == ClauseScreenClass::ScreenedExclude {
            let src_kinds = match exclude_clause_kinds.get(cid.0) {
                Some(list) => list.as_slice(),
                None => &[],
            };
            append_exclude_clause_kinds(src_kinds, &mut delta_kinds);
        } else {
            let src_kinds = match emit_clause_kinds.get(cid.0) {
                Some(list) => list.as_slice(),
                None => &[],
            };
            append_emit_clause_kinds(src_kinds, clause, base_kind_flags, &mut delta_kinds);
        }
        let kind_len = match u16::try_from(delta_kinds.0.len().saturating_sub(kind_start_usize)) {
            Ok(val) => val,
            Err(..) => return Err(DirectCompileError::InvalidCapture),
        };
        if class != ClauseScreenClass::ScreenedExclude && trie_len == 0 && kind_len == 0 {
            continue;
        }
        let delta = ScreenedClauseDelta {
            clause: cid,
            trie_start,
            trie_len,
            kind_start,
            kind_len,
            root_needs_tokens: clause.root_needs_tokens,
            reuses_root_tokens: clause.reuses_root_tokens,
        };
        if class == ClauseScreenClass::ScreenedExclude {
            exclude_deltas.push(delta);
        } else {
            screened_deltas.push(delta);
        }
    }

    Ok(DeltaBuffers {
        delta_trie_words,
        delta_kinds,
        screened_deltas,
        exclude_deltas,
    })
}

/// Convert a non-negative `Count` to a `MaskWord` without narrowing casts.
#[inline]
fn count_to_mask_word(count: Count) -> MaskWord {
    MaskWord(match u64::try_from(count.0) {
        Ok(val) => val,
        Err(..) => u64::MAX,
    })
}

/// Mixes one 64-bit little-endian word into a 64-bit FNV-1a running digest.
fn fnv_mix_u64(hash: ProgramIdHash, word: MaskWord) -> ProgramIdHash {
    const FNV_PRIME: u64 = 0x0100_0000_01b3;
    let [b0, b1, b2, b3, b4, b5, b6, b7] = word.0.to_le_bytes();
    let mut acc = hash.0;
    acc = (acc ^ u64::from(b0)).wrapping_mul(FNV_PRIME);
    acc = (acc ^ u64::from(b1)).wrapping_mul(FNV_PRIME);
    acc = (acc ^ u64::from(b2)).wrapping_mul(FNV_PRIME);
    acc = (acc ^ u64::from(b3)).wrapping_mul(FNV_PRIME);
    acc = (acc ^ u64::from(b4)).wrapping_mul(FNV_PRIME);
    acc = (acc ^ u64::from(b5)).wrapping_mul(FNV_PRIME);
    acc = (acc ^ u64::from(b6)).wrapping_mul(FNV_PRIME);
    acc = (acc ^ u64::from(b7)).wrapping_mul(FNV_PRIME);
    ProgramIdHash(acc)
}

/// Hashes base admission bitsets, kind tables, and screened clause metadata into `hash`.
fn hash_base_admit_tables(
    mut hash: ProgramIdHash,
    base: &BaseAdmitState,
    clause_count: Count,
    trie_count: Count,
) -> ProgramIdHash {
    hash = fnv_mix_u64(hash, count_to_mask_word(clause_count));
    hash = fnv_mix_u64(hash, count_to_mask_word(trie_count));
    hash = fnv_mix_u64(hash, count_to_mask_word(Count(base.descend_words)));
    let mut base_flags = 0_u64;
    if base.descend_unknown == Flag::Raised {
        base_flags |= 1;
    }
    if base.has_token_roots == Flag::Raised {
        base_flags |= 2;
    }
    if base.needs_tokens == Flag::Raised {
        base_flags |= 4;
    }
    if base.needs_cfg == Flag::Raised {
        base_flags |= 8;
    }
    if base.needs_ancestors == Flag::Raised {
        base_flags |= 16;
    }
    if base.any_unscreened == Flag::Raised {
        base_flags |= 32;
    }
    hash = fnv_mix_u64(hash, MaskWord(base_flags));
    for word in &base.admitted_bits {
        hash = fnv_mix_u64(hash, MaskWord(word.0));
    }
    for &flag in &base.base_rule_has_emit {
        let bit = if flag == Flag::Raised { 1_u64 } else { 0_u64 };
        hash = fnv_mix_u64(hash, MaskWord(bit));
    }
    for &word in &base.descend_bits.0 {
        hash = fnv_mix_u64(hash, MaskWord(word));
    }
    for word in &base.trie_live {
        hash = fnv_mix_u64(hash, MaskWord(word.0));
    }
    for kf in &base.kind_flags {
        hash = fnv_mix_u64(hash, MaskWord(u64::from(kf.0)));
    }
    for kt in &base.kind_tok_counts {
        hash = fnv_mix_u64(hash, MaskWord(u64::from(kt.0)));
    }
    for meta in base
        .emit_screened_meta
        .iter()
        .chain(base.exclude_screened_meta.iter())
    {
        let packed = u64::from(meta.cid)
            | (u64::from(meta.rule) << 16)
            | (u64::from(meta.descend_idx) << 32)
            | (u64::from(meta.flags) << 48);
        hash = fnv_mix_u64(hash, MaskWord(packed));
    }
    hash
}

/// Hashes flattened screens, delta tables, semantic bitsets, and file-guard groups into `hash`.
fn hash_delta_and_guard_tables(
    mut hash: ProgramIdHash,
    base: &BaseAdmitState,
    file_guard_groups: &[FileGuardGroup],
) -> ProgramIdHash {
    for entry in &base.flat_lit_clauses {
        let packed = u64::from(entry.cid)
            | (u64::from(entry.group_len) << 16)
            | (u64::from(entry.group_start) << 32);
        hash = fnv_mix_u64(hash, MaskWord(packed));
    }
    for &(start, len) in &base.flat_lit_groups {
        hash = fnv_mix_u64(hash, MaskWord(u64::from(start) | (u64::from(len) << 32)));
    }
    for &id in &base.flat_lit_ids {
        hash = fnv_mix_u64(hash, MaskWord(u64::from(id)));
    }
    for entry in &base.flat_regex_clauses {
        let packed = u64::from(entry.cid)
            | (u64::from(entry.id_len) << 16)
            | (u64::from(entry.id_start) << 32);
        hash = fnv_mix_u64(hash, MaskWord(packed));
    }
    for &id in &base.flat_regex_ids {
        hash = fnv_mix_u64(hash, MaskWord(u64::from(id)));
    }
    for tw in &base.delta_trie_words {
        hash = fnv_mix_u64(hash, MaskWord(u64::from(tw.word)));
        hash = fnv_mix_u64(hash, MaskWord(tw.mask));
    }
    for &kind in &base.delta_kinds {
        hash = fnv_mix_u64(hash, MaskWord(u64::from(kind)));
    }
    for delta in base
        .screened_deltas
        .iter()
        .chain(base.exclude_deltas.iter())
    {
        hash = fnv_mix_u64(hash, count_to_mask_word(Count(delta.clause.0)));
        hash = fnv_mix_u64(
            hash,
            MaskWord(u64::from(delta.trie_start) | (u64::from(delta.trie_len) << 32)),
        );
        hash = fnv_mix_u64(
            hash,
            MaskWord(u64::from(delta.kind_start) | (u64::from(delta.kind_len) << 32)),
        );
    }
    for &word in base
        .semantic_screen_bits
        .iter()
        .chain(base.binding_root_bits.iter())
        .chain(base.ast_clause_bits.iter())
    {
        hash = fnv_mix_u64(hash, MaskWord(word));
    }
    for group in file_guard_groups {
        hash = fnv_mix_u64(hash, count_to_mask_word(Count(group.representative.0)));
        hash = fnv_mix_u64(hash, count_to_mask_word(Count(group.members.len())));
    }
    for &member in file_guard_groups
        .iter()
        .flat_map(|group| group.members.iter())
    {
        hash = fnv_mix_u64(hash, count_to_mask_word(Count(member.0)));
    }
    ProgramIdHash(hash.0 | 1)
}

/// Computes a deterministic non-zero 64-bit FNV-1a program identity over finalized admission tables.
pub(super) fn compute_program_id(
    base: &BaseAdmitState,
    file_guard_groups: &[FileGuardGroup],
    clause_count: Count,
    trie_count: Count,
) -> ProgramIdHash {
    const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    let hash = hash_base_admit_tables(ProgramIdHash(FNV_OFFSET), base, clause_count, trie_count);
    hash_delta_and_guard_tables(hash, base, file_guard_groups)
}
