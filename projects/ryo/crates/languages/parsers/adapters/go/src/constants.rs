//! Lexical, capacity, and retention constants for the standalone pure-Rust Go 1.24 parser.

/// UTF-8 byte order mark skipped at the start of a Go source file.
pub const GO_BOM: char = '\u{feff}';

/// Estimated source bytes per Go AST node for upfront arena reservation.
pub(crate) const BYTES_PER_NODE_ESTIMATE: usize = 8_usize;

/// Estimated source bytes per Go lexical token for upfront token reservation.
pub(crate) const BYTES_PER_TOKEN_ESTIMATE: usize = 5_usize;

/// Minimum initial node buffer reservation for small Go files.
pub(crate) const MIN_NODE_CAP: usize = 32_usize;

/// Minimum initial token buffer reservation for small Go files.
pub(crate) const MIN_TOKEN_CAP: usize = 32_usize;

/// Initial explicit parser continuation stack capacity.
pub(crate) const PARSE_STACK_INIT_CAP: usize = 64_usize;

/// Initial explicit parser value stack capacity.
pub(crate) const VALUE_STACK_INIT_CAP: usize = 32_usize;

/// Initial explicit flattener stack capacity.
pub(crate) const FLATTEN_STACK_INIT_CAP: usize = 64_usize;

/// Retained flat-node, parent-index, and operator-tag buffer capacity cap in [`crate::GoParserStorage`].
pub const NODES_RETAIN_CAP: usize = 4_096_usize;

/// Retained pre-lexed token and delimiter-pair buffer capacity cap in [`crate::GoParserStorage`].
pub const TOKENS_RETAIN_CAP: usize = 4_096_usize;

/// Retained draft AST buffer capacity cap in [`crate::GoParserStorage`].
pub const DRAFT_RETAIN_CAP: usize = 4_096_usize;

/// Retained explicit stack buffer capacity cap in [`crate::GoParserStorage`].
pub const FRAMES_RETAIN_CAP: usize = 256_usize;

/// Maximum total retained element capacity reported by `GoParserStorage::retained_capacity` after reset.
pub const MAX_RETAINED_CAPACITY: usize = NODES_RETAIN_CAP * 3_usize
    + TOKENS_RETAIN_CAP * 2_usize
    + DRAFT_RETAIN_CAP
    + FRAMES_RETAIN_CAP * 4_usize;

/// Bit flag on [`crate::GoLexToken::flags`] indicating an interpreted string contains backslash escapes.
pub(crate) const STR_FLAG_ESCAPED: u8 = 1_u8;
