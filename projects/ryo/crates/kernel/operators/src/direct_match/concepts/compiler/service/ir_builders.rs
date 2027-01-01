//! Pure compile-time IR builders for `VmProgram`, `ClauseSet`, `TextTrie`, `KindLut`, and `FusedBucket`.

use super::super::types::{
    AsciiEdgeMask, AsciiMaskWords, EdgeBytes, EdgeLookup, ExactMapAcc, KeyLen, KindLutPairs,
    LenMask, PackedWord, PackedWordIdx, PackedWordMask, PrefixBuildEdge, PrefixBuildNode,
    PrefixEdgeLink, PrefixTrieBuilder, RawClauseIds, RawClauseSlice, TextTrieEntries,
};
use crate::direct_match::concepts::compiler_screening::types::{
    ExactClauseEntries, ExactLineEntries, ExcludePrefixEntries, MinLenEntries, OwnerKindEntries,
};
use crate::direct_match::concepts::compiler_shape::types::ByteBox;
use crate::direct_match::concepts::vm_fused::schema::{
    ExactClauseMap, ExactLineKey, ExactLineMap, ExcludeGroupId, ExcludeGroupSlot,
    ExcludePrefixEdge, ExcludePrefixEntry, ExcludePrefixIndex, ExcludePrefixNode, FusedBucket,
    MinLenIndex, OwnerKindMap, PrefixByte, TrieNodeIdx,
};
use crate::direct_match::concepts::vm_ir::schema::{ClauseId, TrieId};
use crate::direct_match::concepts::vm_ops::schema::VmProgram;
use crate::direct_match::concepts::vm_trie::schema::{
    ClauseSet, KindLut, KindLutTable, MultiLeafData, SmallTextData, SmallTextEntry, TextHashData,
    TextTrie,
};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::{Count, Flag, KindBits};

/// Create an empty ASCII edge-byte mask builder.
const fn empty_ascii_edge_mask() -> AsciiEdgeMask {
    AsciiEdgeMask {
        bits: AsciiMaskWords([0_u64; 2]),
        all_ascii: Flag::Raised,
    }
}

impl AsciiEdgeMask {
    /// Record the leading byte of `bytes` into the mask.
    fn record_first(&mut self, bytes: EdgeBytes<'_>) {
        if let Some(&val) = bytes.0.first()
            && val < 128_u8
            && let Some(word) = self.bits.0.get_mut(usize::from(val >> 6_u32))
        {
            *word |= 1_u64 << (val & 63_u8);
        } else {
            self.all_ascii = Flag::Lowered;
        }
    }

    /// Record the trailing byte of `bytes` into the mask.
    fn record_last(&mut self, bytes: EdgeBytes<'_>) {
        if let Some(&val) = bytes.0.last()
            && val < 128_u8
            && let Some(word) = self.bits.0.get_mut(usize::from(val >> 6_u32))
        {
            *word |= 1_u64 << (val & 63_u8);
        } else {
            self.all_ascii = Flag::Lowered;
        }
    }

    /// Finalize the 128-bit mask, saturating to `[u64::MAX; 2]` if any key was empty or non-ASCII.
    const fn finish(self) -> AsciiMaskWords {
        match self.all_ascii {
            Flag::Raised => self.bits,
            Flag::Lowered => AsciiMaskWords([u64::MAX; 2]),
        }
    }
}

/// Create an empty flat bytecode VM program.
pub(super) fn empty_vm_program() -> VmProgram {
    VmProgram {
        ops: Box::new([]),
        joins: Box::new([]),
        needles: Box::new([]),
    }
}

/// Create an empty clause bitset.
pub(super) fn empty_clause_set() -> ClauseSet {
    ClauseSet {
        word0: 0,
        mask0: 0,
        extra: Box::new([]),
    }
}

/// Construct a plain multi-clause leaf with zero direct/resume overrides.
pub(super) const fn plain_multi_leaf(clauses: ClauseSet) -> MultiLeafData {
    MultiLeafData {
        clauses,
        overrides_start: 0,
        overrides_len: 0,
    }
}

/// Pack one sorted slice of clause IDs sharing a 64-clause word.
fn pack_word_group(group: RawClauseSlice<'_>) -> PackedWord {
    let word_idx = match group.0.first() {
        Some(&first) => first >> 6_u32,
        None => 0,
    };
    let mut mask = 0_u64;
    for &clause_id in group.0 {
        mask |= 1_u64 << (clause_id & 63_u16);
    }
    PackedWord {
        word_idx: PackedWordIdx(word_idx),
        mask: PackedWordMask(mask),
    }
}

/// Build a packed `ClauseSet` from unsorted clause ordinals.
pub(super) fn build_clause_set(mut raw: RawClauseIds) -> ClauseSet {
    if raw.0.is_empty() {
        return empty_clause_set();
    }
    raw.0.sort_unstable();
    raw.0.dedup();
    let mut chunks = raw
        .0
        .chunk_by(|lhs, rhs| (lhs >> 6_u32) == (rhs >> 6_u32))
        .map(|slice| pack_word_group(RawClauseSlice(slice)));
    let Some(first) = chunks.next() else {
        return empty_clause_set();
    };
    let extra: Box<[(u16, u64)]> = chunks
        .map(|entry| (entry.word_idx.0, entry.mask.0))
        .collect();
    ClauseSet {
        word0: first.word_idx.0,
        mask0: first.mask.0,
        extra,
    }
}

/// Build a `TextTrie` from exact byte-slice branches and their reachable clause set.
pub(super) fn build_text_trie(mut raw: TextTrieEntries, branch_clauses: ClauseSet) -> TextTrie {
    let entries = &mut raw.0;
    if entries.is_empty() {
        return TextTrie::Empty;
    }
    if entries.len() == 1
        && let Some((word, id)) = entries.pop()
    {
        if let Ok(len) = u16::try_from(word.len()) {
            return TextTrie::One {
                first_byte: word.first().copied().unwrap_or(0),
                len,
                id,
                word,
            };
        }
        entries.push((word, id));
    }
    if entries.len() <= 3 && entries.iter().all(|(word, _)| word.len() < 64) {
        entries.sort_unstable_by(|lhs, rhs| lhs.0.cmp(&rhs.0).then_with(|| lhs.1.0.cmp(&rhs.1.0)));
        let mut len_mask = 0_u64;
        let mut first_byte = empty_ascii_edge_mask();
        for (word, _) in entries.iter() {
            len_mask |= 1_u64 << word.len();
            first_byte.record_first(EdgeBytes(word));
        }
        let compact: Box<[SmallTextEntry]> = raw
            .0
            .into_iter()
            .map(|(word, id)| {
                let len = match u16::try_from(word.len()) {
                    Ok(val) => val,
                    Err(_) => u16::MAX,
                };
                SmallTextEntry {
                    first_byte: word.first().copied().unwrap_or(0),
                    len,
                    id,
                    word,
                }
            })
            .collect();
        return TextTrie::Small(Box::new(SmallTextData {
            len_mask,
            first_byte: first_byte.finish().0,
            entries: compact,
        }));
    }
    let mut min_len = usize::MAX;
    let mut max_len = 0_usize;
    let mut len_mask = 0_u64;
    let mut first_byte = empty_ascii_edge_mask();
    let mut last_byte = empty_ascii_edge_mask();
    for (key, _) in &raw.0 {
        let len = key.len();
        min_len = min_len.min(len);
        max_len = max_len.max(len);
        if len < 64 {
            len_mask |= 1_u64 << len;
        }
        first_byte.record_first(EdgeBytes(key));
        last_byte.record_last(EdgeBytes(key));
    }
    let mut map = FxHashMap::with_capacity_and_hasher(raw.0.len(), FxBuildHasher);
    map.extend(raw.0);
    TextTrie::Hash(Box::new(TextHashData {
        min_len,
        max_len,
        len_mask,
        first_byte: first_byte.finish().0,
        last_byte: last_byte.finish().0,
        map,
        branch_clauses,
    }))
}

/// Build a `KindLut` from `(kind_code, target)` pairs and their reachable clause set.
pub(super) fn build_kind_lut(pairs: KindLutPairs, branch_clauses: ClauseSet) -> KindLut {
    match pairs.0.as_slice() {
        [] => KindLut::Empty,
        &[(kind0, id0)] => KindLut::One(kind0, id0),
        &[(kind0, id0), (kind1, id1)] => KindLut::Two(kind0, id0, kind1, id1),
        _ => {
            let table_len = pairs
                .0
                .iter()
                .map(|&(kind_code, _)| usize::from(kind_code) + 1)
                .max()
                .unwrap_or(0);
            let mut kind_to_slot = vec![u16::MAX; table_len];
            let mut next_slot = 0_u16;
            for &(kind_code, _) in &pairs.0 {
                if next_slot < u16::MAX
                    && let Some(cell) = kind_to_slot.get_mut(usize::from(kind_code))
                {
                    *cell = next_slot;
                    next_slot += 1;
                }
            }
            let count = usize::from(next_slot);
            let slots: Box<[TrieId]> = pairs.0.into_iter().take(count).map(|(_, id)| id).collect();
            KindLut::Table(Box::new(KindLutTable {
                kind_to_slot: kind_to_slot.into_boxed_slice(),
                slots,
                branch_clauses,
            }))
        }
    }
}

/// Allocate an empty `ExactMapAcc` sized for `cap` entries.
fn new_exact_map_acc(cap: KeyLen) -> ExactMapAcc {
    ExactMapAcc {
        min_len: KeyLen(usize::MAX),
        max_len: KeyLen(0),
        len_mask: LenMask(0),
        first_byte: empty_ascii_edge_mask(),
        last_byte: empty_ascii_edge_mask(),
        map: FxHashMap::with_capacity_and_hasher(cap.0, FxBuildHasher),
    }
}

impl ExactMapAcc {
    /// Update length/edge-byte pre-filters and insert one deduplicated `(key, cids)` group.
    fn record_group(&mut self, key: ByteBox, cids: &[ClauseId]) {
        let len = KeyLen(key.0.len());
        self.min_len = self.min_len.min(len);
        self.max_len = self.max_len.max(len);
        if len.0 < 64 {
            self.len_mask.0 |= 1_u64 << len.0;
        }
        self.first_byte.record_first(EdgeBytes(&key.0));
        self.last_byte.record_last(EdgeBytes(&key.0));
        self.map.extend([(key, Box::<[ClauseId]>::from(cids))]);
    }
}

/// Create an empty exact-match dispatch map.
fn empty_exact_clause_map() -> ExactClauseMap {
    ExactClauseMap {
        min_len: 0,
        max_len: 0,
        len_mask: 0,
        first_byte: [0_u64; 2],
        last_byte: [0_u64; 2],
        map: FxHashMap::with_hasher(FxBuildHasher),
        unique_clauses: Box::new([]),
    }
}

/// Build an O(1) exact-match dispatch map from `(exact_bytes, clause_id)` pairs.
pub(super) fn build_exact_clause_map(mut raw: ExactClauseEntries) -> ExactClauseMap {
    if raw.0.is_empty() {
        return empty_exact_clause_map();
    }
    raw.0
        .sort_unstable_by(|lhs, rhs| lhs.0.cmp(&rhs.0).then_with(|| lhs.1.cmp(&rhs.1)));
    raw.0.dedup();
    let mut unique: Vec<ClauseId> = raw.0.iter().map(|&(_, cid)| cid).collect();
    unique.sort_unstable();
    unique.dedup();
    let mut acc = new_exact_map_acc(KeyLen(raw.0.len()));
    let mut iter = raw.0.into_iter();
    let Some((mut cur_key, first_cid)) = iter.next() else {
        return empty_exact_clause_map();
    };
    let mut cids = vec![first_cid];
    for (key, cid) in iter {
        if key == cur_key {
            cids.push(cid);
        } else {
            acc.record_group(ByteBox(cur_key), &cids);
            cids.clear();
            cur_key = key;
            cids.push(cid);
        }
    }
    acc.record_group(ByteBox(cur_key), &cids);
    let mut raw_map = FxHashMap::with_capacity_and_hasher(acc.map.len(), FxBuildHasher);
    raw_map.extend(acc.map.into_iter().map(|(key, val)| (key.0, val)));
    ExactClauseMap {
        min_len: acc.min_len.0,
        max_len: acc.max_len.0,
        len_mask: acc.len_mask.0,
        first_byte: acc.first_byte.finish().0,
        last_byte: acc.last_byte.finish().0,
        map: raw_map,
        unique_clauses: unique.into_boxed_slice(),
    }
}

/// Build a sorted minimum-length dispatch index.
pub(super) fn build_min_len_index(mut raw: MinLenEntries) -> MinLenIndex {
    raw.0
        .sort_unstable_by_key(|&(min_len, cid)| (min_len, cid.0));
    raw.0.dedup();
    MinLenIndex {
        entries: raw.0.into_boxed_slice(),
    }
}

/// Creates an empty prefix-trie builder node.
const fn empty_prefix_node() -> PrefixBuildNode {
    PrefixBuildNode {
        first_edge: PrefixEdgeLink::End,
        group: ExcludeGroupSlot::None,
    }
}

/// Create a prefix-trie builder initialized with an empty root node.
fn new_prefix_trie_builder() -> PrefixTrieBuilder {
    PrefixTrieBuilder {
        nodes: vec![empty_prefix_node()],
        edges: Vec::new(),
    }
}

impl PrefixTrieBuilder {
    /// Look up an existing outgoing edge for `key` on `node_idx`.
    fn find_edge(&self, node_idx: Count, key: PrefixByte) -> EdgeLookup {
        let mut cursor = match self.nodes.get(node_idx.0) {
            Some(node) => node.first_edge,
            None => PrefixEdgeLink::End,
        };
        while let PrefixEdgeLink::Edge(edge_idx) = cursor {
            let Some(edge) = self.edges.get(edge_idx.0) else {
                break;
            };
            if edge.byte == key {
                return EdgeLookup::Found(edge.target);
            }
            cursor = edge.next;
        }
        EdgeLookup::Missing
    }

    /// Collect and sort all outgoing edges of `first` into a boxed slice.
    fn collect_sorted_edges(&self, first: PrefixEdgeLink) -> Box<[ExcludePrefixEdge]> {
        let mut count = 0_usize;
        let mut cursor = first;
        while let PrefixEdgeLink::Edge(edge_idx) = cursor {
            let Some(edge) = self.edges.get(edge_idx.0) else {
                break;
            };
            count += 1_usize;
            cursor = edge.next;
        }
        if count == 0_usize {
            return Box::new([]);
        }
        let mut out = Vec::with_capacity(count);
        let mut cursor = first;
        while let PrefixEdgeLink::Edge(edge_idx) = cursor {
            let Some(edge) = self.edges.get(edge_idx.0) else {
                break;
            };
            out.push(ExcludePrefixEdge {
                byte: edge.byte,
                target: edge.target,
            });
            cursor = edge.next;
        }
        out.sort_unstable_by_key(|edge| edge.byte);
        out.into_boxed_slice()
    }

    /// Insert one byte prefix path into the mutable prefix trie and attach `group_id`.
    fn insert_path(&mut self, prefix: EdgeBytes<'_>, group_id: ExcludeGroupId) {
        let mut cur = 0_usize;
        for &byte in prefix.0 {
            let key = PrefixByte(byte);
            let next_idx = match self.find_edge(Count(cur), key) {
                EdgeLookup::Found(existing) => match usize::try_from(existing.0) {
                    Ok(idx) => idx,
                    Err(_) => 0,
                },
                EdgeLookup::Missing => {
                    let new_id = match u32::try_from(self.nodes.len()) {
                        Ok(val) => TrieNodeIdx(val),
                        Err(_) => TrieNodeIdx(u32::MAX),
                    };
                    let new_idx = self.nodes.len();
                    self.nodes.push(empty_prefix_node());
                    let edge_idx = Count(self.edges.len());
                    if let Some(node) = self.nodes.get_mut(cur) {
                        let next = node.first_edge;
                        node.first_edge = PrefixEdgeLink::Edge(edge_idx);
                        self.edges.push(PrefixBuildEdge {
                            byte: key,
                            target: new_id,
                            next,
                        });
                    }
                    new_idx
                }
            };
            cur = next_idx;
        }
        if let Some(node) = self.nodes.get_mut(cur) {
            node.group = ExcludeGroupSlot::Group(group_id);
        }
    }

    /// Freeze the builder into compact immutable trie nodes.
    fn finish(self) -> Box<[ExcludePrefixNode]> {
        self.nodes
            .iter()
            .map(|node| ExcludePrefixNode {
                edges: self.collect_sorted_edges(node.first_edge),
                group: node.group,
            })
            .collect()
    }
}

/// Build a prefix-trie exclusion index from arbitrary-length `(prefix, clause_id)` entries.
pub(super) fn build_exclude_prefix_index(mut raw: ExcludePrefixEntries) -> ExcludePrefixIndex {
    if raw.0.is_empty() {
        return ExcludePrefixIndex {
            nodes: Box::new([]),
            entries: Box::new([]),
        };
    }
    raw.0
        .sort_unstable_by(|lhs, rhs| lhs.0.cmp(&rhs.0).then_with(|| lhs.1.cmp(&rhs.1)));
    raw.0.dedup();
    let mut builder = new_prefix_trie_builder();
    let mut flat_entries: Vec<ExcludePrefixEntry> = Vec::with_capacity(raw.0.len());
    let mut group_count = 0_u32;
    for group in raw.0.chunk_by(|lhs, rhs| lhs.0 == rhs.0) {
        let Some((prefix, _)) = group.first() else {
            continue;
        };
        let group_id = ExcludeGroupId(group_count);
        group_count = group_count.saturating_add(1);
        builder.insert_path(EdgeBytes(prefix.as_ref()), group_id);
        flat_entries.extend(group.iter().map(|&(_, clause)| ExcludePrefixEntry {
            group: group_id,
            clause,
        }));
    }
    ExcludePrefixIndex {
        nodes: builder.finish(),
        entries: flat_entries.into_boxed_slice(),
    }
}

/// Build an O(1) 1-based line-number dispatch map from `(line_number, clause_id)` entries.
pub(super) fn build_exact_line_map(mut raw: ExactLineEntries) -> ExactLineMap {
    if raw.0.is_empty() {
        return ExactLineMap {
            map: FxHashMap::with_hasher(FxBuildHasher),
            unique_clauses: Box::new([]),
        };
    }
    raw.0.sort_unstable_by_key(|&(line, cid)| (line, cid.0));
    raw.0.dedup();
    let mut unique: Vec<ClauseId> = raw.0.iter().map(|&(_, cid)| cid).collect();
    unique.sort_unstable();
    unique.dedup();
    let mut map: FxHashMap<ExactLineKey, Box<[ClauseId]>> =
        FxHashMap::with_capacity_and_hasher(raw.0.len(), FxBuildHasher);
    for group in raw.0.chunk_by(|lhs, rhs| lhs.0 == rhs.0) {
        let Some(&(line, _)) = group.first() else {
            continue;
        };
        let cids: Box<[ClauseId]> = group.iter().map(|&(_, cid)| cid).collect();
        map.extend([(ExactLineKey(line), cids)]);
    }
    ExactLineMap {
        map,
        unique_clauses: unique.into_boxed_slice(),
    }
}

/// Build an O(1) owner-kind dispatch map from `(owner_kind, clause_id)` entries.
pub(super) fn build_owner_kind_map(mut raw: OwnerKindEntries) -> OwnerKindMap {
    if raw.0.is_empty() {
        return OwnerKindMap {
            map: FxHashMap::with_hasher(FxBuildHasher),
            unique_clauses: Box::new([]),
        };
    }
    raw.0
        .sort_unstable_by_key(|&(kind, cid)| (u16::from(kind), cid.0));
    raw.0.dedup();
    let mut unique: Vec<ClauseId> = raw.0.iter().map(|&(_, cid)| cid).collect();
    unique.sort_unstable();
    unique.dedup();
    let mut map: FxHashMap<KindBits, Box<[ClauseId]>> =
        FxHashMap::with_capacity_and_hasher(raw.0.len(), FxBuildHasher);
    for group in raw.0.chunk_by(|lhs, rhs| lhs.0 == rhs.0) {
        let Some(&(kind, _)) = group.first() else {
            continue;
        };
        let cids: Box<[ClauseId]> = group.iter().map(|&(_, cid)| cid).collect();
        map.extend([(kind, cids)]);
    }
    OwnerKindMap {
        map,
        unique_clauses: unique.into_boxed_slice(),
    }
}

/// Create an empty fused dispatch bucket containing zero clauses.
pub(super) fn empty_fused_bucket() -> FusedBucket {
    FusedBucket {
        exact: empty_exact_clause_map(),
        regex_chunks: Box::new([]),
        min_len: MinLenIndex {
            entries: Box::new([]),
        },
        exclude_prefixes: ExcludePrefixIndex {
            nodes: Box::new([]),
            entries: Box::new([]),
        },
        exact_line: ExactLineMap {
            map: FxHashMap::with_hasher(FxBuildHasher),
            unique_clauses: Box::new([]),
        },
        owner_kind: OwnerKindMap {
            map: FxHashMap::with_hasher(FxBuildHasher),
            unique_clauses: Box::new([]),
        },
        kind_only: Box::new([]),
    }
}
