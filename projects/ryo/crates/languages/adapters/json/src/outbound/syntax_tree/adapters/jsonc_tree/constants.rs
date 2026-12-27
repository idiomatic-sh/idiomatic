//! Constants for the `jsonc_tree` syntax-tree adapter.

/// Initial ancestor leave-stack capacity for typical JSON document nesting depths.
pub(super) const WALK_STACK_INIT_CAP: usize = 64_usize;

/// Initial container-frame stack capacity during iterative JSON/JSONC parsing.
pub(super) const PARSE_STACK_INIT_CAP: usize = 32_usize;

/// Estimated average source bytes per flat JSON AST node used to pre-size the node buffer.
pub(super) const BYTES_PER_NODE_ESTIMATE: usize = 18_usize;

/// Minimum initial flat node capacity allocated when parsing non-empty JSON inputs.
pub(super) const MIN_NODE_CAP: usize = 16_usize;

/// Maximum flat AST node slots retained on worker storage between files (~1.5 MiB).
pub(super) const RETAIN_NODE_CAP: usize = 65_536_usize;

/// Maximum syntax-error spans retained on worker storage between files.
pub(super) const RETAIN_ERROR_CAP: usize = 64_usize;

/// Maximum scratch UTF-8 bytes retained between string decodes and RFC 6901 pointer formats.
pub(super) const SCRATCH_RETAIN_BYTES: usize = 4_096_usize;

/// Maximum pointer segment entries retained between RFC 6901 pointer resolutions.
pub(super) const SCRATCH_RETAIN_SEGMENTS: usize = 128_usize;

/// UTF-8 Byte Order Mark stripped before parsing when present.
pub(super) const BOM: char = '\u{FEFF}';

/// Default decimal radix for JSON numeric literals.
pub(super) const JSON_DECIMAL_RADIX: i64 = 10_i64;
