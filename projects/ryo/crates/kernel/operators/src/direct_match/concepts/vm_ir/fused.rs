//! Native zero-fallback dispatch indexes (`MinLenIndex`, `ExcludePrefixIndex`, `ExactLineMap`) for `FusedBucket`.

use crate::direct_match::schema::ClauseId;
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::{Count, Flag, KindBits, Offset};
use std::collections::BTreeMap;

/// Sorted ascending minimum-byte-length dispatch index (`min_len >= 1`, O(log C + matches)).
#[derive(Clone, Debug)]
pub(crate) struct MinLenIndex {
    /// `(min_len, clause_id)` entries sorted ascending by `(min_len, clause_id)`.
    entries: Box<[(u16, ClauseId)]>,
}

impl MinLenIndex {
    /// Create an empty minimum-length index.
    pub(crate) fn empty() -> Self {
        Self {
            entries: Box::new([]),
        }
    }

    /// Build a sorted minimum-length index from `(min_len, clause_id)` entries.
    pub(crate) fn from_entries(mut entries: Vec<(u16, ClauseId)>) -> Self {
        entries.sort_unstable_by_key(|&(min_len, cid)| (min_len, cid.0));
        entries.dedup();
        Self {
            entries: entries.into_boxed_slice(),
        }
    }

    /// Report whether this index contains zero clauses.
    #[inline]
    pub(crate) fn is_empty(&self) -> Flag {
        if self.entries.is_empty() {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Return the prefix slice of all entries whose `min_len <= byte_len` in O(log C).
    #[inline]
    pub(crate) fn matching(&self, byte_len: usize) -> &[(u16, ClauseId)] {
        if self.entries.is_empty() {
            return &[];
        }
        let cap = u16::try_from(byte_len).unwrap_or(u16::MAX);
        let end = self.entries.partition_point(|&(min_len, _)| min_len <= cap);
        match self.entries.get(..end) {
            Some(slice) => slice,
            None => &[],
        }
    }

    /// Iterate over every clause ordinal stored in this index.
    pub(crate) fn clauses(&self) -> impl Iterator<Item = ClauseId> + '_ {
        self.entries.iter().map(|&(_, cid)| cid)
    }
}

/// Optional terminal excluded-prefix group ordinal attached to a prefix-trie node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ExcludeGroupSlot {
    /// No excluded prefix terminates at this trie node.
    None,
    /// Group index into `ExcludePrefixIndex::groups` whose prefix terminates here.
    Group(u32),
}

/// One node in the arbitrary-length byte prefix trie of `ExcludePrefixIndex`.
#[derive(Clone, Debug)]
struct ExcludePrefixNode {
    /// Sorted `(byte, child_node_index)` transitions.
    edges: Box<[(u8, u32)]>,
    /// Excluded prefix group terminating at this node, if any.
    group: ExcludeGroupSlot,
}

/// Arbitrary-length negative-prefix (`!hay.starts_with(prefix)`) dispatch index backed by a prefix trie.
#[derive(Clone, Debug)]
pub(crate) struct ExcludePrefixIndex {
    /// Compact prefix trie over distinct excluded prefixes.
    nodes: Box<[ExcludePrefixNode]>,
    /// Flat `(group_id, clause_id)` entries sorted by `(group_id, clause_id)` for cache-local scans.
    entries: Box<[(u32, ClauseId)]>,
}

/// Mutable builder node used only during `ExcludePrefixIndex::from_entries`.
struct BuildNode {
    /// Outgoing byte transitions in sorted key order.
    edges: BTreeMap<u8, u32>,
    /// Terminal excluded group slot.
    group: ExcludeGroupSlot,
}

impl BuildNode {
    /// Creates an empty prefix-trie builder node.
    const fn empty() -> Self {
        Self {
            edges: BTreeMap::new(),
            group: ExcludeGroupSlot::None,
        }
    }
}

/// Mutable prefix-trie arena builder used only during `ExcludePrefixIndex::from_entries`.
struct PrefixTrieBuilder {
    /// Builder nodes allocated sequentially starting from root `0`.
    nodes: Vec<BuildNode>,
}

impl PrefixTrieBuilder {
    /// Create a builder initialized with an empty root node.
    fn new() -> Self {
        Self {
            nodes: vec![BuildNode::empty()],
        }
    }

    /// Insert one byte prefix path into the mutable prefix trie and attach `group_id` at the terminal node.
    fn insert_path(&mut self, prefix: &[u8], group_id: u32) {
        let mut cur = 0_usize;
        for &byte in prefix {
            let next_idx = if let Some(&existing) =
                self.nodes.get(cur).and_then(|node| node.edges.get(&byte))
            {
                usize::try_from(existing).unwrap_or(0)
            } else {
                let new_id = u32::try_from(self.nodes.len()).unwrap_or(u32::MAX);
                let new_idx = self.nodes.len();
                self.nodes.push(BuildNode::empty());
                if let Some(node) = self.nodes.get_mut(cur) {
                    node.edges.extend([(byte, new_id)]);
                }
                new_idx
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
            .into_iter()
            .map(|node| ExcludePrefixNode {
                edges: node.edges.into_iter().collect(),
                group: node.group,
            })
            .collect()
    }
}

impl ExcludePrefixIndex {
    /// Create an empty negative-prefix exclusion index.
    pub(crate) fn empty() -> Self {
        Self {
            nodes: Box::new([]),
            entries: Box::new([]),
        }
    }

    /// Build a prefix-trie exclusion index from arbitrary-length `(prefix, clause_id)` entries.
    pub(crate) fn from_entries(mut raw_entries: Vec<(Box<[u8]>, ClauseId)>) -> Self {
        if raw_entries.is_empty() {
            return Self::empty();
        }
        raw_entries.sort_unstable_by(|lhs, rhs| lhs.0.cmp(&rhs.0).then_with(|| lhs.1.cmp(&rhs.1)));
        raw_entries.dedup();
        let mut builder = PrefixTrieBuilder::new();
        let mut flat_entries: Vec<(u32, ClauseId)> = Vec::with_capacity(raw_entries.len());
        let mut group_count = 0_u32;
        for group in raw_entries.chunk_by(|lhs, rhs| lhs.0 == rhs.0) {
            let Some((prefix, _)) = group.first() else {
                continue;
            };
            let group_id = group_count;
            group_count = group_count.saturating_add(1);
            builder.insert_path(prefix.as_ref(), group_id);
            flat_entries.extend(group.iter().map(|&(_, cid)| (group_id, cid)));
        }
        Self {
            nodes: builder.finish(),
            entries: flat_entries.into_boxed_slice(),
        }
    }

    /// Report whether this index contains zero clauses.
    #[inline]
    pub(crate) fn is_empty(&self) -> Flag {
        if self.entries.is_empty() {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Invoke `visit` for every clause whose excluded prefix does NOT match the start of `bytes`.
    #[inline]
    pub(crate) fn visit_non_matching<E>(
        &self,
        bytes: &[u8],
        mut visit: impl FnMut(ClauseId) -> Result<(), E>,
    ) -> Result<(), E> {
        if self.entries.is_empty() {
            return Ok(());
        }
        let mut matched_lo = 0_u64;
        let mut matched_hi: Vec<u32> = Vec::new();
        let mut cur = 0_usize;
        for &byte in bytes {
            let Some(node) = self.nodes.get(cur) else {
                break;
            };
            let next = if node.edges.len() <= 8 {
                node.edges
                    .iter()
                    .find_map(|&(edge_byte, target)| (edge_byte == byte).then_some(target))
            } else {
                node.edges
                    .binary_search_by_key(&byte, |&(edge_byte, _)| edge_byte)
                    .ok()
                    .and_then(|pos| node.edges.get(pos).map(|&(_, target)| target))
            };
            let Some(target) = next else {
                break;
            };
            cur = usize::try_from(target).unwrap_or(usize::MAX);
            if let Some(next_node) = self.nodes.get(cur)
                && let ExcludeGroupSlot::Group(group_id) = next_node.group
            {
                if group_id < 64 {
                    matched_lo |= 1_u64 << group_id;
                } else {
                    matched_hi.push(group_id);
                }
            }
        }
        if matched_hi.len() > 1 {
            matched_hi.sort_unstable();
        }
        for &(gid, cid) in &self.entries {
            let excluded = if gid < 64 {
                (matched_lo & (1_u64 << gid)) != 0
            } else {
                matched_hi.binary_search(&gid).is_ok()
            };
            if !excluded {
                visit(cid)?;
            }
        }
        Ok(())
    }

    /// Iterate over every clause ordinal stored in this index.
    pub(crate) fn clauses(&self) -> impl Iterator<Item = ClauseId> + '_ {
        self.entries.iter().map(|&(_, cid)| cid)
    }
}

/// O(1) 1-based exact line-number dispatch map for `CheckLine { exact: Exact(line) }`.
#[derive(Clone, Debug)]
pub(crate) struct ExactLineMap {
    /// Map from 1-based line number to matching clause ordinals.
    map: FxHashMap<usize, Box<[ClauseId]>>,
    /// Deduplicated list of all clause ordinals indexed by line number.
    unique_clauses: Box<[ClauseId]>,
}

impl ExactLineMap {
    /// Create an empty 1-based line-number dispatch map.
    pub(crate) fn empty() -> Self {
        Self {
            map: FxHashMap::default(),
            unique_clauses: Box::new([]),
        }
    }

    /// Build an O(1) 1-based line-number dispatch map from `(line_number, clause_id)` entries.
    pub(crate) fn from_entries(mut entries: Vec<(usize, ClauseId)>) -> Self {
        if entries.is_empty() {
            return Self::empty();
        }
        entries.sort_unstable_by_key(|&(line, cid)| (line, cid.0));
        entries.dedup();
        let mut unique: Vec<ClauseId> = entries.iter().map(|&(_, cid)| cid).collect();
        unique.sort_unstable();
        unique.dedup();
        let mut map: FxHashMap<usize, Box<[ClauseId]>> =
            FxHashMap::with_capacity_and_hasher(entries.len(), FxBuildHasher);
        for group in entries.chunk_by(|lhs, rhs| lhs.0 == rhs.0) {
            let Some(&(line, _)) = group.first() else {
                continue;
            };
            let cids: Box<[ClauseId]> = group.iter().map(|&(_, cid)| cid).collect();
            map.extend([(line, cids)]);
        }
        Self {
            map,
            unique_clauses: unique.into_boxed_slice(),
        }
    }

    /// Report whether this line-number map contains zero clauses.
    #[inline]
    pub(crate) fn is_empty(&self) -> Flag {
        if self.map.is_empty() {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// O(1) lookup of clauses anchored on 1-based `line_number`.
    #[inline]
    pub(crate) fn lookup(&self, line_number: usize) -> &[ClauseId] {
        if self.map.is_empty() {
            return &[];
        }
        self.map.get(&line_number).map_or(&[], Box::as_ref)
    }

    /// Iterate over every clause ordinal stored in this map.
    pub(crate) fn clauses(&self) -> impl Iterator<Item = ClauseId> + '_ {
        self.unique_clauses.iter().copied()
    }
}

/// O(1) owner AST-kind dispatch map for AST-owned token clauses constrained by parent kind.
#[derive(Clone, Debug)]
pub(crate) struct OwnerKindMap {
    /// Map from owning AST `KindBits` to matching clause ordinals.
    map: FxHashMap<KindBits, Box<[ClauseId]>>,
    /// Deduplicated list of all clause ordinals indexed by owner kind.
    unique_clauses: Box<[ClauseId]>,
}

impl OwnerKindMap {
    /// Create an empty owner-kind dispatch map.
    pub(crate) fn empty() -> Self {
        Self {
            map: FxHashMap::default(),
            unique_clauses: Box::new([]),
        }
    }

    /// Build an O(1) owner-kind dispatch map from `(owner_kind, clause_id)` entries.
    pub(crate) fn from_entries(mut entries: Vec<(KindBits, ClauseId)>) -> Self {
        if entries.is_empty() {
            return Self::empty();
        }
        entries.sort_unstable_by_key(|&(kind, cid)| (u16::from(kind), cid.0));
        entries.dedup();
        let mut unique: Vec<ClauseId> = entries.iter().map(|&(_, cid)| cid).collect();
        unique.sort_unstable();
        unique.dedup();
        let mut map: FxHashMap<KindBits, Box<[ClauseId]>> =
            FxHashMap::with_capacity_and_hasher(entries.len(), FxBuildHasher);
        for group in entries.chunk_by(|lhs, rhs| lhs.0 == rhs.0) {
            let Some(&(kind, _)) = group.first() else {
                continue;
            };
            let cids: Box<[ClauseId]> = group.iter().map(|&(_, cid)| cid).collect();
            map.extend([(kind, cids)]);
        }
        Self {
            map,
            unique_clauses: unique.into_boxed_slice(),
        }
    }

    /// Report whether this owner-kind map contains zero clauses.
    #[inline]
    pub(crate) fn is_empty(&self) -> Flag {
        if self.map.is_empty() {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// O(1) lookup of clauses anchored under owning AST `kind`.
    #[inline]
    pub(crate) fn lookup(&self, kind: KindBits) -> &[ClauseId] {
        if self.map.is_empty() {
            return &[];
        }
        self.map.get(&kind).map_or(&[], Box::as_ref)
    }

    /// Iterate over every clause ordinal stored in this map.
    pub(crate) fn clauses(&self) -> impl Iterator<Item = ClauseId> + '_ {
        self.unique_clauses.iter().copied()
    }
}

/// Optional 1-based line number supplied when dispatching token-root or line-root buckets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LineNumberQuery {
    /// Exact line number not needed (e.g. `bucket.exact_line` is empty).
    None,
    /// One-based line index of the candidate source line or token start.
    OneBased(usize),
}

/// Optional owning AST kind supplied when dispatching `FusedBucket::owner_kind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OwnerKindQuery {
    /// Owner kind is inapplicable (line-root, flat token-root, or owner-agnostic precheck dispatch).
    None,
    /// Exact owning AST node kind during `eval_node`.
    Kind(KindBits),
}

/// Lazily populate physical line-start byte offsets and resolve the 1-based line of `start`
/// ONLY when `bucket.exact_line` is non-empty (zero cost for buckets without exact-line clauses).
#[inline]
pub(crate) fn resolve_bucket_line_query(
    bucket: &super::trie::FusedBucket,
    source: &[u8],
    start: Offset,
    line_starts: &mut Vec<Count>,
) -> LineNumberQuery {
    if bucket.exact_line.is_empty() == Flag::Raised {
        return LineNumberQuery::None;
    }
    if line_starts.is_empty() {
        line_starts.push(Count(0));
        let mut next_allowed = 0_usize;
        for pos in memchr::memchr2_iter(b'\n', b'\r', source) {
            if pos < next_allowed {
                continue;
            }
            next_allowed = if source.get(pos) == Some(&b'\r') && source.get(pos + 1) == Some(&b'\n')
            {
                pos + 2
            } else {
                pos + 1
            };
            line_starts.push(Count(next_allowed));
        }
    }
    let lo = usize::try_from(start.0).unwrap_or(usize::MAX);
    let line = line_starts.partition_point(|entry| entry.0 <= lo);
    LineNumberQuery::OneBased(line)
}

/// Live regex chunk selection for `dispatch_fused_bucket`.
#[derive(Clone, Copy)]
pub(crate) enum LiveChunkList<'a> {
    /// Check every chunk whose clause list contains at least one admitted clause.
    CheckAdmitted(&'a [Flag]),
    /// Iterate only these precomputed live chunk indices.
    Precomputed(&'a [usize]),
}

/// Pre-scanned byte classification flags for fused `RegexSet` chunks.
#[derive(Clone, Copy)]
struct SliceByteClasses {
    /// Raised when the slice contains at least one ASCII non-whitespace byte.
    has_ascii_non_ws: Flag,
    /// Raised when the slice contains an ASCII or UTF-8 digit lead byte.
    has_digit: Flag,
}

/// Scan `bytes` once for ASCII non-whitespace and digit lead bytes.
#[inline]
fn classify_slice_bytes(bytes: &[u8]) -> SliceByteClasses {
    let mut has_ascii_non_ws = Flag::Lowered;
    let mut has_digit = Flag::Lowered;
    for &byte in bytes {
        if byte < 128 {
            if !matches!(byte, b' ' | b'\t' | b'\n' | b'\r') {
                has_ascii_non_ws = Flag::Raised;
                if byte.is_ascii_digit() {
                    has_digit = Flag::Raised;
                    break;
                }
            }
        } else if matches!(byte, 0xD9 | 0xDB | 0xDF | 0xE0 | 0xE1 | 0xEA | 0xEF | 0xF0) {
            has_digit = Flag::Raised;
        } else {
            // Other non-ASCII bytes do not affect digit or ASCII checks.
        }
    }
    SliceByteClasses {
        has_ascii_non_ws,
        has_digit,
    }
}

/// Stateful visitor wrapper dispatching fused regex chunks via `&mut self`.
struct ChunkVisitor<F>(F);

impl<F, E> ChunkVisitor<F>
where
    F: FnMut(ClauseId) -> Result<(), E>,
{
    /// Evaluate one `FusedRegexChunk` against `bytes` and invoke the visitor for every matching clause.
    #[inline]
    fn dispatch_chunk(
        &mut self,
        chunk: &super::trie::FusedRegexChunk,
        bytes: &[u8],
        classes: SliceByteClasses,
    ) -> Result<(), E> {
        if chunk.needs_ascii_non_ws == Flag::Raised && classes.has_ascii_non_ws == Flag::Lowered {
            return Ok(());
        }
        if chunk.needs_digit == Flag::Raised && classes.has_digit == Flag::Lowered {
            return Ok(());
        }
        if let super::trie::ChunkPrefilter::AsciiCaseInsensitive(automaton) = &chunk.prefilter
            && automaton.is_match(bytes) == Flag::Lowered
        {
            return Ok(());
        }
        if chunk.set.is_match(bytes) == Flag::Lowered {
            return Ok(());
        }
        if let [only_cid] = chunk.clauses.as_ref() {
            return (self.0)(*only_cid);
        }
        for (regex, &cid) in chunk.patterns.iter().zip(chunk.clauses.iter()) {
            if regex.is_match(bytes) == Flag::Raised {
                (self.0)(cid)?;
            }
        }
        Ok(())
    }
}

/// Borrowed per-clause admission table passed to bounded chunk admission checks.
#[derive(Clone, Copy)]
struct AdmittedTable<'a>(&'a [Flag]);

impl AdmittedTable<'_> {
    /// Check whether a bounded fused regex chunk (`<= 16` clauses) contains any admitted clause.
    #[inline]
    fn chunk_has_admitted(self, clauses: &[ClauseId]) -> Flag {
        if clauses
            .iter()
            .any(|cid| self.0.get(cid.0) == Some(&Flag::Raised))
        {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
}

/// Lazily computed `SliceByteClasses` avoiding byte scans when zero regex chunks are live.
#[derive(Clone, Copy)]
enum LazySliceByteClasses {
    /// Not yet classified for this byte slice.
    Uncomputed,
    /// Already classified.
    Ready(SliceByteClasses),
}

/// Canonical single-pass dispatch across every native index inside a `FusedBucket`.
#[inline]
pub(crate) fn dispatch_fused_bucket<E>(
    bucket: &super::trie::FusedBucket,
    live_chunks: LiveChunkList<'_>,
    bytes: &[u8],
    line_num: LineNumberQuery,
    owner_kind: OwnerKindQuery,
    mut visit: impl FnMut(ClauseId) -> Result<(), E>,
) -> Result<(), E> {
    for &cid in bucket.exact.lookup(bytes) {
        visit(cid)?;
    }
    if !bucket.regex_chunks.is_empty() {
        let mut visitor = ChunkVisitor(&mut visit);
        match live_chunks {
            LiveChunkList::Precomputed(idxs) => {
                if !idxs.is_empty() {
                    let classes = classify_slice_bytes(bytes);
                    for &ci in idxs {
                        if let Some(chunk) = bucket.regex_chunks.get(ci) {
                            visitor.dispatch_chunk(chunk, bytes, classes)?;
                        }
                    }
                }
            }
            LiveChunkList::CheckAdmitted(admitted) => {
                let table = AdmittedTable(admitted);
                let mut lazy_classes = LazySliceByteClasses::Uncomputed;
                for chunk in &bucket.regex_chunks {
                    if table.chunk_has_admitted(&chunk.clauses) == Flag::Raised {
                        let classes = match lazy_classes {
                            LazySliceByteClasses::Ready(ready) => ready,
                            LazySliceByteClasses::Uncomputed => {
                                let computed = classify_slice_bytes(bytes);
                                lazy_classes = LazySliceByteClasses::Ready(computed);
                                computed
                            }
                        };
                        visitor.dispatch_chunk(chunk, bytes, classes)?;
                    }
                }
            }
        }
    }
    for &(_, cid) in bucket.min_len.matching(bytes.len()) {
        visit(cid)?;
    }
    bucket
        .exclude_prefixes
        .visit_non_matching(bytes, &mut visit)?;
    if let LineNumberQuery::OneBased(line) = line_num {
        for &cid in bucket.exact_line.lookup(line) {
            visit(cid)?;
        }
    }
    match owner_kind {
        OwnerKindQuery::None => {}
        OwnerKindQuery::Kind(kind) => {
            for &cid in bucket.owner_kind.lookup(kind) {
                visit(cid)?;
            }
        }
    }
    for &cid in &bucket.kind_only {
        visit(cid)?;
    }
    Ok(())
}
