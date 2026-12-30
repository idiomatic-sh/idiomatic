//! Pure passive fused dispatch index IR (`FusedBucket`, `ExactClauseMap`, `MinLenIndex`, `ExcludePrefixIndex`, `ExactLineMap`, `OwnerKindMap`).

use crate::direct_match::concepts::vm_ir::schema::ClauseId;
use crate::direct_match::concepts::vm_search::schema::{
    CompiledAsciiCiMultiNeedle, CompiledByteRegex, CompiledByteRegexSet,
};
use rustc_hash::FxHashMap;
use ryo_language::{Flag, KindBits};

/// Transparent byte key inside `ExcludePrefixIndex` prefix trie.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct PrefixByte(pub(crate) u8);

/// Transparent node index inside `ExcludePrefixIndex::nodes`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TrieNodeIdx(pub(crate) u32);

/// Transparent group ordinal inside `ExcludePrefixIndex`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ExcludeGroupId(pub(crate) u32);

/// Transparent 1-based line key inside `ExactLineMap`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ExactLineKey(pub(crate) usize);

/// One sorted byte edge in `ExcludePrefixNode`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ExcludePrefixEdge {
    /// Transition byte.
    pub(crate) byte: PrefixByte,
    /// Target child node index.
    pub(crate) target: TrieNodeIdx,
}

/// One flat `(group_id, clause_id)` entry in `ExcludePrefixIndex`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ExcludePrefixEntry {
    /// Excluded prefix group ordinal.
    pub(crate) group: ExcludeGroupId,
    /// Clause ordinal gated by this prefix exclusion.
    pub(crate) clause: ClauseId,
}

/// Optional terminal excluded-prefix group ordinal attached to a prefix-trie node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ExcludeGroupSlot {
    /// No excluded prefix terminates at this trie node.
    None,
    /// Group index whose prefix terminates here.
    Group(ExcludeGroupId),
}

/// One node in the arbitrary-length byte prefix trie of `ExcludePrefixIndex`.
#[derive(Clone, Debug)]
pub(crate) struct ExcludePrefixNode {
    /// Sorted byte-to-child transitions.
    pub(crate) edges: Box<[ExcludePrefixEdge]>,
    /// Excluded prefix group terminating at this node, if any.
    pub(crate) group: ExcludeGroupSlot,
}

/// Sorted ascending minimum-byte-length dispatch index (`min_len >= 1`, O(log C + matches)).
#[derive(Clone, Debug)]
pub(crate) struct MinLenIndex {
    /// `(min_len, clause_id)` entries sorted ascending by `(min_len, clause_id)`.
    pub(crate) entries: Box<[(u16, ClauseId)]>,
}

/// Arbitrary-length negative-prefix (`!hay.starts_with(prefix)`) dispatch index backed by a prefix trie.
#[derive(Clone, Debug)]
pub(crate) struct ExcludePrefixIndex {
    /// Compact prefix trie over distinct excluded prefixes.
    pub(crate) nodes: Box<[ExcludePrefixNode]>,
    /// Flat entries sorted by `(group, clause)` for cache-local scans.
    pub(crate) entries: Box<[ExcludePrefixEntry]>,
}

/// O(1) 1-based exact line-number dispatch map for `CheckLine { exact: Exact(line) }`.
#[derive(Clone, Debug)]
pub(crate) struct ExactLineMap {
    /// Map from 1-based line number to matching clause ordinals.
    pub(crate) map: FxHashMap<ExactLineKey, Box<[ClauseId]>>,
    /// Deduplicated list of all clause ordinals indexed by line number.
    pub(crate) unique_clauses: Box<[ClauseId]>,
}

/// O(1) owner AST-kind dispatch map for AST-owned token clauses constrained by parent kind.
#[derive(Clone, Debug)]
pub(crate) struct OwnerKindMap {
    /// Map from owning AST `KindBits` to matching clause ordinals.
    pub(crate) map: FxHashMap<KindBits, Box<[ClauseId]>>,
    /// Deduplicated list of all clause ordinals indexed by owner kind.
    pub(crate) unique_clauses: Box<[ClauseId]>,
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
    /// Per-pattern compiled regexes aligned 1:1 with `clauses` when `clauses.len() > 1`.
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
    /// Kind-discriminated clauses allowed strictly on explicit-kind token buckets.
    pub(crate) kind_only: Box<[ClauseId]>,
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

/// Optional pre-filtered live regex-chunk index slice supplied to fused bucket dispatch.
#[derive(Clone, Copy, Debug)]
pub(crate) enum LiveChunkList<'a> {
    /// Evaluate every chunk in `bucket.regex_chunks` (checking clause admission per chunk).
    All,
    /// Evaluate only the precomputed live chunk indices.
    Precomputed(&'a [usize]),
}
