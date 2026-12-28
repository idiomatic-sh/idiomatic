//! Constants for the `jsonc_tree` syntax-tree adapter.

/// Initial ancestor stack capacity for lazy O(N) parent-table construction.
pub(super) const PARENT_STACK_INIT_CAP: usize = 32_usize;

/// Maximum scratch UTF-8 bytes retained between string decodes and RFC 6901 pointer formats.
pub(super) const SCRATCH_RETAIN_BYTES: usize = 4_096_usize;

/// Maximum pointer segment entries retained between RFC 6901 pointer resolutions.
pub(super) const SCRATCH_RETAIN_SEGMENTS: usize = 128_usize;

/// UTF-8 Byte Order Mark stripped before parsing when present.
pub(super) const BOM: char = '\u{FEFF}';

/// Default decimal radix for JSON numeric literals.
pub(super) const JSON_DECIMAL_RADIX: i64 = 10_i64;
