//! Constants for the flat register VM structural matcher.

use ryo_language::Count;

/// Sentinel `field_index` denoting an unresolved node ordinal awaiting lazy lookup.
pub(super) const UNRESOLVED_FI: Count = Count(usize::MAX);

/// Eight recent lists plus two slots for costly enclosing lists.
pub(super) const SIBLING_INDEX_SLOTS: usize = 10;

/// Both projections use the same bounded replacement order.
pub(super) const DIRECT_ITEMS_SLOTS: usize = SIBLING_INDEX_SLOTS;

/// Evict among the oldest three. The seven newest and the incoming
/// request retain the eight-entry LRU working set.
pub(super) const COLD_SLOTS: usize = 3;

/// Hash domain tag for byte-slice sibling keys.
pub(super) const KEY_TAG_BYTES: u8 = 0;

/// Hash domain tag for integer sibling keys.
pub(super) const KEY_TAG_NUM: u8 = 1;

/// Hash domain tag for text sibling keys.
pub(super) const KEY_TAG_TEXT: u8 = 2;

/// Hash domain tag for expression sibling keys.
pub(super) const KEY_TAG_EXPR: u8 = 3;

/// Hash domain tag for canonical floating-point ordering sibling keys.
pub(super) const KEY_TAG_FLOAT: u8 = 4;

/// Upper bound of ASCII byte values for single-byte regex class lookup.
pub(super) const ASCII_LIMIT: u8 = 128;

/// Bit shift dividing a byte index into 64-bit mask words.
pub(super) const WORD_SHIFT: u8 = 6;

/// Bit mask selecting a bit within a 64-bit mask word.
pub(super) const WORD_MASK: u8 = 63;

/// Maximum retained element capacity for reusable per-session scratch vectors after clear.
pub(super) const SCRATCH_RETAIN_CAP: usize = 65_536;

/// Maximum retained bucket capacity for per-node `field_counts` maps after clear.
pub(super) const FIELD_COUNTS_RETAIN_CAP: usize = 32;

/// Maximum retained bucket capacity for per-slot `SiblingKeyIndex::buckets` maps after clear.
pub(super) const SIBLING_BUCKETS_RETAIN_CAP: usize = 128;

/// Maximum retained bucket capacity for cross-file recycled memo and descendant lookup maps.
pub(super) const MEMO_RETAIN_CAP: usize = 512;

/// Maximum retained bucket capacity for cross-file recycled descendant slot maps.
pub(super) const DESC_MAP_RETAIN_CAP: usize = 512;

/// In-file entry ceiling for `anc_probe_memo`, `anc_chain_memo`, `sem_neg_memo`, and `memo_nodes`.
pub(super) const MEMO_MAX_ENTRIES: usize = 65_536;
