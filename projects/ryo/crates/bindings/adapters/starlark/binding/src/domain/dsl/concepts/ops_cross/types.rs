//! Dispatch polarity enums and preflighted left-source handles for zero-SQL cross-file verbs.

use super::super::ir_handle::types::{StarGlob, StarSelector};
use super::super::ir_ids::types::TickCount;
use ryo::query::select::MatchKeySide;

/// Phase-1 preflight byte totals for a `by = [...]` grouping key list.
#[derive(Clone, Copy)]
pub(crate) struct ByListPreflight {
    /// Backing capacity for `Vec<MatchKeySide>`.
    pub(crate) vec_backing: TickCount,
    /// Total estimated bytes (`vec_backing + key_expr_bytes`).
    pub(crate) total_bytes: TickCount,
}

/// Optional `distinct = ...` grouping column parsed before `CountSelector` materialization.
pub(crate) enum DistinctKey {
    /// No `distinct` column specified.
    Absent,
    /// Distinct key expression or property column.
    Present(MatchKeySide),
}

/// Borrowed left-hand single-file source preflighted BEFORE materializing into a canonical `Selector`.
#[derive(Clone, Copy)]
pub(crate) enum CrossLeftSource<'a> {
    /// Unmaterialized persistent single-file selector chain.
    Selector(&'a StarSelector),
    /// Shared file/directory glob scope handle.
    Glob(&'a StarGlob),
}

/// Whether `.has(...)` / `.no(...)` targets single-file branches or cross-file matching.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HasNoMode {
    /// Single-file `.has(*branches)` or directory companion `.has(*filenames)`.
    SingleOrDir,
    /// Cross-file `.has(other, on = ...)` or `.no(other, on = ...)`.
    CrossFile,
}

/// Whether `.count(...)` targets single-file branch cardinality or repo-wide `.count(pred, by = ...)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CountMode {
    /// Single-file `.count(branch, threshold)`.
    SingleBranch,
    /// Repo-wide `.count(pred, by = ..., distinct = ...)`.
    RepoBy,
}

/// Cross-file match polarity for `.has(other, on = ...)` vs `.no(other, on = ...)`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum CrossMatchKind {
    /// `.has(other, on = ...)` → `CrossSelector::matching(...)`.
    Matching,
    /// `.no(other, on = ...)` → `CrossSelector::without(...)`.
    Without,
}
