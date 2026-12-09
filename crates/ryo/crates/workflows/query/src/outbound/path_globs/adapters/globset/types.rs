//! Compiled filter representations for the `globset` path-globs adapter.

use globset::GlobSet;

/// Whether an empty glob set matches every path (include lists) or no path (exclude lists).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum EmptyMatchPolicy {
    /// An empty filter matches every path.
    MatchAll,
    /// An empty filter matches no path.
    MatchNone,
}

/// Compiled path glob filter supporting literal binary search, prefix range narrowing, and full
/// `globset::GlobSet` matching.
#[derive(Clone, Debug)]
pub(crate) enum CompiledPathGlobs {
    /// Sorted deduplicated exact literal paths (empty list means an empty glob slice).
    Literals(Vec<Box<str>>),
    /// General `GlobSet` with optional deduplicated non-overlapping literal prefixes.
    Patterns {
        /// Compiled `globset` matcher with `literal_separator(true)`.
        set: GlobSet,
        /// Sorted non-overlapping literal prefixes bounding candidate ranges.
        prefixes: Vec<Box<str>>,
    },
}
