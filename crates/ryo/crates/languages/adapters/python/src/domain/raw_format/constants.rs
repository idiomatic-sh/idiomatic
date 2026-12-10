//! Stable partial-input cause owned by this format concept.
/// Missing raw source knowledge must remain observable through partial relation reads.
pub(crate) const INCOMPLETE: &str =
    "raw-format parsing needs complete logical string-token spellings";

/// Why brace-format rows are partial.
pub(crate) const BRACE_INCOMPLETE: &str =
    "brace-format parsing needs complete decoded string inputs";
