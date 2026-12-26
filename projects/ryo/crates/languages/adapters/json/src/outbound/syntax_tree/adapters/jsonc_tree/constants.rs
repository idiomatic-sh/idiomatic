//! Constants for the `jsonc_tree` syntax-tree adapter.

/// Initial preorder stack capacity for typical JSON document nesting depths.
pub(super) const WALK_STACK_INIT_CAP: usize = 64_usize;

/// UTF-8 Byte Order Mark stripped before parsing when present.
pub(super) const BOM: char = '\u{FEFF}';

/// Default decimal radix for JSON numeric literals.
pub(super) const JSON_DECIMAL_RADIX: i64 = 10_i64;
