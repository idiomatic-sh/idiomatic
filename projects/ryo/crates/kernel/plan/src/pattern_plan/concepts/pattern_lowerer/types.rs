//! Internal data types for structural clause optimization and scan-bounds validation.

use crate::pattern_plan::types::{MatchValue, Navigation, Series, StructuralMatch};
use rustc_hash::FxHashSet;
use ryo_relations::description::types::FieldCode;
use ryo_relations::table::types::Count;

/// Closed result of resolving the grammar's `op` field navigation once per clause.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum OpFieldNav {
    /// Vocabulary does not declare an `op` field.
    Absent,
    /// Vocabulary declares `op` at this navigation axis.
    Field(Navigation),
}

/// Borrowed UTF-8 lookup key avoiding bare `&str` keys in hash maps and sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct WordKey<'a>(pub(super) &'a str);

/// Whether a scalar expression reads `MatchProperty::FieldIndex` from a target slot.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TargetFieldIndexUse {
    /// Expression reads `FieldIndex` from a slot bound inside `target`.
    Reads,
    /// Expression does not read `FieldIndex` from `target`.
    Unused,
}

/// Whether a scalar property can index a sibling equality key without collection semantics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum KeyIndexability {
    /// Eligible for exact scalar sibling key equality.
    Indexable,
    /// Not indexable as a sibling key.
    Unsupported,
}

/// Whether a syntax property produces bounded leaf strings eligible for regex predicates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FactRegexEligibility {
    /// Bounded leaf string fact eligible for `matches` / `excludes`.
    Allowed,
    /// Non-string, closed-enum, or unbounded fact refused for regex predicates.
    Refused,
}

/// Unified worklist item for collecting capture slots across `MatchValue` and `Series`.
pub(super) enum SlotWalkItem<'a> {
    /// Scalar expression node.
    Value(&'a MatchValue),
    /// Window series node.
    Series(&'a Series),
}

/// Upper bound on rows emitted by a lowered structural subtree for one matched owner element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RowCardinality {
    /// Produces at most one binding row per matched element.
    AtMostOne,
    /// May produce multiple binding rows per matched element.
    Unbounded,
}

/// Completed per-subtree descendant and sibling scan rollup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ScanRollup {
    /// Total descendant scans inside this subtree.
    pub(super) descendants: Count,
    /// Total `After` / `Before` range-sibling scans inside this subtree.
    pub(super) range_siblings: Count,
    /// Upper bound on rows emitted for a single matched element.
    pub(super) cardinality: RowCardinality,
    /// Count of capture slots bound at or beneath this subtree.
    pub(super) has_capture: Count,
}

/// Whether navigating one structural edge can visit multiple candidates under one owner element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum EdgeFanout {
    /// Visits at most one candidate per owner element.
    Single,
    /// May visit multiple candidates per owner element.
    Multiple,
}

/// Explicit stack frame for iterative post-order `DescendantScans` analysis.
pub(super) struct ScanFrame<'a> {
    /// Current subtree node being analyzed.
    pub(super) shape: &'a StructuralMatch,
    /// Next outgoing edge index to push or merge.
    pub(super) next_edge: Count,
    /// Accumulated descendant scan count inside this subtree.
    pub(super) descendants: Count,
    /// Accumulated `After`/`Before` range-sibling scan count inside this subtree.
    pub(super) range_siblings: Count,
    /// Direct multi-row sibling edge count under this node.
    pub(super) direct_multi_row_siblings: Count,
    /// Unbounded exporting axes under this node.
    pub(super) unbounded_exporting_axes: Count,
    /// Single-valued exporting fields already seen under this node.
    pub(super) streaming_field_set: FxHashSet<FieldCode>,
    /// Upper bound on rows emitted for one matched element at this node.
    pub(super) cardinality: RowCardinality,
    /// Capture count bound at or beneath this node.
    pub(super) has_capture: Count,
}
