//! Nominal helper structs for streaming `GlobScope` construction and power-of-two `Vec` capacity preflight.

use super::super::ir_call::types::WalkEnter;
use super::super::ir_handle::types::DirFilterCompat;
use super::super::ir_ids::types::TickCount;
use ryo::query::select::GlobScope;

/// Element count tracked for one `GlobScope` backing vector to price power-of-two capacity growth.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GlobVecLen(pub(crate) usize);

/// Streaming accumulator applying `glob(...)` options directly onto `GlobScope` without intermediate copies.
#[derive(Debug)]
pub(crate) struct GlobBuildState {
    /// Canonical `GlobScope` being populated in place.
    pub(crate) scope: GlobScope,
    /// Cumulative owned string and backing-vector byte footprint charged into `scope`.
    pub(crate) used_bytes: TickCount,
    /// Whether directory companion `.has`/`.no` checks remain compatible with the applied filters.
    pub(crate) dir_compat: DirFilterCompat,
    /// Entries pushed onto `GlobScope` exclude globs.
    pub(crate) exclude_count: GlobVecLen,
    /// Entries pushed onto `GlobScope` module globs.
    pub(crate) module_count: GlobVecLen,
    /// Entries pushed onto `GlobScope` positive path regexes.
    pub(crate) path_match_count: GlobVecLen,
    /// Entries pushed onto `GlobScope` excluded path regexes.
    pub(crate) path_exclude_count: GlobVecLen,
    /// Entries pushed onto `GlobScope` path prefixes.
    pub(crate) path_prefix_count: GlobVecLen,
    /// Entries pushed onto `GlobScope` path suffixes.
    pub(crate) path_suffix_count: GlobVecLen,
}

/// Pure zero-allocation preflight state accumulating counts and bytes across ALL `glob(...)` options before SDK mutation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GlobPreflightState {
    /// Cumulative owned string and backing-vector byte footprint across all preflighted options.
    pub(crate) used_bytes: TickCount,
    /// Entries projected for `GlobScope` exclude globs.
    pub(crate) exclude_count: GlobVecLen,
    /// Entries projected for `GlobScope` module globs.
    pub(crate) module_count: GlobVecLen,
    /// Entries projected for `GlobScope` positive path regexes.
    pub(crate) path_match_count: GlobVecLen,
    /// Entries projected for `GlobScope` excluded path regexes (shared by `path_excludes` and `path_matches = [not_(...)]`).
    pub(crate) path_exclude_count: GlobVecLen,
    /// Entries projected for `GlobScope` path prefixes.
    pub(crate) path_prefix_count: GlobVecLen,
    /// Entries projected for `GlobScope` path suffixes.
    pub(crate) path_suffix_count: GlobVecLen,
}

/// Zero-allocation preflight summary for one `path_matches` argument before pushing into `GlobScope`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PathRegexPreflight {
    /// Positive path regexes that will be pushed.
    pub(crate) match_count: GlobVecLen,
    /// Negative path regexes that will be pushed.
    pub(crate) exclude_count: GlobVecLen,
    /// Total owned string bytes (plus per-string header overhead) across all entries.
    pub(crate) string_bytes: TickCount,
}

/// Single-node step outcome during zero-allocation `path_matches` preflight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PathRegexPreflightStep {
    /// Updated cumulative preflight counts and string bytes.
    pub(crate) pre: PathRegexPreflight,
    /// Whether the visited node opens a non-empty list traversal frame.
    pub(crate) enter: WalkEnter,
}

/// Zero-allocation preflight summary for one string-or-list glob option before pushing into `GlobScope`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GlobStrPreflight {
    /// Count of strings that will be pushed onto the target `GlobScope` vector.
    pub(crate) added_count: GlobVecLen,
    /// Projected cumulative `used_bytes` including exact `Vec` power-of-two capacity delta and string bytes.
    pub(crate) next_used: TickCount,
}

/// Outcome of streaming one `path_matches` node directly onto [`GlobBuildState`].
pub(crate) struct PathRegexStep {
    /// Updated streaming `GlobScope` state.
    pub(crate) state: GlobBuildState,
    /// Whether the visited node opens a non-empty list traversal frame.
    pub(crate) enter: WalkEnter,
}
