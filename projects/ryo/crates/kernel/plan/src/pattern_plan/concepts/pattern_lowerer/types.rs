//! Internal data types for structural clause optimization and scan-bounds validation.

use crate::pattern_plan::types::{
    MatchCondition, MatchElement, MatchValue, Navigation, Series, StructuralEdge, StructuralMatch,
    StructuralTest,
};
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
    /// Total unkeyed descendant scans inside this subtree.
    pub(super) unkeyed_descendants: Count,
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

/// Whether the finalized clause root carries positive self-selectivity (or is a lexical/file root).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RootSelectivity {
    /// Root is selectively filtered or is a narrow lexical/file root.
    Selective,
    /// Root has no positive self-selectivity.
    Unselective,
}

/// Whether a shape in a top-down traversal is reached strictly via single-fanout edges from root.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum OwnerPathKind {
    /// Reached strictly via `EdgeFanout::Single` edges from clause root (or is clause root).
    Single,
    /// Reached through at least one `EdgeFanout::Multiple` edge.
    Multiple,
}

/// Whether `check_up_then_fan_out` has crossed an upward navigation edge (`Parent | Ancestor | Nearest`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AscentState {
    /// Still descending along single-valued unselective hops from root.
    BeforeAscent,
    /// Already ascended via `Parent`, `Ancestor`, or `Nearest`.
    AfterAscent,
}

/// Iterative worklist frame for `check_up_then_fan_out`.
#[derive(Clone, Copy)]
pub(super) struct AscentWalkItem<'a> {
    /// Remaining sibling edges to inspect.
    pub(super) edges: &'a [StructuralEdge],
    /// Current ascent phase.
    pub(super) state: AscentState,
}

/// Explicit stack frame for iterative post-order `DescendantScans` analysis.
pub(super) struct ScanFrame<'a> {
    /// Current subtree node being analyzed.
    pub(super) shape: &'a StructuralMatch,
    /// Next outgoing edge index to push or merge.
    pub(super) next_edge: Count,
    /// Accumulated descendant scan count inside this subtree.
    pub(super) descendants: Count,
    /// Accumulated unkeyed descendant scan count inside this subtree.
    pub(super) unkeyed_descendants: Count,
    /// Direct outgoing unkeyed descendant edges on this node.
    pub(super) direct_unkeyed_descendants: Count,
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

/// Whether a shape is reachable from the clause root exclusively through `Seal::Exists` edges.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PathSeal {
    /// Every enclosing edge from root to this shape has `Seal::Exists`.
    ExistsOnly,
    /// At least one enclosing edge is `First`, `Last`, `Absent`, `Count`, or `MoreThan`.
    Bounded,
}

/// Whether a shape carries a regex capture group that redefines its `Text` projection.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum HasCaptureRegex {
    /// No `StructuralTest::Capture(_)` test on this shape.
    No,
    /// At least one `StructuralTest::Capture(_)` test on this shape.
    Yes,
}

/// Eligibility classification of a `SyntaxProperty` for inline `StructuralTest::Fact` promotion.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum FactPromoteClass {
    /// Multi-row collection property (expands rows; never promoted as a scalar fact test).
    Collection,
    /// Non-promotable scalar/structural property (`FlowPath`, `ExpressionKey`).
    Deferred,
    /// Scalar property eligible for inline `StructuralTest::Fact` promotion.
    Scalar,
}

/// Whether a scalar `SyntaxProperty` accepts inline regex (`Matches` / `Excludes`) tests.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ScalarFactRegex {
    /// Property produces bounded leaf text eligible for inline regex tests.
    Allowed,
    /// Property is not eligible for inline regex tests.
    Refused,
}

/// Whether a comparison operator is an ordering or equality comparison.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum OrderCmpKind {
    /// Ordering or equality comparison (`=`, `!=`, `<`, `<=`, `>`, `>=`).
    Order,
    /// Non-ordering comparison (`in`, `matches`, `starts_with`, `glob`, etc.).
    Other,
}

/// Capture slot bound directly on a `StructuralMatch`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum DirectSlot {
    /// No capture slot bound on this shape.
    None,
    /// Capture slot ordinal bound directly on this shape.
    Slot(Count),
}

/// Aggregated binding metadata for one capture slot across a clause's `StructuralMatch` tree.
#[derive(Clone, Copy)]
pub(super) struct SlotBindMeta {
    /// Total number of shapes binding this slot.
    pub(super) occurrences: Count,
    /// Whether the unique binding lies strictly on an `Exists`-only path.
    pub(super) path_seal: PathSeal,
    /// Element category of the bound shape.
    pub(super) element: MatchElement,
    /// Whether the bound shape carries `StructuralTest::Capture(_)`.
    pub(super) has_capture_regex: HasCaptureRegex,
}

/// Result of attempting to promote one `MatchCondition` into a binding-local `StructuralTest`.
pub(super) enum PromoteOutcome {
    /// Condition cannot be promoted and stays in `clause.conditions`.
    Keep(MatchCondition),
    /// Condition promoted onto `slot`'s `StructuralMatch::tests`.
    Promoted {
        /// Target capture slot ordinal.
        slot: Count,
        /// Lowered binding-local structural test ready for attachment.
        test: StructuralTest,
    },
}

/// Ownership slot for a promoted `StructuralTest` awaiting attachment onto its target shape.
pub(super) enum PendingSlotTest {
    /// Promoted test awaiting attachment onto its target `StructuralMatch`.
    Pending(StructuralTest),
    /// Already moved onto its target `StructuralMatch`.
    Attached,
}

/// Flattened `(slot, order, test)` record collected before single-pass attachment.
pub(super) struct PromotedSlotTest {
    /// Target capture slot ordinal.
    pub(super) slot: Count,
    /// Original condition ordinal preserving deterministic test order.
    pub(super) order: Count,
    /// Pending or already-attached binding-local structural test.
    pub(super) test: PendingSlotTest,
}

/// Cohesive sorted batch of promoted binding-local structural tests awaiting attachment.
pub(super) struct ReadySlotBatch {
    /// Sorted promoted tests awaiting attachment (zero extra allocations, zero silent drops).
    pub(super) items: Vec<PromotedSlotTest>,
}

/// Flat worklist item for indexing promotable slots without nested test scans.
pub(super) enum IndexWork<'a> {
    /// Inspect one structural shape and enqueue its tests and outgoing edges.
    Shape(&'a StructuralMatch, PathSeal),
    /// Inspect one structural test attached to `slot` for `StructuralTest::Capture(_)`.
    Test(Count, &'a StructuralTest),
}

/// Flat worklist item for collecting external capture slot references across a structural tree.
pub(super) enum RefWork<'a> {
    /// Inspect one structural shape and enqueue its tests and edges.
    Shape(&'a StructuralMatch),
    /// Inspect one structural test for inline `Join` references.
    Test(&'a StructuralTest),
    /// Inspect one structural edge for `EdgeKey::Equal` references and enqueue its target.
    Edge(&'a StructuralEdge),
}
