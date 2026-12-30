//! Screening budgets, kind-flag masks, escape prefixes, and regex synthesis fragments.

/// Kind-flag bit marking a kind as requiring subtree descent.
pub(crate) const KF_DESCEND: u8 = 1;
/// Kind-flag bit marking a kind as active in the dispatch table.
pub(crate) const KF_ACTIVE: u8 = 2;
/// Kind-flag bit marking a kind as requiring cached token lookups.
pub(crate) const KF_CACHE_TOKS: u8 = 4;

/// Chunk size used when batching `>= 4`-byte screening literals.
pub(crate) const CHUNK_SIZE: usize = 32;
/// Chunk size used when batching `2..=3`-byte short screening literals.
pub(crate) const SHORT_CHUNK_SIZE: usize = 16;
/// Maximum number of literal screening groups retained per clause.
pub(crate) const MAX_LITERAL_GROUPS: usize = 2;

/// Maximum number of unique hoisted scoped ancestor guards per compiled pack (`u64` bitmask).
pub(crate) const MAX_SCOPED_GUARDS: usize = 64;
/// Maximum positive direct child depth searched when hoisting closed ancestor guards.
pub(crate) const MAX_HOIST_CHAIN_DEPTH: usize = 4;

/// Single backslash byte literal used in escape screening.
pub(crate) const BACKSLASH_BYTES: &[u8] = b"\\";
/// Single ampersand byte literal used in entity-escape screening.
pub(crate) const AMPERSAND_BYTES: &[u8] = b"&";
/// Sentinel marker representing non-ASCII screening matches.
pub(crate) const NON_ASCII_MARKER: &[u8] = b"";

/// Two-byte escape prefix `\u`.
pub(crate) const ESCAPE_LOWER_U: [u8; 2] = *b"\\u";
/// Two-byte escape prefix `\U`.
pub(crate) const ESCAPE_UPPER_U: [u8; 2] = *b"\\U";
/// Two-byte escape prefix `\x`.
pub(crate) const ESCAPE_LOWER_X: [u8; 2] = *b"\\x";
/// Two-byte escape prefix `\\\n`.
pub(crate) const ESCAPE_NEWLINE: [u8; 2] = *b"\\\n";
/// Two-byte escape prefix `\\\r`.
pub(crate) const ESCAPE_CR: [u8; 2] = *b"\\\r";
/// Single-byte entity prefix `&`.
pub(crate) const ESCAPE_AMPERSAND: [u8; 1] = *b"&";

/// Regex hex escape prefix `\x`.
pub(crate) const RE_HEX_PREFIX: &str = "\\x";
/// Regex class matching any non-byte Unicode scalar (`[^\x00-\xff]`).
pub(crate) const RE_NON_LATIN1_CLASS: &str = "[^\\x00-\\xff]";
/// Regex non-ASCII byte range tail `\x80-\xff]`.
pub(crate) const RE_NON_ASCII_TAIL: &str = "\\x80-\\xff]";
/// Regex non-ASCII byte class `[\x80-\xff]`.
pub(crate) const RE_NON_ASCII_CLASS: &str = "[\\x80-\\xff]";
/// Regex start-anchored non-Unicode group opener `(?-u:\A`.
pub(crate) const RE_BYTES_ANCHOR_START: &str = "(?-u:\\A";
/// Regex start-anchored optional-empty group opener `(?-u:\A(?:\z|`.
pub(crate) const RE_BYTES_ANCHOR_OPT_EMPTY: &str = "(?-u:\\A(?:\\z|";
/// Regex start-anchored alternation group opener `(?-u:\A(?:`.
pub(crate) const RE_BYTES_ANCHOR_ALT_OPEN: &str = "(?-u:\\A(?:";
/// Regex non-Unicode group opener `(?-u:`.
pub(crate) const RE_BYTES_GROUP_OPEN: &str = "(?-u:";
/// Regex end-of-text group closer `\z)`.
pub(crate) const RE_ANCHOR_END_CLOSE: &str = "\\z)";
/// Regex alternation end-of-text closer `)\z)`.
pub(crate) const RE_ALT_ANCHOR_END_CLOSE: &str = ")\\z)";
/// Regex minimum-length quantifier closer `,}\z)`.
pub(crate) const RE_MIN_QUANT_END_CLOSE: &str = ",}\\z)";
/// Regex double group closer `))`.
pub(crate) const RE_DOUBLE_CLOSE: &str = "))";
