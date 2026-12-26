//! Constants for the flat register VM structural matcher.

use ryo_language::Count;

/// Sentinel `field_index` denoting an unresolved node ordinal awaiting lazy lookup.
pub(super) const UNRESOLVED_FI: Count = Count(usize::MAX);

/// Number of LRU slots in `DirectItemsCache`.
pub(super) const DIRECT_ITEMS_SLOTS: usize = 8;

/// Number of LRU slots in `SiblingKeyCache`.
pub(super) const SIBLING_INDEX_SLOTS: usize = 8;

/// Maximum sibling list length eligible for inline cached small-array hashing.
pub(super) const SMALL_CACHED_LIMIT: usize = 16;

/// Maximum sibling list length eligible for stack-allocated uncached probing.
pub(super) const SMALL_UNCACHED_LIMIT: usize = 6;

/// Initial capacity for node/token scratch buffers in `MatcherState`.
pub(super) const BUF_INIT_CAP: usize = 32;

/// Initial capacity for sibling scratch buffer in `MatcherState`.
pub(super) const SIB_SCRATCH_CAP: usize = 16;

/// Hash domain tag for byte-slice sibling keys.
pub(super) const KEY_TAG_BYTES: u8 = 0;

/// Hash domain tag for integer sibling keys.
pub(super) const KEY_TAG_NUM: u8 = 1;

/// Hash domain tag for text sibling keys.
pub(super) const KEY_TAG_TEXT: u8 = 2;

/// Hash domain tag for expression sibling keys.
pub(super) const KEY_TAG_EXPR: u8 = 3;

/// Hash sub-tag for integer expression literals.
pub(super) const KEY_LIT_INT: u8 = 0;

/// Hash sub-tag for double expression literals.
pub(super) const KEY_LIT_DOUBLE: u8 = 1;

/// Upper bound of ASCII byte values for single-byte regex class lookup.
pub(super) const ASCII_LIMIT: u8 = 128;

/// Bit shift dividing a byte index into 64-bit mask words.
pub(super) const WORD_SHIFT: u8 = 6;

/// Bit mask selecting a bit within a 64-bit mask word.
pub(super) const WORD_MASK: u8 = 63;
