//! Constants for the flat-preorder `ts_yaml` syntax-tree adapter.

/// Initial ancestor leave-stack capacity for typical YAML document nesting.
pub(super) const WALK_STACK_INIT_CAP: usize = 64_usize;

/// Initial explicit worklist capacity during iterative AST lowering.
pub(super) const LOWER_STACK_INIT_CAP: usize = 64_usize;

/// Estimated average source bytes per flat YAML AST node used to pre-size the node buffer.
pub(super) const BYTES_PER_NODE_ESTIMATE: usize = 12_usize;

/// Minimum initial flat node capacity allocated when parsing non-empty YAML inputs.
pub(super) const MIN_NODE_CAP: usize = 32_usize;

/// UTF-8 Byte Order Mark stripped before parsing when present.
pub(super) const BOM: char = '\u{FEFF}';

/// Hexadecimal integer literal prefix in YAML 1.2.
pub(super) const HEX_PREFIX: &str = "0x";

/// Octal integer literal prefix in YAML 1.2.
pub(super) const OCT_PREFIX: &str = "0o";

/// Maximum scratch UTF-8 bytes retained between decoded YAML scalar fact lookups.
pub(super) const FACT_SCRATCH_RETAIN_BYTES: usize = 4_096_usize;

/// Maximum `oxc_yaml_parser::Allocator` heap capacity retained on worker storage between files (1 MiB).
pub(super) const ALLOCATOR_RETAIN_BYTES: usize = 1_024_usize * 1_024_usize;

/// Maximum flat YAML AST node slots retained on worker storage between files (~1 MiB at 16 B/node).
pub(super) const RETAIN_NODE_CAP: usize = 65_536_usize;

/// Maximum block-scalar metadata entries retained on worker storage between files.
pub(super) const RETAIN_BLOCK_SCALAR_CAP: usize = 256_usize;

/// Retained comment span and raw comment buffer capacity cap in worker-local `TsYamlStorage`.
pub(super) const COMMENTS_RETAIN_CAP: usize = 256_usize;

/// Retained syntax-error diagnostic buffer capacity cap in worker-local `TsYamlStorage`.
pub(super) const DIAGNOSTICS_RETAIN_CAP: usize = 64_usize;
