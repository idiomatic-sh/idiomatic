//! Constants for the `toml_tree` syntax-tree adapter.

/// Initial preorder stack capacity for typical TOML document nesting depths.
pub(super) const WALK_STACK_INIT_CAP: usize = 64_usize;

/// Maximum structural nesting depth accepted by `toml_parser::parser::RecursionGuard`.
pub(super) const MAX_NESTING_DEPTH: u32 = 128_u32;

/// Retained node-buffer capacity between files in worker-local storage.
pub(super) const ARENA_RETAIN_NODES: usize = 4_096_usize;

/// Retained decoded-text capacity in bytes between files in worker-local storage.
pub(super) const ARENA_RETAIN_TEXT_BYTES: usize = 65_536_usize;

/// Retained lexical-token capacity between files in worker-local storage.
pub(super) const ARENA_RETAIN_TOKENS: usize = 4_096_usize;

/// UTF-8 Byte Order Mark stripped before parsing when present.
pub(super) const BOM: char = '\u{FEFF}';

/// Default decimal radix for TOML numeric literals.
pub(super) const DECIMAL_RADIX: i64 = 10_i64;
