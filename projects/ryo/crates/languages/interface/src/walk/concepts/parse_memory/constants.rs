//! Parse-memory multiplier contract constants.

/// Minimum synthetic sample size in bytes enforced by `check_parse_memory_multiplier`.
///
/// Every language adapter supplies a realistic ~200-300 KB source file so fixed parser
/// startup overhead cannot dominate or mask per-byte parse-memory amplification.
pub const MIN_PARSE_MEMORY_SAMPLE_BYTES: usize = 150_000_usize;

/// Synthetic render context name passed to `FactSource::render` by `check_render_capability`.
pub(crate) const RENDER_PROBE_CONTEXT: &str = "__ryo_contract_probe__";
