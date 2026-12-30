//! Fixed probe limits and resilience fixtures for parser contract verification.

/// Dedicated worker thread stack budget (128 KiB) proving O(1) call-stack parsing.
pub const STACK_PROBE_BYTES: usize = 128_usize * 1024_usize;

/// Shallow deep-nesting contract depth threshold (250 nested levels).
pub const SHALLOW_NESTING_DEPTH: usize = 250_usize;

/// Deep nesting contract depth threshold (1,000 nested levels).
pub const DEEP_NESTING_DEPTH: usize = 1_000_usize;

/// Built-in edge-case inputs checked for zero-panic resilience and valid UTF-8 error spans.
pub(super) const RESILIENCE_INPUTS: [&str; 5] =
    ["", "\0", "\0\0\0", "\"unclosed\0utf8\u{1F680}", "\u{FEFF}"];
