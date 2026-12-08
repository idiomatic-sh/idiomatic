//! Stable identity of a source operator or internal base relation.

/// Stable identity of a source operator or internal base relation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum OperatorName {
    /// Query spelling lowered to a select.
    Join,
    /// `antijoin`.
    Antijoin,
    /// `as-of`.
    AsOf,
    /// `axis`.
    Axis,
    /// `base`.
    Base,
    /// `capture`.
    Capture,
    /// `closure`.
    Closure,
    /// `cycles`.
    Cycles,
    /// `difference`.
    Difference,
    /// `extend`.
    Extend,
    /// `fits-rendered`.
    FitsRendered,
    /// `follow`.
    Follow,
    /// `group-count`.
    GroupCount,
    /// `group-digest`.
    GroupDigest,
    /// `group-max`.
    GroupMax,
    /// `group-min`.
    GroupMin,
    /// `group-ordinal`.
    GroupOrdinal,
    /// `intersection`.
    Intersection,
    /// `order`.
    Order,
    /// `ordered-dfs`.
    OrderedDfs,
    /// `ordered-match`.
    OrderedMatch,
    /// `prefixes`.
    Prefixes,
    /// `project`.
    Project,
    /// `rank`.
    Rank,
    /// `render-syntax`.
    RenderSyntax,
    /// `replace`.
    Replace,
    /// `rows`.
    Rows,
    /// `select`.
    Select,
    /// `source-matches`.
    SourceMatches,
    /// `span-between`.
    SpanBetween,
    /// `span-bounds`.
    SpanBounds,
    /// `subtree-class`.
    SubtreeClass,
    /// `union`.
    Union,
    /// `words`.
    Words,
    /// `worklist`.
    Worklist,
}
