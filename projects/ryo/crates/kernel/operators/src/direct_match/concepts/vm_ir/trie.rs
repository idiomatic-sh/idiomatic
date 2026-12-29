//! Fused `DispatchTrie` nodes, kind/text lookup tables, and flat fused regex buckets.

pub(crate) mod dag;
pub(crate) mod eval;
pub(crate) mod split_data;

pub(crate) use self::dag::{
    DIRECT_PLAN_ROOT_SLOT0, DagRegBind, DagResumeSpec, DagSlotBind, DirectLeafData, DirectPlan,
    DirectSlotBind, LeafOverride, LeafOverrideLookup, MAX_DAG_RESUME_NODES, MultiLeafData,
    ResumeLeafData,
};
pub(crate) use self::split_data::{
    ChildFactScanData, ChildScanFact, FactRegexSplit, ScopedGuardsSplit, TextRegexSplit,
};

use super::fused::{ExactLineMap, ExcludePrefixIndex, MinLenIndex, OwnerKindMap};
use super::schema::{ClauseFastGate, TrieId};
use super::search::{CompiledAsciiCiMultiNeedle, CompiledByteRegex, CompiledByteRegexSet};
use crate::direct_match::schema::ClauseId;
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::walk::concepts::syntax_tree::schema::SemanticEdge;
use ryo_language::{FieldCode, Flag, SyntaxProperty};
use ryo_plan::pattern_plan::types::Comparison;

/// Packed `(word_idx, mask)` bitmask over contiguous-kind `ClauseId`s with inline 1-word fast-path.
#[derive(Clone, Debug)]
pub(crate) struct ClauseSet {
    /// First 64-clause word index.
    pub(crate) word0: u16,
    /// Bitmask for clauses in `word0`.
    pub(crate) mask0: u64,
    /// Additional `(word_idx, mask)` pairs when clauses span multiple 64-clause words.
    pub(crate) extra: Box<[(u16, u64)]>,
}

impl ClauseSet {
    /// Create an empty clause bitset.
    pub(crate) fn empty() -> Self {
        Self {
            word0: 0,
            mask0: 0,
            extra: Box::new([]),
        }
    }
}

/// Pack one sorted slice of clause IDs sharing a 64-clause word into `(word_idx, mask)`.
fn pack_word_group(group: &[u16]) -> (u16, u64) {
    let word_idx = match group.first() {
        Some(&first) => first >> 6_u32,
        None => 0,
    };
    let mut mask = 0_u64;
    for &clause_id in group {
        mask |= 1_u64 << (clause_id & 63_u16);
    }
    (word_idx, mask)
}

impl From<Vec<u16>> for ClauseSet {
    fn from(mut ids: Vec<u16>) -> Self {
        if ids.is_empty() {
            return Self::empty();
        }
        ids.sort_unstable();
        ids.dedup();
        let mut chunks = ids
            .chunk_by(|lhs, rhs| (lhs >> 6_u32) == (rhs >> 6_u32))
            .map(pack_word_group);
        let Some((word0, mask0)) = chunks.next() else {
            return Self::empty();
        };
        let extra: Box<[(u16, u64)]> = chunks.collect();
        Self {
            word0,
            mask0,
            extra,
        }
    }
}

/// Compact inline entry for `TextTrie::Small` with inline length and first-byte pre-filters.
#[derive(Clone, Debug)]
pub(crate) struct SmallTextEntry {
    /// Leading byte of `word` (or `0` for empty).
    pub(crate) first_byte: u8,
    /// Byte length of `word` (`u16::MAX` if truncated).
    pub(crate) len: u16,
    /// Target child trie node when `word` matches.
    pub(crate) id: TrieId,
    /// Exact UTF-8 bytes matched by this entry.
    pub(crate) word: Box<[u8]>,
}

/// Boxed payload for `TextTrie::Small` (keeps `TextTrie` 24 bytes and `TrieNode` compact).
#[derive(Clone, Debug)]
pub(crate) struct SmallTextData {
    /// Bitmask of valid byte lengths (`< 64`).
    pub(crate) len_mask: u64,
    /// 128-bit ASCII first-byte filter mask (`[u64::MAX; 2]` if any key is non-ASCII/empty).
    pub(crate) first_byte: [u64; 2],
    /// Sorted small slice of exact byte entries (`<= 3`).
    pub(crate) entries: Box<[SmallTextEntry]>,
}

/// Boxed payload for `TextTrie::Hash` (keeps `TextTrie` 24 bytes and `TrieNode` compact).
#[derive(Clone, Debug)]
pub(crate) struct TextHashData {
    /// Minimum byte length across all keys in `map`.
    pub(crate) min_len: usize,
    /// Maximum byte length across all keys in `map`.
    pub(crate) max_len: usize,
    /// Bitmask of valid byte lengths (`< 64`).
    pub(crate) len_mask: u64,
    /// 128-bit ASCII first-byte filter mask.
    pub(crate) first_byte: [u64; 2],
    /// 128-bit ASCII last-byte filter mask.
    pub(crate) last_byte: [u64; 2],
    /// Exact byte-slice to child `TrieId` hash table.
    pub(crate) map: FxHashMap<Box<[u8]>, TrieId>,
    /// Union of clause ordinals reachable through non-wildcard branches of this table.
    pub(crate) branch_clauses: ClauseSet,
}

/// Fast byte-slice to `TrieId` lookup with length, exact-length bitmask, and ASCII edge-byte pre-filters.
#[derive(Clone, Debug)]
pub(crate) enum TextTrie {
    /// No literal branches.
    Empty,
    /// Single exact byte-slice branch stored inline.
    One {
        /// Leading byte of `word` (or `0` for empty).
        first_byte: u8,
        /// Exact byte length of `word`.
        len: u16,
        /// Target child trie node.
        id: TrieId,
        /// Exact matched byte slice.
        word: Box<[u8]>,
    },
    /// Up to 3 short branches checked linearly with pre-filter masks.
    Small(Box<SmallTextData>),
    /// General hash map with length and ASCII edge-byte pre-filters.
    Hash(Box<TextHashData>),
}

/// 128-bit ASCII edge-byte filter mask builder.
#[derive(Clone, Copy, Debug)]
struct AsciiEdgeMask {
    /// Bitmask of observed ASCII byte values (`0..128`).
    bits: [u64; 2],
    /// Raised while every recorded key had a non-empty ASCII edge byte.
    all_ascii: Flag,
}

impl AsciiEdgeMask {
    /// Create an empty ASCII edge-byte mask builder.
    const fn empty() -> Self {
        Self {
            bits: [0_u64; 2],
            all_ascii: Flag::Raised,
        }
    }

    /// Record one optional leading or trailing byte into the mask.
    fn record(&mut self, byte: Option<&u8>) {
        if let Some(&val) = byte
            && val < 128_u8
            && let Some(word) = self.bits.get_mut(usize::from(val >> 6_u32))
        {
            *word |= 1_u64 << (val & 63_u8);
        } else {
            self.all_ascii = Flag::Lowered;
        }
    }

    /// Finalize the 128-bit mask, saturating to `[u64::MAX; 2]` if any key was empty or non-ASCII.
    const fn finish(self) -> [u64; 2] {
        match self.all_ascii {
            Flag::Raised => self.bits,
            Flag::Lowered => [u64::MAX; 2],
        }
    }
}

impl TextTrie {
    /// Build a `TextTrie` from exact byte-slice branches and their reachable clause set.
    pub(crate) fn from_entries(
        mut entries: Vec<(Box<[u8]>, TrieId)>,
        branch_clauses: ClauseSet,
    ) -> Self {
        if entries.is_empty() {
            return Self::Empty;
        }
        if entries.len() == 1
            && let Some((word, id)) = entries.pop()
        {
            if let Ok(len) = u16::try_from(word.len()) {
                return Self::One {
                    first_byte: word.first().copied().unwrap_or(0),
                    len,
                    id,
                    word,
                };
            }
            entries.push((word, id));
        }
        if entries.len() <= 3 && entries.iter().all(|(word, _)| word.len() < 64) {
            entries
                .sort_unstable_by(|lhs, rhs| lhs.0.cmp(&rhs.0).then_with(|| lhs.1.0.cmp(&rhs.1.0)));
            let mut len_mask = 0_u64;
            let mut first_byte = AsciiEdgeMask::empty();
            for (word, _) in &entries {
                len_mask |= 1_u64 << word.len();
                first_byte.record(word.first());
            }
            let compact: Box<[SmallTextEntry]> = entries
                .into_iter()
                .map(|(word, id)| {
                    let len = word.len();
                    SmallTextEntry {
                        first_byte: word.first().copied().unwrap_or(0),
                        len: u16::try_from(len).unwrap_or(u16::MAX),
                        id,
                        word,
                    }
                })
                .collect();
            return Self::Small(Box::new(SmallTextData {
                len_mask,
                first_byte: first_byte.finish(),
                entries: compact,
            }));
        }
        let mut min_len = usize::MAX;
        let mut max_len = 0_usize;
        let mut len_mask = 0_u64;
        let mut first_byte = AsciiEdgeMask::empty();
        let mut last_byte = AsciiEdgeMask::empty();
        for (key, _) in &entries {
            let len = key.len();
            min_len = min_len.min(len);
            max_len = max_len.max(len);
            if len < 64 {
                len_mask |= 1_u64 << len;
            }
            first_byte.record(key.first());
            last_byte.record(key.last());
        }
        let raw: FxHashMap<Box<[u8]>, TrieId> = entries.into_iter().collect();
        Self::Hash(Box::new(TextHashData {
            min_len,
            max_len,
            len_mask,
            first_byte: first_byte.finish(),
            last_byte: last_byte.finish(),
            map: raw,
            branch_clauses,
        }))
    }
}

#[cfg(test)]
impl From<Vec<(Box<[u8]>, TrieId)>> for TextTrie {
    fn from(entries: Vec<(Box<[u8]>, TrieId)>) -> Self {
        Self::from_entries(entries, ClauseSet::empty())
    }
}

/// Boxed dense lookup table for `KindLut::Table` (keeps `KindLut` 16 bytes, supports all `KIND_LIMIT` kinds).
#[derive(Clone, Debug)]
pub(crate) struct KindLutTable {
    /// Dense map from `kind_code` to index into `slots` (`u16::MAX` = absent).
    pub(crate) kind_to_slot: Box<[u16]>,
    /// Compact array of target child `TrieId`s indexed by `kind_to_slot`.
    pub(crate) slots: Box<[TrieId]>,
    /// Union of clause ordinals reachable through non-wildcard branches of this table.
    pub(crate) branch_clauses: ClauseSet,
}

/// Compact `u16 -> TrieId` dispatch table (inline 0/1/2 entries, boxed dense LUT for `>= 3`).
#[derive(Clone, Debug)]
pub(crate) enum KindLut {
    /// No kind transitions.
    Empty,
    /// Single kind transition stored inline.
    One(u16, TrieId),
    /// Two kind transitions stored inline.
    Two(u16, TrieId, u16, TrieId),
    /// Dense lookup table supporting up to `u16::MAX` distinct kind buckets.
    Table(Box<KindLutTable>),
}

impl KindLut {
    /// Build a `KindLut` from `(kind_code, target)` pairs and their reachable clause set.
    pub(crate) fn from_pairs(pairs: Vec<(u16, TrieId)>, branch_clauses: ClauseSet) -> Self {
        match pairs.as_slice() {
            [] => Self::Empty,
            &[(kind0, id0)] => Self::One(kind0, id0),
            &[(kind0, id0), (kind1, id1)] => Self::Two(kind0, id0, kind1, id1),
            _ => {
                let table_len = pairs
                    .iter()
                    .map(|&(kind_code, _)| usize::from(kind_code) + 1)
                    .max()
                    .unwrap_or(0);
                let mut kind_to_slot = vec![u16::MAX; table_len];
                let mut next_slot = 0_u16;
                for &(kind_code, _) in &pairs {
                    if next_slot < u16::MAX
                        && let Some(cell) = kind_to_slot.get_mut(usize::from(kind_code))
                    {
                        *cell = next_slot;
                        next_slot += 1;
                    }
                }
                let count = usize::from(next_slot);
                let slots: Box<[TrieId]> =
                    pairs.into_iter().take(count).map(|(_, id)| id).collect();
                Self::Table(Box::new(KindLutTable {
                    kind_to_slot: kind_to_slot.into_boxed_slice(),
                    slots,
                    branch_clauses,
                }))
            }
        }
    }
}

#[cfg(test)]
impl From<Vec<(u16, TrieId)>> for KindLut {
    fn from(pairs: Vec<(u16, TrieId)>) -> Self {
        Self::from_pairs(pairs, ClauseSet::empty())
    }
}

/// Which byte bound of the current node's span is compared in `SplitKey::FactCmpSpan`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum SpanBound {
    /// Inclusive start byte offset of the node span.
    Start,
    /// Exclusive end byte offset of the node span.
    End,
}

/// Boxed ASCII first-byte jump table for `SplitKey::FirstByte` (keeps `SplitKey` compact).
#[derive(Clone, Debug)]
pub(crate) struct FirstByteSplit {
    /// 128-entry ASCII byte to bucket index table (`u8::MAX` = absent).
    pub(crate) lut: [u8; 128],
    /// Bucket target `TrieId`s indexed by `lut`.
    pub(crate) buckets: Box<[TrieId]>,
    /// Target `TrieId` for non-ASCII leading bytes.
    pub(crate) non_ascii: TrieId,
    /// Union of clause ordinals reachable through non-wildcard branches of this split.
    pub(crate) branch_clauses: ClauseSet,
}

/// Same-node single-key discriminator behind `TrieNode::Split`.
#[derive(Clone, Debug)]
pub(crate) enum SplitKey {
    /// Branch on the node's operator tag kind.
    Tag(KindLut),
    /// Branch on the node's exact source text.
    Text(TextTrie),
    /// Branch on the node's `StaticName` fact.
    StaticName(TextTrie),
    /// Branch on the node's `QualifiedName` fact.
    QualifiedName(TextTrie),
    /// Branch on the 4-variant closed `BindingState` enum.
    BindingState(Box<[TrieId; 4]>),
    /// Branch on the 5-variant closed `BindingAccess` enum.
    BindingAccess(Box<[TrieId; 5]>),
    /// Branch on the node's `BindingKind` fact.
    BindingKind(TextTrie),
    /// Branch on textual `BindingTarget` values via zero-alloc `with_fact_bytes` (no `"string"`/`"template"` keys).
    BindingTargetText(TextTrie),
    /// Branch on `BindingTarget` values including item-form `"string"`/`"template"` keys.
    BindingTarget(TextTrie),
    /// Branch on the node's operator spelling text.
    Op(TextTrie),
    /// Branch on the immediate parent's kind code.
    ParentKind(KindLut),
    /// Branch on the leading byte of the node's source text.
    FirstByte(Box<FirstByteSplit>),
    /// Guard requiring `byte` to appear somewhere in the node's source text.
    HasByte {
        /// Required byte value.
        byte: u8,
        /// Target child trie node when `byte` is present.
        next: TrieId,
    },
    /// Guard requiring a numeric provider fact to equal `0`.
    FactZero {
        /// Provider fact property to inspect.
        property: SyntaxProperty,
        /// Target child trie node when the fact equals `0`.
        next: TrieId,
    },
    /// Guard comparing a numeric provider fact against the node's own span bound.
    FactCmpSpan {
        /// Provider fact property to inspect.
        property: SyntaxProperty,
        /// Comparison operator.
        op: Comparison,
        /// Span bound (`Start` or `End`) to compare against.
        bound: SpanBound,
        /// Target child trie node when the comparison holds.
        next: TrieId,
    },
    /// Guard checking whether the node has at least one outgoing semantic edge.
    HasSemanticEdge {
        /// Semantic edge kind to test.
        edge: SemanticEdge,
        /// Target child trie node when the edge is present.
        next: TrieId,
    },
    /// Guard requiring the node's exact source text to be absent from `excluded`.
    NotInText {
        /// Excluded exact byte slices (any hit rejects this branch).
        excluded: TextTrie,
        /// Target child trie node when source text is not excluded.
        next: TrieId,
    },
    /// Guard requiring the node's `StaticName` fact to be present and absent from `excluded`.
    NotInStaticName {
        /// Excluded exact byte slices (any hit rejects this branch).
        excluded: TextTrie,
        /// Target child trie node when `StaticName` is present and not excluded.
        next: TrieId,
    },
    /// Guard requiring the node's `StringDecoded` fact to be present and absent from `excluded`.
    NotInStringDecoded {
        /// Excluded exact byte slices (any hit rejects this branch).
        excluded: TextTrie,
        /// Target child trie node when `StringDecoded` is present and not excluded.
        next: TrieId,
    },
    /// Guard matching or excluding a regex/affix against a borrowed textual syntax fact.
    FactRegex(Box<FactRegexSplit>),
    /// Guard matching or excluding a regex/affix against the node's source text.
    TextRegex(Box<TextRegexSplit>),
    /// Guard checking hoisted scoped-ancestor guard bitmasks against `active_guards` (zero tree calls).
    ScopedGuards(Box<ScopedGuardsSplit>),
}

/// SIMD pre-check run before a `FusedRegexChunk`'s `CompiledByteRegexSet`.
#[derive(Clone, Debug)]
pub(crate) enum ChunkPrefilter {
    /// No prefilter; evaluate the regex set directly.
    None,
    /// Case-insensitive multi-needle prefilter that must match before running the regex set.
    AsciiCaseInsensitive(Box<CompiledAsciiCiMultiNeedle>),
}

/// One chunk of a fused multi-clause regex-set pre-dispatcher (`<= 16` patterns per chunk).
#[derive(Clone, Debug)]
pub(crate) struct FusedRegexChunk {
    /// Compiled multi-pattern byte regex set for single-pass zero-alloc pre-screening.
    pub(crate) set: CompiledByteRegexSet,
    /// Per-pattern compiled regexes aligned 1:1 with `clauses` when `clauses.len() > 1` (zero-alloc match identification).
    pub(crate) patterns: Box<[CompiledByteRegex]>,
    /// Clause ordinals aligned 1:1 with patterns in `set`.
    pub(crate) clauses: Box<[ClauseId]>,
    /// Raised when every pattern in this chunk requires at least one ASCII non-whitespace byte.
    pub(crate) needs_ascii_non_ws: Flag,
    /// Raised when every pattern in this chunk requires at least one digit byte.
    pub(crate) needs_digit: Flag,
    /// Optional SIMD literal prefilter checked before `set`.
    pub(crate) prefilter: ChunkPrefilter,
}

/// O(1) exact byte-slice dispatch map for `FusedBucket`, guarded by length and ASCII edge-byte masks.
#[derive(Clone, Debug)]
pub(crate) struct ExactClauseMap {
    /// Minimum byte length across all keys in `map`.
    pub(crate) min_len: usize,
    /// Maximum byte length across all keys in `map`.
    pub(crate) max_len: usize,
    /// Bitmask of valid byte lengths (`< 64`).
    pub(crate) len_mask: u64,
    /// 128-bit ASCII first-byte filter mask (`[u64::MAX; 2]` if any key is non-ASCII/empty).
    pub(crate) first_byte: [u64; 2],
    /// 128-bit ASCII last-byte filter mask (`[u64::MAX; 2]` if any key is non-ASCII/empty).
    pub(crate) last_byte: [u64; 2],
    /// Exact byte-slice to matching clause ordinals.
    pub(crate) map: FxHashMap<Box<[u8]>, Box<[ClauseId]>>,
    /// Deduplicated list of all clause ordinals indexed by this map.
    pub(crate) unique_clauses: Box<[ClauseId]>,
}

/// Mutable accumulator for building `ExactClauseMap` length and ASCII edge-byte masks.
struct ExactMapAcc {
    /// Minimum key byte length observed so far.
    min_len: usize,
    /// Maximum key byte length observed so far.
    max_len: usize,
    /// Bitmask of observed byte lengths `< 64`.
    len_mask: u64,
    /// 128-bit ASCII first-byte mask builder.
    first_byte: AsciiEdgeMask,
    /// 128-bit ASCII last-byte mask builder.
    last_byte: AsciiEdgeMask,
    /// Built exact byte-slice map.
    map: FxHashMap<Box<[u8]>, Box<[ClauseId]>>,
}

impl ExactMapAcc {
    /// Allocate an empty accumulator sized for `cap` entries.
    fn with_capacity(cap: usize) -> Self {
        Self {
            min_len: usize::MAX,
            max_len: 0,
            len_mask: 0,
            first_byte: AsciiEdgeMask::empty(),
            last_byte: AsciiEdgeMask::empty(),
            map: FxHashMap::with_capacity_and_hasher(cap, FxBuildHasher),
        }
    }

    /// Update length/edge-byte pre-filters and insert one deduplicated `(key, cids)` group.
    fn record_group(&mut self, key: Box<[u8]>, cids: &[ClauseId]) {
        let len = key.len();
        self.min_len = self.min_len.min(len);
        self.max_len = self.max_len.max(len);
        if len < 64 {
            self.len_mask |= 1_u64 << len;
        }
        self.first_byte.record(key.first());
        self.last_byte.record(key.last());
        self.map.extend([(key, Box::<[ClauseId]>::from(cids))]);
    }
}

impl ExactClauseMap {
    /// Create an empty exact-match dispatch map.
    pub(crate) fn empty() -> Self {
        Self {
            min_len: 0,
            max_len: 0,
            len_mask: 0,
            first_byte: [0_u64; 2],
            last_byte: [0_u64; 2],
            map: FxHashMap::default(),
            unique_clauses: Box::new([]),
        }
    }

    /// Builds an O(1) exact-match dispatch map from `(exact_bytes, clause_id)` pairs.
    pub(crate) fn from_entries(mut entries: Vec<(Box<[u8]>, ClauseId)>) -> Self {
        if entries.is_empty() {
            return Self::empty();
        }
        entries.sort_unstable_by(|lhs, rhs| lhs.0.cmp(&rhs.0).then_with(|| lhs.1.cmp(&rhs.1)));
        entries.dedup();
        let mut unique: Vec<ClauseId> = entries.iter().map(|&(_, cid)| cid).collect();
        unique.sort_unstable();
        unique.dedup();
        let mut acc = ExactMapAcc::with_capacity(entries.len());
        let mut iter = entries.into_iter();
        let Some((mut cur_key, first_cid)) = iter.next() else {
            return Self::empty();
        };
        let mut cids = vec![first_cid];
        for (key, cid) in iter {
            if key == cur_key {
                cids.push(cid);
            } else {
                acc.record_group(cur_key, &cids);
                cids.clear();
                cur_key = key;
                cids.push(cid);
            }
        }
        acc.record_group(cur_key, &cids);
        Self {
            min_len: acc.min_len,
            max_len: acc.max_len,
            len_mask: acc.len_mask,
            first_byte: acc.first_byte.finish(),
            last_byte: acc.last_byte.finish(),
            map: acc.map,
            unique_clauses: unique.into_boxed_slice(),
        }
    }

    /// Report whether this exact-match map contains zero clauses.
    #[inline]
    pub(crate) fn is_empty(&self) -> Flag {
        if self.map.is_empty() {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// O(1) lookup of all clause ordinals indexed under `bytes`.
    #[inline]
    pub(crate) fn lookup(&self, bytes: &[u8]) -> &[ClauseId] {
        if self.map.is_empty() {
            return &[];
        }
        let len = bytes.len();
        if len < self.min_len || len > self.max_len {
            return &[];
        }
        if len < 64 && (self.len_mask & (1_u64 << len)) == 0 {
            return &[];
        }
        if let Some(&first) = bytes.first()
            && first < 128_u8
            && self
                .first_byte
                .get(usize::from(first >> 6_u32))
                .is_some_and(|&word| (word & (1_u64 << (first & 63_u8))) == 0)
        {
            return &[];
        }
        if let Some(&last) = bytes.last()
            && last < 128_u8
            && self
                .last_byte
                .get(usize::from(last >> 6_u32))
                .is_some_and(|&word| (word & (1_u64 << (last & 63_u8))) == 0)
        {
            return &[];
        }
        self.map.get(bytes).map_or(&[], Box::as_ref)
    }
}

/// Canonical zero-fallback indexed dispatch bucket for token roots and line roots.
#[derive(Clone, Debug)]
pub(crate) struct FusedBucket {
    /// O(1) exact byte-slice dispatch map (covers `CheckSource` and `CompiledRegex::ExactOneOf`).
    pub(crate) exact: ExactClauseMap,
    /// Fused regex-set chunks evaluated over each token/line.
    pub(crate) regex_chunks: Box<[FusedRegexChunk]>,
    /// Sorted ascending minimum-byte-length index (`min_len >= 1`, O(log C + matches)).
    pub(crate) min_len: MinLenIndex,
    /// Arbitrary-length negative-prefix trie exclusion index (`!hay.starts_with(prefix)`).
    pub(crate) exclude_prefixes: ExcludePrefixIndex,
    /// O(1) 1-based exact line-number dispatch map (`CheckLine { exact: Exact(line) }`).
    pub(crate) exact_line: ExactLineMap,
    /// O(1) owner AST-kind dispatch map for AST-owned token clauses constrained by parent kind.
    pub(crate) owner_kind: OwnerKindMap,
    /// Kind-discriminated clauses allowed strictly on explicit-kind token buckets (empty on unkinded buckets).
    pub(crate) kind_only: Box<[ClauseId]>,
}

impl FusedBucket {
    /// Create an empty dispatch bucket containing zero clauses.
    pub(crate) fn empty() -> Self {
        Self {
            exact: ExactClauseMap::empty(),
            regex_chunks: Box::new([]),
            min_len: MinLenIndex::empty(),
            exclude_prefixes: ExcludePrefixIndex::empty(),
            exact_line: ExactLineMap::empty(),
            owner_kind: OwnerKindMap::empty(),
            kind_only: Box::new([]),
        }
    }

    /// Report whether this bucket contains zero clauses.
    #[inline]
    pub(crate) fn is_empty(&self) -> Flag {
        if self.exact.is_empty() == Flag::Raised
            && self.regex_chunks.is_empty()
            && self.min_len.is_empty() == Flag::Raised
            && self.exclude_prefixes.is_empty() == Flag::Raised
            && self.exact_line.is_empty() == Flag::Raised
            && self.owner_kind.is_empty() == Flag::Raised
            && self.kind_only.is_empty()
        {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Iterate over every clause ordinal owned by this bucket.
    pub(crate) fn clauses(&self) -> impl Iterator<Item = ClauseId> + '_ {
        self.exact
            .unique_clauses
            .iter()
            .copied()
            .chain(
                self.regex_chunks
                    .iter()
                    .flat_map(|chunk| chunk.clauses.iter().copied()),
            )
            .chain(self.min_len.clauses())
            .chain(self.exclude_prefixes.clauses())
            .chain(self.exact_line.clauses())
            .chain(self.owner_kind.clauses())
            .chain(self.kind_only.iter().copied())
    }
}

/// One node stored contiguously inside `DirectProgram::trie_arena` (zero `Box<GuardedTrie>` hops).
#[derive(Clone, Debug)]
pub(crate) enum TrieNode {
    /// Fast-path leaf containing exactly one clause that still runs `matcher::match_root`.
    SingleLeaf {
        /// Zero-based clause ordinal.
        cid: u16,
        /// Admitted-mask word index (`cid >> 6`).
        word: u16,
        /// Admitted-mask bit (`1 << (cid & 63)`).
        bit: u64,
        /// Inline fast-gate pre-check.
        gate: ClauseFastGate,
    },
    /// 100% DAG-proven single-clause leaf emitting straight into `HitSlab` (zero `matcher` call).
    DirectLeaf(DirectLeafData),
    /// Prefix-proven single-clause leaf handing off pre-seeded registers to `matcher` at `resume_pc`.
    ResumeLeaf(ResumeLeafData),
    /// Leaf activating a packed bitset of candidate clauses with optional direct/resume overrides.
    Leaf(MultiLeafData),
    /// Same-node predicate branch with wildcard subtree.
    Split {
        /// Discriminator tested on the active node.
        key: SplitKey,
        /// Unconditional wildcard trie node.
        wildcard: TrieId,
    },
    /// Named AST field transition branching on child kind, presence, and multiplicity.
    Field {
        /// Field code to inspect on the active node.
        field: FieldCode,
        /// Specific child kind transitions.
        by_kind: KindLut,
        /// Transition taken for any child kind when present.
        any_kind: TrieId,
        /// Transition taken when the field is absent.
        absent: TrieId,
        /// Transition taken when the field has multiple children.
        multi_only: TrieId,
        /// Unconditional wildcard trie node.
        wildcard: TrieId,
        /// Raised iff a descendant `DirectLeaf`/`ResumeLeaf`/`Leaf` captures or resumes on this field.
        stream_children: Flag,
    },
    /// Unfielded direct-child kind presence transition.
    ChildKind {
        /// Direct child kind transitions.
        by_kind: KindLut,
        /// Unconditional wildcard trie node.
        wildcard: TrieId,
    },
    /// Closed direct-child existence/absence scan on kind + optional borrowed-text fact.
    ChildFactScan(Box<ChildFactScanData>),
    /// Upward parent transition (`steps` hops above the active node).
    Parent {
        /// Number of parent hops (`1` = immediate parent).
        steps: u8,
        /// Target ancestor kind transitions.
        by_kind: KindLut,
        /// Unconditional wildcard trie node.
        wildcard: TrieId,
    },
    /// Restore the active cursor back to the root node before continuing at `next`.
    ResetToRoot {
        /// Continuation trie node evaluated against the root node.
        next: TrieId,
    },
}
