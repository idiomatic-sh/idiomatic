//! File-guard deduplication groups and unified per-clause activation tables.

use super::super::types::{AdmitBuffers, FileGuardArena, IncidenceIndex, TrieNodeIndex};
use crate::direct_match::concepts::compiler_screening::schema::{
    AdmitTableInputs, AdmitTables, AlwaysAdmitAcc, ClauseSlotU16, DescendKey, FileGuardSlice,
    FileGuardSpan, FileGuardTag, FlatLitSpans, FlatScreenIds, TrieNodeId32, WordIndexU16,
};
use crate::direct_match::concepts::compiler_shape::constants::{WORD_BITS, WORD_MASK, WORD_SHIFT};
use crate::direct_match::concepts::compiler_shape::types::{KindCodeKey, MaskWord};
use crate::direct_match::concepts::program_ir::constants::{
    SC_DESCEND_UNKNOWN, SC_HAS_TOKEN_ROOT, SC_IS_EXCLUDE, SC_NEEDS_ANCESTORS, SC_NEEDS_CFG,
    SC_NEEDS_TOKENS,
};
use crate::direct_match::concepts::program_ir::schema::{
    BaseAdmitState, ClauseActivation, FileGuardGroup, FlatLitClause, FlatRegexClause,
    TokenRootPresence, TrieWordMask,
};
use crate::direct_match::concepts::screen_ir::schema::ScreenId;
use crate::direct_match::concepts::vm_ir::schema::{
    BitWord, ClauseId, DESCEND_BITS_EMPTY, DescendBits, KindFlagBits, KindTokCount,
    RequiredAdjacentToken,
};
use crate::direct_match::concepts::vm_trie::schema::ClauseSet;
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::{CompiledClause, CompiledOrGroup};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::walk::concepts::syntax_tree::schema::SEMANTIC_SUMMARY_EMPTY;
use ryo_language::{Count, Flag};
use ryo_plan::pattern_plan::types::{LineSpatialFilter, MatchExtent};

/// Kind-flag bit marking a syntax kind as requiring subtree descent.
const KF_DESCEND: u8 = 1;
/// Kind-flag bit marking a syntax kind as having an active dispatch trie.
const KF_ACTIVE: u8 = 2;
/// Kind-flag bit marking a syntax kind as reusing cached root tokens.
const KF_CACHE_TOKS: u8 = 4;
/// Number of syntax kinds represented in `DescendBits` before the unknown tail.
const KNOWN_KIND_LIMIT: usize = 1024;
/// Minimum root-token clause count triggering `KF_CACHE_TOKS`.
const CACHE_TOKS_THRESHOLD: u16 = 2;

impl<'a> FileGuardArena<'a> {
    /// Appends one file-OR group's borrowed condition tags into `self.tags`.
    fn push_or_group(&mut self, group: &'a CompiledOrGroup) {
        self.tags.push(FileGuardTag::OrGroup);
        for branch in &group.0 {
            self.tags.push(FileGuardTag::OrBranch);
            self.tags
                .extend(branch.iter().map(|c| FileGuardTag::Cond(&c.condition)));
        }
    }

    /// Serializes `clause`'s file guards and file-OR groups into `self.tags` and returns its span.
    fn push_clause(&mut self, cid: ClauseId, clause: &'a CompiledClause) -> FileGuardSpan {
        let start = Count(self.tags.len());
        self.tags.extend(
            clause
                .file_guards
                .iter()
                .map(|c| FileGuardTag::Cond(&c.condition)),
        );
        for group in &clause.file_or_groups {
            self.push_or_group(group);
        }
        FileGuardSpan {
            group: Count(0),
            clause: cid,
            start,
            end: Count(self.tags.len()),
        }
    }
}

impl IncidenceIndex {
    /// Appends `k16` into every clause listed in `bucket`.
    fn push_bucket(&mut self, k16: KindCodeKey, bucket: &[ClauseId]) {
        for &cid in bucket {
            if let Some(list) = self.clause_kinds.get_mut(cid.0) {
                list.push(k16);
            }
        }
    }
}

/// Inverts kind-to-clauses buckets into clause-to-kinds buckets for `clause_count` clauses.
fn invert_kind_buckets(
    clause_count: Count,
    by_kind: &[Vec<ClauseId>],
) -> Result<Vec<Vec<KindCodeKey>>, DirectCompileError> {
    let mut index = IncidenceIndex {
        clause_kinds: vec![Vec::new(); clause_count.0],
    };
    for (kidx, bucket) in by_kind.iter().enumerate() {
        if bucket.is_empty() {
            continue;
        }
        let Ok(k16) = u16::try_from(kidx) else {
            return Err(DirectCompileError::InvalidCapture);
        };
        index.push_bucket(KindCodeKey(k16), bucket);
    }
    Ok(index.clause_kinds)
}

impl TrieNodeIndex {
    /// Records `node_id` for every clause bit set in `mask`.
    fn record_word(&mut self, word_idx: WordIndexU16, mask: MaskWord, node_id: TrieNodeId32) {
        let base = usize::from(word_idx.0) << usize::from(WORD_SHIFT);
        let mut rem = mask.0;
        while rem != 0 {
            let Ok(bit) = usize::try_from(rem.trailing_zeros()) else {
                break;
            };
            rem &= rem - 1;
            if let Some(list) = self.lists.get_mut(base | bit) {
                list.push(node_id);
            }
        }
    }

    /// Records `node_id` for every clause bit in `set`.
    fn record_set(&mut self, set: &ClauseSet, node_id: TrieNodeId32) {
        if set.mask0 != 0 {
            self.record_word(WordIndexU16(set.word0), MaskWord(set.mask0), node_id);
        }
        for &(word_idx, mask) in &set.extra {
            if mask != 0 {
                self.record_word(WordIndexU16(word_idx), MaskWord(mask), node_id);
            }
        }
    }
}

/// Collects per-clause trie-node activation lists across ALL clauses via a single reverse scan.
fn collect_clause_trie_nodes(
    clause_count: Count,
    node_live: &[ClauseSet],
) -> Result<Vec<Vec<TrieNodeId32>>, DirectCompileError> {
    let mut index = TrieNodeIndex {
        lists: vec![Vec::new(); clause_count.0],
    };
    for (nid, set) in node_live.iter().enumerate() {
        let Ok(n32) = u32::try_from(nid) else {
            return Err(DirectCompileError::InvalidCapture);
        };
        index.record_set(set, TrieNodeId32(n32));
    }
    Ok(index.lists)
}

/// Builds deduplicated file-guard equivalence groups across all clauses in O(N) via a flat tag arena.
fn build_file_guard_groups(clauses: &[CompiledClause]) -> Box<[FileGuardGroup]> {
    let mut arena = FileGuardArena {
        tags: Vec::with_capacity(clauses.len().saturating_mul(2)),
    };
    let mut spans: Vec<FileGuardSpan> = Vec::with_capacity(clauses.len());
    for (idx, clause) in clauses.iter().enumerate() {
        if clause.file_guards.is_empty() && clause.file_or_groups.is_empty() {
            continue;
        }
        spans.push(arena.push_clause(ClauseId(idx), clause));
    }
    let mut group_count = 0_usize;
    let mut index: FxHashMap<FileGuardSlice<'_>, Count> = FxHashMap::with_hasher(FxBuildHasher);
    for span in &mut spans {
        let Some(slice) = arena.tags.get(span.start.0..span.end.0) else {
            continue;
        };
        let key = FileGuardSlice(slice);
        span.group = if let Some(&existing) = index.get(&key) {
            existing
        } else {
            let next = Count(group_count);
            group_count += 1;
            index.extend([(key, next)]);
            next
        };
    }
    spans.sort_unstable_by_key(|m| (m.group, m.clause));
    (0..group_count)
        .filter_map(|gid| {
            let group_id = Count(gid);
            let start = spans.partition_point(|m| m.group < group_id);
            let end = spans.partition_point(|m| m.group <= group_id);
            let slice = spans.get(start..end)?;
            let representative = slice.first()?.clause;
            Some(FileGuardGroup {
                representative,
                members: slice.iter().map(|m| m.clause).collect(),
            })
        })
        .collect()
}

impl AdmitBuffers {
    /// Appends sorted trie node IDs merged into 64-node `TrieWordMask` runs.
    fn append_trie_nodes(&mut self, nodes: &[TrieNodeId32]) {
        let start = self.delta_trie_words.len();
        for &nid in nodes {
            let word = nid.0 >> u32::from(WORD_SHIFT);
            let bit = 1_u64 << (nid.0 & u32::from(WORD_MASK));
            if self.delta_trie_words.len() > start
                && let Some(last) = self.delta_trie_words.last_mut()
                && last.word == word
            {
                last.mask |= bit;
            } else {
                self.delta_trie_words.push(TrieWordMask { word, mask: bit });
            }
        }
    }

    /// Appends one literal disjunction group into `flat_lit_ids` and `flat_lit_groups`.
    fn push_lit_group(&mut self, group: &[ScreenId]) -> Result<(), DirectCompileError> {
        let Ok(id_start) = u32::try_from(self.flat_lit_ids.0.len()) else {
            return Err(DirectCompileError::LiteralAutomaton);
        };
        for id in group {
            let Ok(id32) = u32::try_from(id.0) else {
                return Err(DirectCompileError::LiteralAutomaton);
            };
            self.flat_lit_ids.0.push(id32);
        }
        let Ok(glen) = u16::try_from(group.len()) else {
            return Err(DirectCompileError::LiteralAutomaton);
        };
        self.flat_lit_groups.0.push((id_start, glen));
        Ok(())
    }

    /// Flattens one clause's literal groups and regex IDs into contiguous screening tables.
    fn append_flat_screens(
        &mut self,
        cid16: ClauseSlotU16,
        clause: &CompiledClause,
    ) -> Result<(), DirectCompileError> {
        if !clause.literal_groups.is_empty() {
            let Ok(group_start) = u32::try_from(self.flat_lit_groups.0.len()) else {
                return Err(DirectCompileError::LiteralAutomaton);
            };
            for group in &clause.literal_groups {
                self.push_lit_group(group)?;
            }
            let Ok(group_len) = u16::try_from(clause.literal_groups.len()) else {
                return Err(DirectCompileError::LiteralAutomaton);
            };
            self.flat_lit_clauses.push(FlatLitClause {
                cid: cid16.0,
                group_start,
                group_len,
            });
        }
        if !clause.regex_ids.is_empty() {
            let Ok(id_start) = u32::try_from(self.flat_regex_ids.0.len()) else {
                return Err(DirectCompileError::LiteralAutomaton);
            };
            for id in &clause.regex_ids {
                let Ok(id32) = u32::try_from(id.0) else {
                    return Err(DirectCompileError::LiteralAutomaton);
                };
                self.flat_regex_ids.0.push(id32);
            }
            let Ok(id_len) = u16::try_from(clause.regex_ids.len()) else {
                return Err(DirectCompileError::LiteralAutomaton);
            };
            self.flat_regex_clauses.push(FlatRegexClause {
                cid: cid16.0,
                id_start,
                id_len,
            });
        }
        Ok(())
    }

    /// Merges one always-admitted emit clause's activation into `self.always`.
    fn merge_always_clause(
        &mut self,
        clause: &CompiledClause,
        act: &ClauseActivation,
        kinds: &[KindCodeKey],
    ) {
        self.always.flags |= act.flags & !SC_IS_EXCLUDE;
        for (dst, &src) in self
            .always
            .file_descend
            .0
            .iter_mut()
            .zip(&clause.descend_bits.0)
        {
            *dst |= src;
        }
        if let Ok(tstart) = usize::try_from(act.trie_start)
            && let Ok(tlen) = usize::try_from(act.trie_len)
            && let Some(words) = self.delta_trie_words.get(tstart..tstart + tlen)
        {
            for &entry in words {
                if let Ok(word_idx) = usize::try_from(entry.word)
                    && let Some(word) = self.always.trie_live.get_mut(word_idx)
                {
                    word.0 |= entry.mask;
                }
            }
        }
        for &k16 in kinds {
            let kidx = usize::from(k16.0);
            if let Some(flag) = self.always.kind_flags.get_mut(kidx) {
                flag.0 |= KF_ACTIVE;
            }
            if clause.root_needs_tokens == Flag::Raised
                && let Some(count) = self.always.kind_tok_counts.get_mut(kidx)
            {
                count.0 = count.0.saturating_add(1);
            }
            let count_ge_two = self
                .always
                .kind_tok_counts
                .get(kidx)
                .is_some_and(|count| count.0 >= CACHE_TOKS_THRESHOLD);
            if (clause.reuses_root_tokens == Flag::Raised || count_ge_two)
                && let Some(flag) = self.always.kind_flags.get_mut(kidx)
            {
                flag.0 |= KF_CACHE_TOKS;
            }
        }
    }

    /// Sets `KF_DESCEND` on `self.always.kind_flags` for all bits set in `self.always.file_descend`.
    fn finalize_always_descend(&mut self) {
        for (word_idx, word) in self.always.file_descend.0.into_iter().enumerate() {
            if word != 0
                && let Ok(w16) = u16::try_from(word_idx)
            {
                self.mark_always_descend_word(WordIndexU16(w16), MaskWord(word));
            }
        }
        if (self.always.flags & SC_DESCEND_UNKNOWN) != 0
            && let Some(tail) = self.always.kind_flags.get_mut(KNOWN_KIND_LIMIT..)
        {
            for kf in tail {
                kf.0 |= KF_DESCEND;
            }
        }
    }

    /// Sets `KF_DESCEND` on `self.always.kind_flags` for every set bit in one 64-bit word.
    fn mark_always_descend_word(&mut self, word_idx: WordIndexU16, mask: MaskWord) {
        let base_kind = usize::from(word_idx.0) << usize::from(WORD_SHIFT);
        let mut rem = mask.0;
        while rem != 0 {
            let Ok(bit) = usize::try_from(rem.trailing_zeros()) else {
                break;
            };
            rem &= rem - 1;
            if let Some(kf) = self.always.kind_flags.get_mut(base_kind | bit) {
                kf.0 |= KF_DESCEND;
            }
        }
    }
}

/// Builds deduplicated file-guard groups and unified per-clause activation tables.
pub(super) fn build_admit_tables(
    inputs: &AdmitTableInputs<'_>,
) -> Result<AdmitTables, DirectCompileError> {
    let clause_count = Count(inputs.clauses.len());
    let word_count = clause_count.0.div_ceil(WORD_BITS);
    let file_guard_groups = build_file_guard_groups(inputs.clauses);
    let emit_kinds = invert_kind_buckets(clause_count, inputs.emit_by_kind)?;
    let exclude_kinds = invert_kind_buckets(clause_count, inputs.exclude_by_kind)?;
    let clause_trie_nodes = collect_clause_trie_nodes(clause_count, inputs.node_live)?;

    let mut binding_root_bits = vec![0_u64; word_count];
    for br in inputs.binding_root_clauses {
        if let Some(word) = binding_root_bits.get_mut(br.cid.0 >> u32::from(WORD_SHIFT)) {
            *word |= 1_u64 << (br.cid.0 & usize::from(WORD_MASK));
        }
    }
    let mut ast_clause_bits = vec![0_u64; word_count];
    for &cid in inputs.emit_by_kind.iter().flat_map(|bucket| bucket.iter()) {
        if let Some(word) = ast_clause_bits.get_mut(cid.0 >> u32::from(WORD_SHIFT)) {
            *word |= 1_u64 << (cid.0 & usize::from(WORD_MASK));
        }
    }

    let mut emit_clause_bits = vec![0_u64; word_count];
    let mut always_emit_bits = vec![0_u64; word_count];
    let mut node_screen_bits = vec![0_u64; word_count];
    let mut token_screen_bits = vec![0_u64; word_count];
    let mut semantic_screen_bits = vec![0_u64; word_count];
    let mut descend_pool: Vec<DescendBits> = Vec::with_capacity(clause_count.0);
    let mut descend_index: FxHashMap<DescendKey, Count> = FxHashMap::with_hasher(FxBuildHasher);
    let mut activations = Vec::with_capacity(clause_count.0);
    let mut delta_kinds: Vec<u16> = Vec::with_capacity(clause_count.0);
    let mut exclude_deltas: Vec<ClauseId> = Vec::with_capacity(clause_count.0);
    let kind_count = inputs.emit_by_kind.len();
    let trie_word_count = inputs.node_live.len().div_ceil(WORD_BITS);
    let mut always_rule_has_emit = vec![Flag::Lowered; inputs.rule_count.0];
    let mut bufs = AdmitBuffers {
        delta_trie_words: Vec::with_capacity(clause_count.0),
        flat_lit_clauses: Vec::with_capacity(clause_count.0),
        flat_lit_groups: FlatLitSpans(Vec::with_capacity(clause_count.0)),
        flat_lit_ids: FlatScreenIds(Vec::with_capacity(clause_count.0)),
        flat_regex_clauses: Vec::with_capacity(clause_count.0),
        flat_regex_ids: FlatScreenIds(Vec::with_capacity(clause_count.0)),
        always: AlwaysAdmitAcc {
            file_descend: DESCEND_BITS_EMPTY,
            flags: 0_u8,
            trie_live: vec![BitWord(0); trie_word_count],
            kind_flags: vec![KindFlagBits(0); kind_count],
            kind_tok_counts: vec![KindTokCount(0); kind_count],
        },
    };
    let mut any_unscreened = Flag::Lowered;

    for (idx, clause) in inputs.clauses.iter().enumerate() {
        let cid = ClauseId(idx);
        let Ok(cid16) = u16::try_from(idx) else {
            return Err(DirectCompileError::InvalidCapture);
        };
        if cid16 == u16::MAX {
            return Err(DirectCompileError::InvalidCapture);
        }
        let Ok(rule16) = u16::try_from(clause.rule.0) else {
            return Err(DirectCompileError::InvalidCapture);
        };
        let is_exclude = matches!(
            clause.extent,
            MatchExtent::Exclude(_)
                | MatchExtent::ExcludeSpan(_)
                | MatchExtent::ExcludeLine
                | MatchExtent::ExcludeBounds(..)
        );
        let word_idx = idx >> u32::from(WORD_SHIFT);
        let bit = 1_u64 << (idx & usize::from(WORD_MASK));
        if is_exclude {
            exclude_deltas.push(cid);
        } else {
            if let Some(word) = emit_clause_bits.get_mut(word_idx) {
                *word |= bit;
            }
            if clause.file_guards.is_empty()
                && clause.file_or_groups.is_empty()
                && clause.literal_groups.is_empty()
                && clause.regex_ids.is_empty()
            {
                any_unscreened = Flag::Raised;
            }
            if (clause.req_node_mask_any == Flag::Raised || !clause.required_node_kinds.is_empty())
                && let Some(word) = node_screen_bits.get_mut(word_idx)
            {
                *word |= bit;
            }
            if (clause.req_token_mask_any == Flag::Raised
                || !clause.required_token_kinds.is_empty()
                || clause.required_adj_token_kind != RequiredAdjacentToken::Any)
                && let Some(word) = token_screen_bits.get_mut(word_idx)
            {
                *word |= bit;
            }
            if clause.required_semantic != SEMANTIC_SUMMARY_EMPTY
                && let Some(word) = semantic_screen_bits.get_mut(word_idx)
            {
                *word |= bit;
            }
            let needs_preorder_other = matches!(
                &clause.token_root,
                TokenRootPresence::Token(tr) if tr.flat_scope == Flag::Lowered
            ) || !matches!(clause.line_spatial, LineSpatialFilter::Any);
            if needs_preorder_other && let Some(word) = ast_clause_bits.get_mut(word_idx) {
                *word |= bit;
            }
        }

        bufs.append_flat_screens(ClauseSlotU16(cid16), clause)?;

        let dkey = DescendKey(clause.descend_bits.0);
        let descend_idx_usize = if let Some(&existing) = descend_index.get(&dkey) {
            existing.0
        } else {
            let slot = descend_pool.len();
            descend_pool.push(clause.descend_bits);
            descend_index.extend([(dkey, Count(slot))]);
            slot
        };
        let Ok(descend_idx) = u16::try_from(descend_idx_usize) else {
            return Err(DirectCompileError::InvalidCapture);
        };
        let mut flags = 0_u8;
        if is_exclude {
            flags |= SC_IS_EXCLUDE;
        }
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

        let trie_start_usize = bufs.delta_trie_words.len();
        let Ok(trie_start) = u32::try_from(trie_start_usize) else {
            return Err(DirectCompileError::InvalidCapture);
        };
        if let Some(nodes) = clause_trie_nodes.get(idx) {
            bufs.append_trie_nodes(nodes);
        }
        let Ok(trie_len) =
            u32::try_from(bufs.delta_trie_words.len().saturating_sub(trie_start_usize))
        else {
            return Err(DirectCompileError::InvalidCapture);
        };
        let kind_start_usize = delta_kinds.len();
        let Ok(kind_start) = u32::try_from(kind_start_usize) else {
            return Err(DirectCompileError::InvalidCapture);
        };
        let src_kinds = if is_exclude {
            exclude_kinds.get(idx)
        } else {
            emit_kinds.get(idx)
        };
        if let Some(list) = src_kinds {
            delta_kinds.extend(list.iter().map(|k| k.0));
        }
        let Ok(kind_len) = u16::try_from(delta_kinds.len().saturating_sub(kind_start_usize)) else {
            return Err(DirectCompileError::InvalidCapture);
        };
        let act = ClauseActivation {
            clause: cid,
            rule: rule16,
            descend_idx,
            flags,
            trie_start,
            trie_len,
            kind_start,
            kind_len,
            root_needs_tokens: clause.root_needs_tokens,
            reuses_root_tokens: clause.reuses_root_tokens,
        };
        let is_always_emit = !is_exclude
            && clause.file_guards.is_empty()
            && clause.file_or_groups.is_empty()
            && clause.literal_groups.is_empty()
            && clause.regex_ids.is_empty()
            && clause.req_node_mask_any == Flag::Lowered
            && clause.required_node_kinds.is_empty()
            && clause.req_token_mask_any == Flag::Lowered
            && clause.required_token_kinds.is_empty()
            && clause.required_adj_token_kind == RequiredAdjacentToken::Any
            && clause.required_semantic == SEMANTIC_SUMMARY_EMPTY;
        if is_always_emit {
            if let Some(word) = always_emit_bits.get_mut(word_idx) {
                *word |= bit;
            }
            if let Some(slot) = always_rule_has_emit.get_mut(clause.rule.0) {
                *slot = Flag::Raised;
            }
            let emit_kind_slice = match emit_kinds.get(idx) {
                Some(list) => list.as_slice(),
                None => &[],
            };
            bufs.merge_always_clause(clause, &act, emit_kind_slice);
        }
        activations.push(act);
    }

    bufs.finalize_always_descend();
    if exclude_deltas.is_empty() {
        always_rule_has_emit.clear();
    }
    let descend_words = descend_pool.first().map_or(0, |bits| bits.0.len());
    let base_admit = BaseAdmitState {
        program_id: [0, 0],
        kind_count: Count(kind_count),
        trie_word_count: Count(trie_word_count),
        descend_words,
        any_unscreened,
        descend_pool: descend_pool.into_boxed_slice(),
        activations: activations.into_boxed_slice(),
        emit_clause_bits: emit_clause_bits.into_boxed_slice(),
        always_emit_bits: always_emit_bits.into_boxed_slice(),
        always_file_descend: bufs.always.file_descend,
        always_flags: bufs.always.flags,
        always_trie_live: bufs.always.trie_live.into_boxed_slice(),
        always_kind_flags: bufs.always.kind_flags.into_boxed_slice(),
        always_kind_tok_counts: bufs.always.kind_tok_counts.into_boxed_slice(),
        always_rule_has_emit: always_rule_has_emit.into_boxed_slice(),
        delta_trie_words: bufs.delta_trie_words.into_boxed_slice(),
        delta_kinds: delta_kinds.into_boxed_slice(),
        exclude_deltas: exclude_deltas.into_boxed_slice(),
        flat_lit_clauses: bufs.flat_lit_clauses.into_boxed_slice(),
        flat_lit_groups: bufs.flat_lit_groups.0.into_boxed_slice(),
        flat_lit_ids: bufs.flat_lit_ids.0.into_boxed_slice(),
        flat_regex_clauses: bufs.flat_regex_clauses.into_boxed_slice(),
        flat_regex_ids: bufs.flat_regex_ids.0.into_boxed_slice(),
        node_screen_bits: node_screen_bits.into_boxed_slice(),
        token_screen_bits: token_screen_bits.into_boxed_slice(),
        semantic_screen_bits: semantic_screen_bits.into_boxed_slice(),
        binding_root_bits: binding_root_bits.into_boxed_slice(),
        ast_clause_bits: ast_clause_bits.into_boxed_slice(),
    };
    Ok(AdmitTables {
        file_guard_groups,
        base_admit,
    })
}
