//! Constants for the flat-preorder `ts_yaml` syntax-tree adapter.

/// Hexadecimal integer literal prefix in YAML 1.2.
pub(super) const HEX_PREFIX: &str = "0x";

/// Octal integer literal prefix in YAML 1.2.
pub(super) const OCT_PREFIX: &str = "0o";

/// Maximum scratch UTF-8 bytes retained between decoded YAML scalar fact lookups.
pub(super) const FACT_SCRATCH_RETAIN_BYTES: usize = 4_096_usize;

/// Retained raw comment buffer capacity cap in worker-local `TsYamlStorage`.
pub(super) const COMMENTS_RETAIN_CAP: usize = 256_usize;

/// Retained syntax-error diagnostic buffer capacity cap in worker-local `TsYamlStorage`.
pub(super) const DIAGNOSTICS_RETAIN_CAP: usize = 64_usize;
