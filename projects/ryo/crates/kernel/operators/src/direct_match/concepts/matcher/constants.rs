//! Constants for the flat register VM structural matcher.

use ryo_language::Count;

/// Sentinel `field_index` denoting an unresolved node ordinal awaiting lazy lookup.
pub(super) const UNRESOLVED_FI: Count = Count(usize::MAX);

/// Number of LRU slots in `DirectItemsCache`.
pub(super) const DIRECT_ITEMS_SLOTS: usize = 8;

/// Number of LRU slots in `SiblingKeyCache`.
pub(super) const SIBLING_INDEX_SLOTS: usize = 8;

/// Initial capacity for node/token scratch buffers in `MatcherState`.
pub(super) const BUF_INIT_CAP: usize = 32;

/// Initial capacity for sibling scratch buffer in `MatcherState`.
pub(super) const SIB_SCRATCH_CAP: usize = 16;

/// Retained capacity cap for `MatcherState::anc_chain_scratch`.
pub(super) const ANC_CHAIN_SCRATCH_CAP: usize = 64;

/// Retained capacity cap for `MatcherState::desc_stack`.
pub(super) const DESC_STACK_CAP: usize = 64;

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
