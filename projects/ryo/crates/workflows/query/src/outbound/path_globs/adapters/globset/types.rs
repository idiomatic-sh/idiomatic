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

/// Whether a compiled glob filter matched a candidate path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MatchOutcome {
    /// The path satisfied the filter.
    Matched,
    /// The path did not satisfy the filter.
    Rejected,
}

/// Exact literal path retained by a literal-only compiled glob set.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct LiteralPath(pub(crate) Box<str>);

/// Fixed non-wildcard path prefix bounding candidate binary-search ranges.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct PathPrefix(pub(crate) Box<str>);

/// Half-open index span inside a sorted path slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PathIndexRange {
    /// Inclusive start index.
    pub(super) start: PathCount,
    /// Exclusive end index.
    pub(super) end: PathCount,
}

/// Count of prefix ranges participating in a cost estimate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PrefixCount(pub(super) usize);

/// Count of candidate paths participating in a cost estimate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PathCount(pub(super) usize);

/// Estimated comparison operations for binary-searching prefix ranges.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct SearchCost(pub(super) usize);

/// Compiled path glob filter supporting literal binary search, prefix range narrowing, and full
/// `globset::GlobSet` matching.
#[derive(Clone, Debug)]
pub(crate) enum CompiledPathGlobs {
    /// Sorted deduplicated exact literal paths (empty list means an empty glob slice).
    Literals(Vec<LiteralPath>),
    /// General `GlobSet` with optional deduplicated non-overlapping literal prefixes.
    Patterns {
        /// Compiled `globset` matcher with `literal_separator(true)`.
        set: GlobSet,
        /// Sorted non-overlapping literal prefixes bounding candidate ranges.
        prefixes: Vec<PathPrefix>,
    },
}
