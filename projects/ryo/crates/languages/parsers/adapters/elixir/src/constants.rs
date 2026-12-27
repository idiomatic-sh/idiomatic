//! Lexical, capacity, and bounded retention constants for the standalone pure-Rust Elixir parser.

/// UTF-8 byte order mark skipped at the start of an Elixir source file.
pub const ELIXIR_BOM: char = '\u{feff}';

/// Token flag bit: preceded by horizontal whitespace or comment on the same line.
pub const TOK_FLAG_PRECEDED_BY_SPACE: u8 = 1_u8 << 0_u8;
/// Token flag bit: preceded by at least one newline (`\n`).
pub const TOK_FLAG_PRECEDED_BY_NEWLINE: u8 = 1_u8 << 1_u8;
/// Token flag bit: immediately followed by whitespace, comment, or EOF.
pub const TOK_FLAG_FOLLOWED_BY_SPACE: u8 = 1_u8 << 2_u8;
/// Token flag bit: closing quote immediately followed by `:` + whitespace (quoted keyword).
pub const TOK_FLAG_KEYWORD_SUFFIX: u8 = 1_u8 << 3_u8;
/// Token flag bit: delimiter is a triple-quoted heredoc (`"""` or `'''`).
pub const TOK_FLAG_HEREDOC: u8 = 1_u8 << 4_u8;
/// Token flag bit: single-quoted delimiter (`'` or `'''`) vs double-quoted (`"` or `"""`).
pub const TOK_FLAG_SINGLE_QUOTE: u8 = 1_u8 << 5_u8;

/// Estimated source bytes per Elixir AST node for upfront draft arena reservation.
pub(crate) const BYTES_PER_NODE_ESTIMATE: usize = 8_usize;
/// Estimated source bytes per Elixir lexical token for upfront token buffer reservation.
pub(crate) const BYTES_PER_TOKEN_ESTIMATE: usize = 4_usize;
/// Minimum initial draft arena capacity for non-empty Elixir files.
pub(crate) const MIN_NODE_CAP: usize = 64_usize;
/// Minimum initial lexical token buffer capacity for non-empty Elixir files.
pub(crate) const MIN_TOKEN_CAP: usize = 32_usize;

/// Retained flat preorder node and operator-tag buffer capacity cap in [`crate::ElixirParserStorage`].
pub const NODES_RETAIN_CAP: usize = 2_048_usize;
/// Retained pre-lexed token and delimiter-pair buffer capacity cap in [`crate::ElixirParserStorage`].
pub const TOKENS_RETAIN_CAP: usize = 2_048_usize;
/// Retained draft node buffer capacity cap in [`crate::ElixirParserStorage`].
pub const DRAFT_RETAIN_CAP: usize = 512_usize;
/// Retained `#` comment span buffer capacity cap in [`crate::ElixirParserStorage`].
pub const COMMENTS_RETAIN_CAP: usize = 256_usize;
/// Retained explicit stack buffer capacity cap in [`crate::ElixirParserStorage`].
pub const FRAMES_RETAIN_CAP: usize = 256_usize;

/// Maximum total retained element capacity reported by `ElixirParserStorage::retained_capacity` after reset.
pub const MAX_RETAINED_CAPACITY: usize = NODES_RETAIN_CAP * 2_usize
    + TOKENS_RETAIN_CAP * 2_usize
    + DRAFT_RETAIN_CAP
    + COMMENTS_RETAIN_CAP
    + FRAMES_RETAIN_CAP * 6_usize;
