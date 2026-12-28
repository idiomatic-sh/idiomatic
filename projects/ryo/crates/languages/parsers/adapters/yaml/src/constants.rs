//! Constants and bounded worker-storage retention caps for `ryo_parser_yaml`.

/// Estimated average source bytes per flat YAML AST node used to pre-size the node buffer.
pub(crate) const BYTES_PER_NODE_ESTIMATE: usize = 6_usize;

/// Minimum initial flat node capacity allocated when parsing non-empty YAML inputs.
pub(crate) const MIN_NODE_CAP: usize = 32_usize;

/// UTF-8 Byte Order Mark bytes matched at stream start and between YAML documents.
pub(crate) const BOM_BYTES: &[u8] = "\u{FEFF}".as_bytes();

/// Sentinel byte returned past end-of-input (never appears in valid UTF-8).
pub(crate) const EOF_BYTE: u8 = 0xFF_u8;

/// Maximum byte span of a YAML 1.2 implicit simple key in block context.
pub(crate) const MAX_SIMPLE_KEY_BYTES: usize = 1_024_usize;

/// Maximum flat YAML AST node slots retained on worker storage between files (~1 MiB at 16 B/node).
pub const RETAIN_NODE_CAP: usize = 65_536_usize;

/// Maximum sparse non-plain node-flag entries retained on worker storage between files.
pub const RETAIN_NODE_FLAG_CAP: usize = 256_usize;

/// Maximum dense 1-bit-per-node flag words retained on worker storage between files (8 KiB).
pub const RETAIN_NODE_FLAG_BITS_CAP: usize = RETAIN_NODE_CAP / 64_usize;

/// Maximum block-scalar metadata entries retained on worker storage between files.
pub const RETAIN_BLOCK_SCALAR_CAP: usize = 256_usize;

/// Maximum buffered scanner tokens retained on worker storage between files.
pub const RETAIN_SCAN_TOKEN_CAP: usize = 32_usize;

/// Maximum scanner stack entries (`simple_keys`, `active_simple_keys`, `indents`, `flow_states`) retained between files.
pub const RETAIN_SCAN_STACK_CAP: usize = 128_usize;

/// Maximum iterative parser frame slots retained on worker storage between files.
pub const RETAIN_PARSE_FRAME_CAP: usize = 256_usize;

/// Maximum `#` comment span slots retained on worker storage between files.
pub const RETAIN_COMMENT_CAP: usize = 256_usize;
