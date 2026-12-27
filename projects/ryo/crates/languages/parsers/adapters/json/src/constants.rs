//! Bounded storage retention limits and buffer-sizing constants for `ryo_parser_json`.

/// Initial explicit container-frame stack capacity allocated on fresh worker storage.
pub(crate) const PARSE_STACK_INIT_CAP: usize = 32_usize;

/// Estimated average UTF-8 source bytes per flat JSON AST node used to pre-reserve node storage.
pub(crate) const BYTES_PER_NODE_ESTIMATE: usize = 18_usize;

/// Minimum flat-node buffer capacity reserved before parsing any document.
pub(crate) const MIN_NODE_CAP: usize = 16_usize;

/// Maximum flat-node slots retained on [`crate::JsonParserStorage`] after `reset_storage` (~1 MiB).
pub const RETAIN_NODE_CAP: usize = 65_536_usize;

/// Maximum open-container stack frames retained on [`crate::JsonParserStorage`] after `reset_storage`.
pub const RETAIN_STACK_CAP: usize = 1_024_usize;
