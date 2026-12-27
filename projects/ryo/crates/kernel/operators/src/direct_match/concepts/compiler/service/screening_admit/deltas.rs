//! Reverse incidence delta tables and bitset-driven clause-slot indices for `screening_admit`.

use super::super::super::constants::{KF_ACTIVE, KF_CACHE_TOKS, WORD_MASK, WORD_SHIFT};
use super::{AdmitTableInputs, for_each_clause_in_set};
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::internal::{ScreenedClauseDelta, TrieWordMask};
use crate::direct_match::schema::{BitWord, ClauseId, KindFlagBits};
use ryo_language::{Count, Flag};
use ryo_plan::pattern_plan::types::MatchExtent;

/// Precomputed delta lists emitted when dynamically admitting screened clauses.
pub(super) struct DeltaTables {
    /// Concatenated word-packed trie masks activated by screened clauses.
    pub(super) delta_trie_words: Vec<TrieWordMask>,
    /// Concatenated root syntax kinds activated by screened clauses.
    pub(super) delta_kinds: Vec<u16>,
    /// Per-clause delta headers for screened emit clauses.
    pub(super) screened_deltas: Vec<ScreenedClauseDelta>,
    /// Per-clause delta headers for screened exclude clauses.
    pub(super) exclude_deltas: Vec<ScreenedClauseDelta>,
}

/// Bitset and dense `cid -> slot` lookup index for bitset-driven post-parse scans.
pub(super) struct ClauseSlotIndex {
    /// Presence bitset matching `admitted_bits` words.
    pub(super) bits: Box<[u64]>,
    /// Dense `cid -> slot` table (`u16::MAX` if absent).
    pub(super) slots: Box<[u16]>,
}

/// Builds a clause presence bitset and dense `cid -> slot` lookup table for bitset-driven scans.
pub(super) fn build_clause_slot_index(
    clause_count: usize,
    word_count: usize,
    cids: impl Iterator<Item = usize>,
) -> Result<ClauseSlotIndex, DirectCompileError> {
    let mut bits = vec![0_u64; word_count];
    let mut slots = vec![u16::MAX; clause_count];
    for (slot_idx, cid) in cids.enumerate() {
        let slot16 = u16::try_from(slot_idx)
            .ok()
            .filter(|&val| val < u16::MAX)
            .ok_or(DirectCompileError::InvalidCapture)?;
        if let Some(word) = bits.get_mut(cid >> u32::from(WORD_SHIFT)) {
            *word |= 1_u64 << (cid & usize::from(WORD_MASK));
        }
        if let Some(cell) = slots.get_mut(cid) {
            *cell = slot16;
        }
    }
    Ok(ClauseSlotIndex {
        bits: bits.into_boxed_slice(),
        slots: slots.into_boxed_slice(),
    })
}

/// Returns [`Flag::Raised`] if two condition slices have identical underlying conditions in order.
fn same_condition_slice(
    left: &[crate::direct_match::schema::CompiledCondition],
    right: &[crate::direct_match::schema::CompiledCondition],
) -> Flag {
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
fn same_or_group_branches(
    lhs_group: &crate::direct_match::schema::CompiledOrGroup,
    rhs_group: &crate::direct_match::schema::CompiledOrGroup,
) -> Flag {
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
pub(super) fn same_file_guards(
    left: &crate::direct_match::schema::CompiledClause,
    right: &crate::direct_match::schema::CompiledClause,
) -> Flag {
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

/// Stateful inverter turning kind-to-clauses buckets into clause-to-kinds buckets.
struct KindBucketInverter {
    /// Output table indexed by clause ordinal.
    clause_kinds: Vec<Vec<u16>>,
}

impl KindBucketInverter {
    /// Inverts `by_kind` for `clause_count` clauses.
    fn invert(
        clause_count: Count,
        by_kind: &[Vec<ClauseId>],
    ) -> Result<Vec<Vec<u16>>, DirectCompileError> {
        let mut state = Self {
            clause_kinds: vec![Vec::new(); clause_count.0],
        };
        for (kidx, bucket) in by_kind.iter().enumerate() {
            if bucket.is_empty() {
                continue;
            }
            let k16 = u16::try_from(kidx)
                .ok()
                .ok_or(DirectCompileError::InvalidCapture)?;
            state.push_bucket(k16, bucket);
        }
        Ok(state.clause_kinds)
    }

    /// Appends `k16` into every clause bucket listed in `bucket`.
    fn push_bucket(&mut self, k16: u16, bucket: &[ClauseId]) {
        for &cid in bucket {
            if let Some(list) = self.clause_kinds.get_mut(cid.0) {
                list.push(k16);
            }
        }
    }
}

/// Accumulator merging sorted trie node IDs into 64-node `TrieWordMask` runs.
struct TrieMaskAccumulator {
    /// Concatenated word-packed trie masks.
    words: Vec<TrieWordMask>,
}

impl TrieMaskAccumulator {
    /// Creates an empty accumulator.
    fn new() -> Self {
        Self { words: Vec::new() }
    }

    /// Appends sorted trie node IDs merged into 64-node `TrieWordMask` runs.
    fn append_nodes(&mut self, nodes: &[u32]) {
        let start = self.words.len();
        for &nid in nodes {
            let word = nid >> u32::from(WORD_SHIFT);
            let bit = 1_u64 << (nid & u32::from(WORD_MASK));
            if self.words.len() > start
                && let Some(last) = self.words.last_mut()
                && last.word == word
            {
                last.mask |= bit;
            } else {
                self.words.push(TrieWordMask { word, mask: bit });
            }
        }
    }
}

/// Accumulator recording active delta kinds while filtering no-op emit kinds already covered by `base_kind_flags`.
struct DeltaKindAccumulator {
    /// Flat concatenated root syntax kind codes.
    kinds: Vec<u16>,
}

impl DeltaKindAccumulator {
    /// Creates an empty delta-kind accumulator.
    fn new() -> Self {
        Self { kinds: Vec::new() }
    }

    /// Appends active delta kinds for one screened clause, omitting emit kinds already covered by `base_kind_flags`.
    fn append_clause_kinds(
        &mut self,
        src_kinds: &[u16],
        is_exclude: Flag,
        clause: &crate::direct_match::schema::CompiledClause,
        base_kind_flags: &[KindFlagBits],
    ) {
        if is_exclude == Flag::Raised {
            self.kinds.extend_from_slice(src_kinds);
            return;
        }
        let affects_tok_cache =
            clause.root_needs_tokens == Flag::Raised || clause.reuses_root_tokens == Flag::Raised;
        for &k16 in src_kinds {
            let base_kf = base_kind_flags
                .get(usize::from(k16))
                .map_or(0_u8, |flag| flag.0);
            let already_active = (base_kf & KF_ACTIVE) != 0;
            let already_cached = (base_kf & KF_CACHE_TOKS) != 0;
            if !already_active || (affects_tok_cache && !already_cached) {
                self.kinds.push(k16);
            }
        }
    }
}

/// Collects per-clause trie-node activation lists for all screened emit and exclude clauses.
fn collect_clause_trie_nodes(
    inputs: &AdmitTableInputs<'_>,
    is_screened: &[Flag],
    is_exclude_flag: &[Flag],
    base_trie_live: &[BitWord],
) -> Result<Vec<Vec<u32>>, DirectCompileError> {
    let mut clause_trie_nodes: Vec<Vec<u32>> = vec![Vec::new(); inputs.clauses.len()];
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
    Ok(clause_trie_nodes)
}

/// Builds per-screened-clause trie-node and root-kind delta tables via a linear reverse incidence index.
pub(super) fn build_delta_tables(
    inputs: &AdmitTableInputs<'_>,
    screened_clauses: &[ClauseId],
    base_trie_live: &[BitWord],
    base_kind_flags: &[KindFlagBits],
) -> Result<DeltaTables, DirectCompileError> {
    let clause_count = Count(inputs.clauses.len());
    let emit_clause_kinds = KindBucketInverter::invert(clause_count, inputs.emit_by_kind)?;
    let exclude_clause_kinds = KindBucketInverter::invert(clause_count, inputs.exclude_by_kind)?;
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
    let clause_trie_nodes =
        collect_clause_trie_nodes(inputs, &is_screened, &is_exclude_flag, base_trie_live)?;

    let mut delta_trie = TrieMaskAccumulator::new();
    let mut delta_kinds = DeltaKindAccumulator::new();
    let mut screened_deltas = Vec::with_capacity(screened_clauses.len());
    let mut exclude_deltas = Vec::with_capacity(screened_clauses.len());

    for &cid in screened_clauses {
        let Some(clause) = inputs.clauses.get(cid.0) else {
            continue;
        };
        let is_exclude = is_exclude_flag.get(cid.0).copied().unwrap_or(Flag::Lowered);
        let trie_start_usize = delta_trie.words.len();
        let trie_start = u32::try_from(trie_start_usize)
            .ok()
            .ok_or(DirectCompileError::InvalidCapture)?;
        let nodes = clause_trie_nodes.get(cid.0).map_or(&[][..], Vec::as_slice);
        delta_trie.append_nodes(nodes);
        let trie_len = u32::try_from(delta_trie.words.len().saturating_sub(trie_start_usize))
            .ok()
            .ok_or(DirectCompileError::InvalidCapture)?;
        let kind_start_usize = delta_kinds.kinds.len();
        let kind_start = u32::try_from(kind_start_usize)
            .ok()
            .ok_or(DirectCompileError::InvalidCapture)?;
        let src_kinds = if is_exclude == Flag::Raised {
            exclude_clause_kinds
                .get(cid.0)
                .map_or(&[][..], Vec::as_slice)
        } else {
            emit_clause_kinds.get(cid.0).map_or(&[][..], Vec::as_slice)
        };
        delta_kinds.append_clause_kinds(src_kinds, is_exclude, clause, base_kind_flags);
        let kind_len = u16::try_from(delta_kinds.kinds.len().saturating_sub(kind_start_usize))
            .ok()
            .ok_or(DirectCompileError::InvalidCapture)?;
        if is_exclude == Flag::Lowered && trie_len == 0 && kind_len == 0 {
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
        if is_exclude == Flag::Raised {
            exclude_deltas.push(delta);
        } else {
            screened_deltas.push(delta);
        }
    }

    Ok(DeltaTables {
        delta_trie_words: delta_trie.words,
        delta_kinds: delta_kinds.kinds,
        screened_deltas,
        exclude_deltas,
    })
}
