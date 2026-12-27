//! Capacity caps, token flag masks, and lexical constants for the standalone Haskell parser.

/// UTF-8 BOM byte sequence (`\u{feff}`).
pub const HASKELL_BOM: [u8; 3] = [0xef_u8, 0xbb_u8, 0xbf_u8];

/// Token flag bit: token begins a new source line (first non-trivia token on its line).
pub const TOK_LINE_START: u8 = 1_u8 << 0_u32;

/// Token flag bit: zero whitespace or comments separated this token from the previous token.
pub const TOK_NO_SPACE_BEFORE: u8 = 1_u8 << 1_u32;

/// Token flag bit: string or character literal contains at least one backslash escape.
pub const TOK_HAS_ESCAPE: u8 = 1_u8 << 2_u32;

/// Retained flat preorder node capacity cap in worker-local [`crate::HaskellParserStorage`].
pub const NODES_RETAIN_CAP: usize = 2_048_usize;

/// Retained token buffer capacity cap in worker-local [`crate::HaskellParserStorage`].
pub const TOKENS_RETAIN_CAP: usize = 2_048_usize;

/// Retained comment/haddock/pragma/CPP span buffer capacity cap in worker storage.
pub const COMMENTS_RETAIN_CAP: usize = 256_usize;

/// Retained draft AST capacity cap in worker-local [`crate::HaskellParserStorage`].
pub const DRAFT_RETAIN_CAP: usize = 512_usize;

/// Retained parser continuation-frame and flattener-stack capacity cap in worker storage.
pub const FRAMES_RETAIN_CAP: usize = 256_usize;

/// Retained parser layout-stack capacity cap in worker storage.
pub const LAYOUT_RETAIN_CAP: usize = 64_usize;

/// Initial capacity reserved for the explicit iterative parser continuation stack.
pub(crate) const PARSE_STACK_INIT_CAP: usize = 64_usize;

/// Initial minimum flat node buffer capacity allocated for fresh storage.
pub(crate) const MIN_NODE_CAP: usize = 64_usize;

/// Maximum total element capacity retained across all buffers after `reset_storage()`.
pub const MAX_RETAINED_CAPACITY: usize = NODES_RETAIN_CAP
    + FRAMES_RETAIN_CAP
    + TOKENS_RETAIN_CAP
    + COMMENTS_RETAIN_CAP
    + TOKENS_RETAIN_CAP
    + DRAFT_RETAIN_CAP
    + FRAMES_RETAIN_CAP
    + LAYOUT_RETAIN_CAP
    + FRAMES_RETAIN_CAP
    + FRAMES_RETAIN_CAP
    + FRAMES_RETAIN_CAP;
