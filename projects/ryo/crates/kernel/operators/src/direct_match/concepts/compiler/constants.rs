//! Constants, regex/glob fragments, and screening literals for the pack compiler.

/// Trie split bit for structural tag tests.
pub(super) const USED_TAG: u32 = 1 << 0;
/// Trie split bit for source text tests.
pub(super) const USED_TEXT: u32 = 1 << 1;
/// Trie split bit for operator spelling tests.
pub(super) const USED_OP: u32 = 1 << 2;
/// Trie split bit for parent kind tests.
pub(super) const USED_PARENT: u32 = 1 << 3;
/// Trie split bit for first-byte mask tests.
pub(super) const USED_FIRST_BYTE: u32 = 1 << 4;
/// Trie split bit for child kind tests.
pub(super) const USED_CHILD_KIND: u32 = 1 << 5;
/// Trie split bit for static name fact tests.
pub(super) const USED_STATIC_NAME: u32 = 1 << 6;
/// Trie split bit for qualified name fact tests.
pub(super) const USED_QUALIFIED_NAME: u32 = 1 << 7;
/// Trie split bit for binding state fact tests.
pub(super) const USED_BINDING_STATE: u32 = 1 << 8;
/// Trie split bit for binding access fact tests.
pub(super) const USED_BINDING_ACCESS: u32 = 1 << 9;
/// Trie split bit for binding kind fact tests.
pub(super) const USED_BINDING_KIND: u32 = 1 << 10;
/// Trie split bit for zero binding-reads fact tests.
pub(super) const USED_BINDING_READS_ZERO: u32 = 1 << 11;
/// Trie split bit for zero binding-value-reads fact tests.
pub(super) const USED_BINDING_VALUE_READS_ZERO: u32 = 1 << 12;
/// Trie split bit for binding target fact tests.
pub(super) const USED_BINDING_TARGET: u32 = 1 << 13;
/// Trie split bit for root fact span comparison tests.
pub(super) const USED_FACT_CMP_SPAN: u32 = 1 << 14;
/// Trie split bit for parent ascent splits.
pub(super) const USED_PARENT_ASCEND: u32 = 1 << 15;
/// Trie split bit for shadowed-binding presence tests.
pub(super) const USED_HAS_SHADOWED: u32 = 1 << 16;
/// Trie split bit for zero numeric-exactness fact tests.
pub(super) const USED_NUMERIC_EXACT_ZERO: u32 = 1 << 17;
/// Trie split bit for zero string-escaped fact tests.
pub(super) const USED_STRING_ESCAPED_ZERO: u32 = 1 << 18;
/// Trie split bit for zero expression-purity fact tests.
pub(super) const USED_EXPRESSION_PURE_ZERO: u32 = 1 << 19;
/// Trie split bit for zero flow-reachability fact tests.
pub(super) const USED_FLOW_REACHABLE_ZERO: u32 = 1 << 20;
/// Trie split bit for zero flow-implicit-return fact tests.
pub(super) const USED_FLOW_IMPLICIT_RETURN_ZERO: u32 = 1 << 21;
/// Trie split bit for negated exact source-text membership tests.
pub(super) const USED_NOT_IN_TEXT: u32 = 1 << 22;
/// Trie split bit for negated exact static-name membership tests.
pub(super) const USED_NOT_IN_STATIC_NAME: u32 = 1 << 23;
/// Trie split bit for negated exact string-decoded membership tests.
pub(super) const USED_NOT_IN_STRING_DECODED: u32 = 1 << 24;

/// Proven-fact bit indicating static name was already checked by the trie.
pub(super) const PROVEN_STATIC_NAME: u16 = 1 << 0;
/// Proven-fact bit indicating qualified name was already checked by the trie.
pub(super) const PROVEN_QUALIFIED_NAME: u16 = 1 << 1;
/// Proven-fact bit indicating binding state was already checked by the trie.
pub(super) const PROVEN_BINDING_STATE: u16 = 1 << 2;
/// Proven-fact bit indicating binding access was already checked by the trie.
pub(super) const PROVEN_BINDING_ACCESS: u16 = 1 << 3;
/// Proven-fact bit indicating binding kind was already checked by the trie.
pub(super) const PROVEN_BINDING_KIND: u16 = 1 << 4;
/// Proven-fact bit indicating zero binding reads was already checked by the trie.
pub(super) const PROVEN_BINDING_READS_ZERO: u16 = 1 << 5;
/// Proven-fact bit indicating zero binding value reads was already checked by the trie.
pub(super) const PROVEN_BINDING_VALUE_READS_ZERO: u16 = 1 << 6;
/// Proven-fact bit indicating binding target was already checked by the trie.
pub(super) const PROVEN_BINDING_TARGET: u16 = 1 << 7;
/// Proven-fact bit indicating zero numeric exactness was already checked by the trie.
pub(super) const PROVEN_NUMERIC_EXACT_ZERO: u16 = 1 << 8;
/// Proven-fact bit indicating zero string escapedness was already checked by the trie.
pub(super) const PROVEN_STRING_ESCAPED_ZERO: u16 = 1 << 9;
/// Proven-fact bit indicating zero expression purity was already checked by the trie.
pub(super) const PROVEN_EXPRESSION_PURE_ZERO: u16 = 1 << 10;
/// Proven-fact bit indicating zero flow reachability was already checked by the trie.
pub(super) const PROVEN_FLOW_REACHABLE_ZERO: u16 = 1 << 11;
/// Proven-fact bit indicating zero flow implicit return was already checked by the trie.
pub(super) const PROVEN_FLOW_IMPLICIT_RETURN_ZERO: u16 = 1 << 12;

/// Compile-time arena node budget bounding deep field-chain fusion in large rule packs.
pub(super) const MAX_TRIE_ARENA_NODES: usize = 65_536;
/// Maximum `HasByte` split nesting depth inside a dispatch trie.
pub(super) const MAX_HAS_BYTE_DEPTH: u8 = 4;
/// Minimum kind fanout above which a clause is treated as wildcard-kinded.
pub(super) const WILDCARD_KIND_THRESHOLD: usize = 32;

/// Kind-flag bit marking a kind as requiring subtree descent.
pub(super) const KF_DESCEND: u8 = 1;
/// Kind-flag bit marking a kind as active in the dispatch table.
pub(super) const KF_ACTIVE: u8 = 2;
/// Kind-flag bit marking a kind as requiring cached token lookups.
pub(super) const KF_CACHE_TOKS: u8 = 4;

/// Total number of kind bits representable in a `KindMask`.
pub(super) const KIND_MASK_BITS: usize = 1024;
/// Exclusive upper bound of standard 7-bit ASCII byte values.
pub(super) const ASCII_LIMIT: u8 = 128;
/// Bit shift converting a bit index into a 64-bit word index.
pub(super) const WORD_SHIFT: u8 = 6;
/// Bit mask extracting the bit offset within a 64-bit word.
pub(super) const WORD_MASK: u8 = 63;
/// Number of bits per `u64` mask word.
pub(super) const WORD_BITS: usize = 64;
/// Chunk size used when batching `>= 4`-byte screening literals.
pub(super) const CHUNK_SIZE: usize = 32;
/// Chunk size used when batching `2..=3`-byte short screening literals (keeps 2-byte Teddy bucket collisions low).
pub(super) const SHORT_CHUNK_SIZE: usize = 16;
/// Maximum number of required byte needles retained per shape.
pub(super) const MAX_NEEDLES: usize = 3;
/// Maximum number of literal screening groups retained per clause.
pub(super) const MAX_LITERAL_GROUPS: usize = 2;
/// Maximum number of high-fanout kinds reported in `ProgramProfile`.
pub(super) const HIGH_FANOUT_LIMIT: usize = 12;
/// Maximum number of shared-prefix fusion groups reported in `ProgramProfile`.
pub(super) const SHARED_PREFIX_LIMIT: usize = 16;
/// Initial capacity of the dispatch trie node arena.
pub(super) const ARENA_INIT_CAP: usize = 256;
/// Initial capacity of the VM instruction buffer.
pub(super) const VM_INIT_CAP: usize = 16;

/// Regex translation for the glob `**/` wildcard.
pub(super) const GLOB_STAR_STAR_SLASH: &str = "(?:.*/)?";
/// Regex translation for the glob `**` wildcard.
pub(super) const GLOB_STAR_STAR: &str = ".*";
/// Regex translation for the glob `*` wildcard.
pub(super) const GLOB_STAR: &str = "[^/]*";
/// Regex translation for the glob `?` wildcard.
pub(super) const GLOB_QMARK: &str = "[^/]";
/// Regex non-capturing group opener for glob brace alternation.
pub(super) const GLOB_GROUP_OPEN: &str = "(?:";
/// Regex alternation separator for glob brace alternation.
pub(super) const GLOB_ALT_SEP: &str = "|";
/// Regex group closer for glob brace alternation.
pub(super) const GLOB_ALT_CLOSE: &str = ")";

/// Suppression capture group name for a rule list.
pub(super) const GROUP_LIST: &str = "list";
/// Suppression capture group name for a single rule name.
pub(super) const GROUP_NAME: &str = "name";
/// Suppression capture group name for an audit marker.
pub(super) const GROUP_AUDIT: &str = "audit";
/// Suppression capture group name for same-line directives.
pub(super) const GROUP_SAME: &str = "same";
/// Suppression capture group name for next-line directives.
pub(super) const GROUP_NEXT: &str = "next";
/// Suppression capture group name for previous-line directives.
pub(super) const GROUP_PREV: &str = "prev";
/// Suppression capture group name for multi-line directives.
pub(super) const GROUP_LINES: &str = "lines";
/// Suppression capture group name for file-wide directives.
pub(super) const GROUP_FILE: &str = "file";
/// Suppression capture group name for file-any directives.
pub(super) const GROUP_FILE_ANY: &str = "file_any";
/// Suppression capture group name for block disable directives.
pub(super) const GROUP_DISABLE: &str = "disable";
/// Suppression capture group name for span disable directives.
pub(super) const GROUP_DISABLE_SPAN: &str = "disable_span";
/// Suppression capture group name for flat disable directives.
pub(super) const GROUP_DISABLE_FLAT: &str = "disable_flat";
/// Suppression capture group name for block re-enable directives.
pub(super) const GROUP_ENABLE: &str = "enable";
/// Suppression capture group name for explicit span directives.
pub(super) const GROUP_SPAN: &str = "span";

/// Single backslash byte literal used in escape screening.
pub(super) const BACKSLASH_BYTES: &[u8] = b"\\";
/// Sentinel marker representing non-ASCII screening matches.
pub(super) const NON_ASCII_MARKER: &[u8] = b"";
