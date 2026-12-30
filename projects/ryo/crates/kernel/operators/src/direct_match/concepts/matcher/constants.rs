//! Constants for the flat register VM structural matcher.

use ryo_language::Count;

/// Instrumentation point for allocating reusable per-worker matcher scratch.
pub(super) const POINT_NEW_SCRATCH: &str =
    "ryo_operators::direct_match::concepts::matcher::service.new_scratch";

/// Sentinel `field_index` denoting an unresolved node ordinal awaiting lazy lookup.
pub(super) const UNRESOLVED_FI: Count = Count(usize::MAX);

/// Number of bound capture slots stored inline before promoting to the overflow vector.
pub(super) const INLINE_SLOTS_CAP: usize = 4;

/// Maximum number of recycled lifetime-free descendant shard slots retained per worker.
pub(super) const DESC_RECYCLE_SLOTS_CAP: usize = 32;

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

/// Canonical positive-zero float ordering key (`f1` + 32 zero hex digits).
pub(super) const CANONICAL_ZERO_FLOAT_KEY: &[u8] = b"f100000000000000000000000000000000";

/// Negative-zero IEEE-754 bit encoding if emitted directly with sign tag `'1'`.
pub(super) const NEGATIVE_ZERO_FLOAT_KEY: &[u8] = b"f100000000000000008000000000000000";

/// Negative-zero inverted encoding if emitted with sign tag `'0'`.
pub(super) const NEGATIVE_ZERO_INV_KEY: &[u8] = b"f0ffffffffffffffff7fffffffffffffff";

/// Lowercase ASCII NaN sentinel for canonical float ordering keys.
pub(super) const NAN_ASCII_KEY: &[u8] = b"nan";

/// ASCII negative-zero textual sentinel for canonical float ordering keys.
pub(super) const NEG_ZERO_ASCII_KEY: &[u8] = b"-0.0";

/// IEEE-754 binary64 exponent mask.
pub(super) const F64_EXP_MASK: u64 = 0x7ff0_0000_0000_0000;

/// IEEE-754 binary64 significand mask.
pub(super) const F64_MANT_MASK: u64 = 0x000f_ffff_ffff_ffff;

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

/// Fixed stack capacity for iterative Merge-Sort Tree descent (covers up to 2^63 bucket entries).
pub(super) const MST_STACK_CAP: usize = 64;
