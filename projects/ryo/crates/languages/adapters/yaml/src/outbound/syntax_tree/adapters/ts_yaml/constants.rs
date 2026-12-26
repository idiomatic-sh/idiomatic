//! Constants for the `ts_yaml` syntax-tree adapter.

/// Initial cursor walk stack capacity for typical YAML document nesting.
pub(super) const WALK_STACK_INIT_CAP: usize = 64_usize;

/// UTF-8 Byte Order Mark stripped before parsing when present.
pub(super) const BOM: char = '\u{FEFF}';

/// Hexadecimal integer literal prefix in YAML 1.2.
pub(super) const HEX_PREFIX: &str = "0x";

/// Octal integer literal prefix in YAML 1.2.
pub(super) const OCT_PREFIX: &str = "0o";
