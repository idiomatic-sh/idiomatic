//! Public and internal data types for structural pattern lowering and static profiling.

use crate::pattern_lower::types::RuleDefs;
use crate::pattern_plan::concepts::expanded_shape::schema::{ExpandedEdge, ExpandedPattern};
use crate::pattern_plan::types::{
    EdgePath, MatchValue, Navigation, Seal, Series, StructuralEdge, StructuralMatch,
};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_relations::description::types::{FieldCode, KindBits, KindVocabulary};
use ryo_ryoql::pattern::types::{
    ConstDefinition, EdgeKeySpec, ElementClass, PatternEdge, WrittenPattern, WrittenValue,
};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use std::collections::BTreeMap;
use std::ops::ControlFlow;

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

/// Whether a `MatchProperty` is supported by inline correlated join evaluation.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum JoinPropertySupport {
    /// Supported directly by `CompiledJoinTest`.
    Supported,
    /// File-level or collection/path property unsupported in join tests.
    Unsupported,
}

/// Shared compile-time context for lowering binding-local properties.
pub(super) struct PropertyEnv<'a> {
    /// Vocabulary supplying kind and operator spellings.
    pub(super) vocabulary: &'a KindVocabulary,
    /// Boundary between grammar nodes and lexical tokens.
    pub(super) node_count: Count,
    /// Declared `const` string-set aliases in this rule.
    pub(super) consts: &'a [ConstDefinition],
    /// Allocated dense capture slots for resolving outer join targets.
    pub(super) names: &'a [WordText],
    /// Self-match alias map (`alias -> canonical`).
    pub(super) aliases: &'a BTreeMap<WordText, WordText>,
    /// Currently visible enclosing and earlier positive sibling capture names.
    pub(super) visible: &'a FxHashSet<WordText>,
}

/// Whether a shape targets only lexical tokens (disallowing node-only `op` predicates).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ShapeTokenKind {
    /// Shape matches only lexical tokens.
    TokenOnly,
    /// Shape may match grammar nodes or lines/files.
    NonToken,
}

/// Text call taking one expression argument and one string literal argument.
#[derive(Clone, Copy)]
pub(super) enum TextArgKind {
    /// Lower `strip_prefix(expr, literal)`.
    StripPrefix,
    /// Lower `strip_suffix(expr, literal)`.
    StripSuffix,
    /// Lower `count_matches(expr, pattern)`.
    CountMatches,
    /// Lower `distinct_matches(expr, pattern)`.
    DistinctMatches,
}

/// Outcome of attempting to lower a leaf `WrittenValue` directly without compound traversal.
pub(super) enum LeafScalarOutcome {
    /// Compound expression requiring worklist traversal.
    Compound,
    /// Leaf expression lowered directly.
    Leaf(MatchValue),
}

/// Whether a scalar expression contains any window or file-stream aggregate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum WindowPresence {
    /// Pure row-local expression.
    Absent,
    /// Contains a window or file-stream aggregate.
    Present,
}

/// Arithmetic binary operator lowered from `WrittenValue::Add` / `Subtract`.
#[derive(Clone, Copy)]
pub(super) enum BinaryArith {
    /// Numeric addition.
    Add,
    /// Numeric subtraction.
    Subtract,
}

/// File-stream scalar call variant.
#[derive(Clone, Copy)]
pub(super) enum StreamCallKind {
    /// Lower `first_in_file(expr)`.
    First,
    /// Lower `prev_in_file(expr)`.
    Prev,
    /// Lower `prior_count_in_file(expr)`.
    PriorCount,
    /// Lower `count_in_file(expr)`.
    Count,
}

/// Unary text transformation call variant.
#[derive(Clone, Copy)]
pub(super) enum TextUnaryKind {
    /// Lower `len(expr)`.
    CharLen,
    /// Lower `lower(expr)`.
    Lower,
    /// Lower `natural_key(expr)`.
    NaturalKey,
}

/// Worklist instruction for iterative scalar lowering.
#[derive(Clone, Copy)]
pub(super) enum ScalarTask<'a> {
    /// Lower one `WrittenValue` node and push its result onto the value stack.
    Eval(&'a WrittenValue),
    /// Validate that the top-of-stack tuple item is a scalar text or number.
    CheckTupleItem,
    /// Pop `count` validated tuple items and build `MatchValue::Tuple`.
    FinishTuple(Count),
    /// Validate that the top-of-stack `concat` argument has `ScalarDomain::Text`.
    CheckTextArg,
    /// Pop `count` validated text arguments and left-fold `MatchValue::Concat`.
    FinishConcat(Count),
    /// Pop two numeric operands and build `Add` or `Subtract`.
    FinishBinary(BinaryArith),
    /// Pop one stream-eligible operand and wrap in a file-stream aggregate.
    FinishStream(StreamCallKind),
    /// Pop one text operand and wrap in `CharLen`, `Lower`, or `NaturalKey`.
    FinishTextUnary(TextUnaryKind),
    /// Pop one text operand and wrap with a literal byte argument.
    FinishTextWithArg(TextArgKind, &'a WordText),
}

/// Lowered scalar expression paired with its bottom-up `WindowPresence`.
pub(super) struct BoundScalarWithWindow {
    /// Bound scalar expression.
    pub(super) value: MatchValue,
    /// Whether any window or file-stream aggregate appears inside `value`.
    pub(super) presence: WindowPresence,
}

/// Worklist instruction for iterative window `Series` lowering.
pub(super) enum SeriesTask<'a> {
    /// Lower one series expression node.
    Eval(&'a WrittenValue),
    /// Pop two numeric series and construct `Series::Difference`.
    FinishDifference,
    /// Pop two numeric series and construct `Series::PriorMax`.
    FinishPriorMax,
}

/// Whether a resolved kind set represents an unconstrained wildcard for its class.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum KindWildcard {
    /// Explicit restricted set.
    Explicit,
    /// Unconstrained wildcard (`_`).
    Wildcard,
}

/// Sorted, deduplicated vocabulary kind codes for an `ExpandedHead`.
pub(super) struct ResolvedKindSet {
    /// Concrete vocabulary codes.
    pub(super) kinds: Vec<KindBits>,
    /// Whether the head was an unrestricted wildcard for its class.
    pub(super) wildcard: KindWildcard,
}

/// Compatibility of two element classes when merging `contains_self` self-match.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ClassMerge {
    /// The two classes can never match the same syntax element.
    Incompatible,
    /// Compatible; narrowed to the more specific element class.
    Merged(ElementClass),
}

/// Outcome of intersecting `parent` and `target` for a `contains_self` self-match branch.
pub(super) enum SelfMergeOutcome {
    /// Static classes or kinds are disjoint; self-match branch is unsatisfiable.
    Disjoint,
    /// Intersected self-match shape.
    Merged(ExpandedPattern),
}

/// Explicit stack frame for iterative DNF expansion of `WrittenPattern` trees.
pub(super) enum ExpandFrame<'a> {
    /// Collecting expanded alternatives of a `@pattern` reference before attaching `tree`'s locals.
    RefBranches {
        /// Pattern node referencing `@ref_name`.
        tree: &'a WrittenPattern,
        /// Referenced pattern definition name currently active for cycle detection.
        ref_name: &'a WordText,
        /// Remaining unexpanded definition branches (stored in reverse pop order).
        remaining_branches: Vec<&'a WrittenPattern>,
        /// Expanded base shapes accumulated from completed definition branches.
        collected: Vec<ExpandedPattern>,
    },
    /// Expanding edge groups (`edges` and `edge_alternatives`) on `tree`.
    EdgeGroups {
        /// Pattern node whose edge groups are being expanded.
        tree: &'a WrittenPattern,
        /// Shared base shapes for remaining edge alternatives (empty when no alternatives remain).
        bases: Vec<ExpandedPattern>,
        /// Index of the current edge group (`0` = `tree.edges`, `1..` = `tree.edge_alternatives`).
        group_idx: Count,
        /// Next edge index within the active edge group.
        edge_idx: Count,
        /// Partially expanded shapes accumulated across edges in the active group.
        acc: Vec<ExpandedPattern>,
        /// Completed shapes accumulated across finished edge groups.
        out: Vec<ExpandedPattern>,
        /// Active edge awaiting expansion of its `edge.target` subtree.
        pending_edge: ControlFlow<&'a PatternEdge>,
    },
}

/// Co-mutated active-reference set and frame stack for iterative pattern expansion.
pub(super) struct ExpandState<'a, 'b> {
    /// Currently active `@pattern` names for cycle detection.
    pub(super) active: &'b mut FxHashSet<WordText>,
    /// Explicit expansion stack.
    pub(super) stack: Vec<ExpandFrame<'a>>,
}

/// Step outcome for one iteration of the pattern expansion stack machine.
pub(super) enum ExpandAction<'a> {
    /// Start expanding another nested `WrittenPattern`.
    Start(&'a WrittenPattern),
    /// Deliver completed expanded shapes to the parent frame (or return if stack is empty).
    Completed(Vec<ExpandedPattern>),
    /// Advance the active `EdgeGroups` frame on top of the stack.
    Advance,
}

/// Whether an edge rolls back binding visibility after resolving its target.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ScopedEdge {
    /// Bindings inside this edge remain visible to subsequent sibling edges.
    Unscoped,
    /// Bindings inside this edge are rolled back on exit.
    Scoped,
}

/// Resolved edge metadata waiting for its target `StructuralMatch` to finish lowering.
pub(super) struct PendingEdgeMeta<'a> {
    /// Resolved navigation axis.
    pub(super) navigation: Navigation,
    /// Resolved quantifier seal.
    pub(super) seal: Seal,
    /// Resolved wrapper or stop-kind path.
    pub(super) through: EdgePath,
    /// Surface key specification.
    pub(super) key: &'a EdgeKeySpec,
    /// Whether this edge scopes visibility (`Absent` / `Count` / `MoreThan`).
    pub(super) scoped: ScopedEdge,
    /// Visibility undo-log mark captured before entering this edge's target.
    pub(super) visible_mark: Count,
}

/// Resolution state for one concrete expanded clause.
pub(super) struct Resolution<'a> {
    /// Original parsed shared declarations.
    pub(super) defs: RuleDefs<'a>,
    /// Provider supplying all numeric coordinates.
    pub(super) vocabulary: &'a KindVocabulary,
    /// Beginning of the token range.
    pub(super) node_count: Count,
    /// Captures read by the terminal or correlated inline joins.
    pub(super) names: Vec<WordText>,
    /// Pre-indexed slot lookup for user-declared capture names in `names`.
    pub(super) name_index: FxHashMap<WordText, Count>,
    /// Self-match alias map (`alias -> canonical`).
    pub(super) aliases: &'a BTreeMap<WordText, WordText>,
    /// Captured variables borrowed from the expanded clause tree.
    pub(super) bound: FxHashSet<&'a WordText>,
    /// Enclosing and earlier positive sibling captures currently visible to nested inline joins.
    pub(super) visible: FxHashSet<WordText>,
    /// Undo log of names inserted into `visible` for zero-clone scoped rollback.
    pub(super) visible_undo: Vec<&'a WordText>,
}

/// Closed outcome of inserting a capture name into the visible join-target set.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum VisibleInsert {
    /// Name was newly inserted and must be recorded on the undo trail.
    Inserted,
    /// Name was already present.
    AlreadyPresent,
}

/// Whether a wildcard spelling (`_`) appeared while resolving kind words.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum WildcardPresence {
    /// No wildcard encountered.
    Absent,
    /// Wildcard encountered; expand full class range after word validation.
    Present,
}

/// Optional pending child edge waiting on the child frame immediately above.
pub(super) enum PendingEdgeSlot<'a> {
    /// No child edge currently active.
    Empty,
    /// Child edge waiting for its lowered `StructuralMatch`.
    Waiting(PendingEdgeMeta<'a>),
}

/// Active stack frame for iterative shape lowering (zero call-stack recursion).
pub(super) struct ResolveFrame<'a> {
    /// Partially built `StructuralMatch` for this expanded pattern node.
    pub(super) shape: StructuralMatch,
    /// Source expanded edges remaining to lower for `shape`.
    pub(super) edges: &'a [ExpandedEdge],
    /// Index of the next edge in `edges` to lower.
    pub(super) next_edge: Count,
    /// Pending resolved metadata for the child edge currently on top of the stack.
    pub(super) pending: PendingEdgeSlot<'a>,
}

/// Next step returned when inspecting the top `ResolveFrame`.
pub(super) enum NextResolveChild<'a> {
    /// Descend into the next unvisited edge target.
    Descend(&'a ExpandedPattern),
    /// All edges of the top frame are lowered; pop and finalize it.
    FinishFrame,
}

/// Co-mutated scope and parent shape for finalizing one resolved child edge.
pub(super) struct FinishEdgeCtx<'a, 'b> {
    /// Active clause resolution scope.
    pub(super) scope: &'b mut Resolution<'a>,
    /// Parent shape receiving the finalized edge.
    pub(super) parent: &'b mut StructuralMatch,
}

/// Co-mutated slot-name table and shape receiving a key-only capture slot.
pub(super) struct KeySlotTarget<'a> {
    /// Dense capture slot table.
    pub(super) names: &'a mut Vec<WordText>,
    /// Target shape receiving a synthetic `KeyOnly` capture slot when `Local`.
    pub(super) shape: &'a mut StructuralMatch,
}

/// Worklist item for flat iterative traversal of a `StructuralMatch` tree during EXPLAIN profiling.
pub(super) enum ProfileWork<'a> {
    /// Count shape-level regex tests and schedule outgoing edges.
    Shape(&'a StructuralMatch),
    /// Count edge-level metrics and schedule the edge target.
    Edge(&'a StructuralEdge),
}

/// Condition-level semantic/flow/window/regex counters for one `MatchCondition`.
pub(super) struct ConditionProfile {
    /// Whether the condition reads semantic, binding, scope, or qualified facts.
    pub(super) semantic: Count,
    /// Whether the condition reads control-flow facts or path reachability.
    pub(super) flow: Count,
    /// Whether the condition reads a window aggregate.
    pub(super) window: Count,
    /// Whether the condition compares via regex.
    pub(super) regex: Count,
}

/// Cost category of a `SyntaxProperty` fact read for EXPLAIN profiling.
pub(super) enum FactProfileKind {
    /// Control-flow property or path reachability.
    Flow,
    /// Semantic, binding, scope, or qualified-name property.
    Semantic,
    /// Pure AST-local or lexical property.
    Local,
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
