//! Split-dimension bitmask constants and arena budgets for `DispatchTrie` compilation.

use super::types::{FieldBindIdx, TrieDepth, TrieMask, UsedFieldIdx};
use crate::direct_match::concepts::compiler_shape::types::RarityScore;
use ryo_language::Count;

/// Trie split bit for structural tag tests.
pub(crate) const USED_TAG: TrieMask = TrieMask(1 << 0);
/// Trie split bit for source text tests.
pub(crate) const USED_TEXT: TrieMask = TrieMask(1 << 1);
/// Trie split bit for operator spelling tests.
pub(crate) const USED_OP: TrieMask = TrieMask(1 << 2);
/// Trie split bit for parent kind tests.
pub(crate) const USED_PARENT: TrieMask = TrieMask(1 << 3);
/// Trie split bit for first-byte mask tests.
pub(crate) const USED_FIRST_BYTE: TrieMask = TrieMask(1 << 4);
/// Trie split bit for child kind tests.
pub(crate) const USED_CHILD_KIND: TrieMask = TrieMask(1 << 5);
/// Trie split bit for static name fact tests.
pub(crate) const USED_STATIC_NAME: TrieMask = TrieMask(1 << 6);
/// Trie split bit for qualified name fact tests.
pub(crate) const USED_QUALIFIED_NAME: TrieMask = TrieMask(1 << 7);
/// Trie split bit for binding state fact tests.
pub(crate) const USED_BINDING_STATE: TrieMask = TrieMask(1 << 8);
/// Trie split bit for binding access fact tests.
pub(crate) const USED_BINDING_ACCESS: TrieMask = TrieMask(1 << 9);
/// Trie split bit for binding kind fact tests.
pub(crate) const USED_BINDING_KIND: TrieMask = TrieMask(1 << 10);
/// Trie split bit for zero binding-reads fact tests.
pub(crate) const USED_BINDING_READS_ZERO: TrieMask = TrieMask(1 << 11);
/// Trie split bit for zero binding-value-reads fact tests.
pub(crate) const USED_BINDING_VALUE_READS_ZERO: TrieMask = TrieMask(1 << 12);
/// Trie split bit for binding target fact tests.
pub(crate) const USED_BINDING_TARGET: TrieMask = TrieMask(1 << 13);
/// Trie split bit for root fact span comparison tests.
pub(crate) const USED_FACT_CMP_SPAN: TrieMask = TrieMask(1 << 14);
/// Trie split bit for parent ascent splits.
pub(crate) const USED_PARENT_ASCEND: TrieMask = TrieMask(1 << 15);
/// Trie split bit for shadowed-binding presence tests.
pub(crate) const USED_HAS_SHADOWED: TrieMask = TrieMask(1 << 16);
/// Trie split bit for zero numeric-exactness fact tests.
pub(crate) const USED_NUMERIC_EXACT_ZERO: TrieMask = TrieMask(1 << 17);
/// Trie split bit for zero string-escaped fact tests.
pub(crate) const USED_STRING_ESCAPED_ZERO: TrieMask = TrieMask(1 << 18);
/// Trie split bit for zero expression-purity fact tests.
pub(crate) const USED_EXPRESSION_PURE_ZERO: TrieMask = TrieMask(1 << 19);
/// Trie split bit for zero flow-reachability fact tests.
pub(crate) const USED_FLOW_REACHABLE_ZERO: TrieMask = TrieMask(1 << 20);
/// Trie split bit for zero flow-implicit-return fact tests.
pub(crate) const USED_FLOW_IMPLICIT_RETURN_ZERO: TrieMask = TrieMask(1 << 21);
/// Trie split bit for negated exact source-text membership tests.
pub(crate) const USED_NOT_IN_TEXT: TrieMask = TrieMask(1 << 22);
/// Trie split bit for negated exact static-name membership tests.
pub(crate) const USED_NOT_IN_STATIC_NAME: TrieMask = TrieMask(1 << 23);
/// Trie split bit for negated exact string-decoded membership tests.
pub(crate) const USED_NOT_IN_STRING_DECODED: TrieMask = TrieMask(1 << 24);
/// Trie split bit for positive borrowed-text fact regex/affix tests.
pub(crate) const USED_FACT_REGEX_MATCH: TrieMask = TrieMask(1 << 25);
/// Trie split bit for negative borrowed-text fact regex/affix tests.
pub(crate) const USED_FACT_REGEX_EXCLUDE: TrieMask = TrieMask(1 << 26);
/// Trie split bit for positive source-text regex/affix tests.
pub(crate) const USED_TEXT_REGEX_MATCH: TrieMask = TrieMask(1 << 27);
/// Trie split bit for negative source-text regex/affix tests.
pub(crate) const USED_TEXT_REGEX_EXCLUDE: TrieMask = TrieMask(1 << 28);
/// Trie split bit for closed positive direct-child fact scans.
pub(crate) const USED_CHILD_SCAN_EXISTS: TrieMask = TrieMask(1 << 29);
/// Trie split bit for closed negative direct-child fact scans.
pub(crate) const USED_CHILD_SCAN_ABSENT: TrieMask = TrieMask(1 << 30);

/// Compile-time arena node budget bounding deep field-chain fusion in large rule packs.
pub(crate) const MAX_TRIE_ARENA_NODES: usize = 65_536;
/// Maximum `HasByte` split nesting depth inside a dispatch trie.
pub(crate) const MAX_HAS_BYTE_DEPTH: TrieDepth = TrieDepth(4);
/// Minimum kind fanout above which a clause is treated as wildcard-kinded.
pub(crate) const WILDCARD_KIND_THRESHOLD: usize = 32;
/// Initial capacity of the dispatch trie node arena.
pub(crate) const ARENA_INIT_CAP: usize = 256;
/// Sentinel parent index for empty `field_bindings` chains.
pub(crate) const NO_FIELD_BIND: FieldBindIdx = FieldBindIdx(u32::MAX);
/// Sentinel parent index for empty `used_fields` chains.
pub(crate) const NO_USED_FIELD: UsedFieldIdx = UsedFieldIdx(u32::MAX);
/// Maximum number of root-level fields tracked for `ResetToRoot`.
pub(crate) const MAX_ROOT_USED_FIELDS: usize = 3;
/// Maximum number of `HasByte` splits allowed along a single trie path.
pub(crate) const MAX_USED_BYTES: usize = 3;
/// Maximum number of distinct ASCII first-byte buckets stored in a `FirstByteSplit`.
pub(crate) const MAX_FIRST_BYTE_SLOTS: usize = 255;
/// Sentinel LUT entry indicating an unmapped ASCII first byte.
pub(crate) const FIRST_BYTE_UNMAPPED: u8 = u8::MAX;
/// Retained capacity cap for reusable small scratch sets/buffers.
pub(crate) const SCRATCH_RETAIN_CAP: usize = 64;
/// Retained capacity cap for the iterative trie entry arena.
pub(crate) const ENTRY_BUF_RETAIN_CAP: usize = 65_536;
/// Minimum eligible entries required to emit a `ChildKind` split.
pub(crate) const MIN_CHILD_KIND_ENTRIES: usize = 3;
/// Minimum shared entries required to emit a `HasByte` split.
pub(crate) const MIN_HAS_BYTE_GROUP: Count = Count(2);
/// Minimum byte rarity score required to emit a `HasByte` split.
pub(crate) const MIN_HAS_BYTE_RARITY: RarityScore = RarityScore(1);
/// Maximum exact words indexed in a single source or fact `TextTrie`.
pub(crate) const MAX_EXACT_TEXT_WORDS: usize = 64;
/// Maximum operator spellings indexed in an `Op` `TextTrie`.
pub(crate) const MAX_EXACT_OP_WORDS: usize = 8;
