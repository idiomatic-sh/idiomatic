//! Data structures and state representations for root inversion analysis.

use crate::pattern_plan::types::{
    BoundWrapperBranch, MatchElement, Navigation, StructuralEdge, StructuralMatch, StructuralTest,
};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_relations::description::types::KindBits;
use ryo_relations::table::types::Count;

/// Closed presence marker for precomputed tree inversion facts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::pattern_plan) enum InvertPresence {
    /// Property holds.
    Yes,
    /// Property does not hold.
    No,
}

/// Tightest positive selective filter depth reachable from a node through direct positive `Field` hops.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::pattern_plan) enum NarrowFieldDepth {
    /// No positive selective filter on self or within two direct positive `Field` hops.
    None,
    /// Positive selective filter directly on this node (depth 0).
    SelfNode,
    /// Positive selective filter on a direct positive `Field` child (depth 1).
    Field1,
    /// Positive selective filter on a depth-2 direct positive `Field` chain (depth 2).
    Field2,
}

/// Whether a `SyntaxProperty` carries a high-cardinality literal, name, or constant discriminator.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::pattern_plan) enum SelectiveSyntaxProp {
    /// High-cardinality literal, name, spelling, or target property.
    Yes,
    /// Low-cardinality flag, structural identity, or non-lexical property.
    No,
}

/// Single-slot property read extracted from a `MatchValue` (unwrapping `Lower` iteratively).
pub(in crate::pattern_plan) enum UnwrappedSlotRead {
    /// No single-slot selective property read.
    None,
    /// Single-slot read of a selective text/op/fact property.
    Selective(Count),
    /// Single-slot read of an exact line number (`MatchProperty::Line`).
    ExactLine(Count),
}

/// Extracted capture slot constrained by one positive selective clause-level `MatchCondition`.
pub(in crate::pattern_plan) enum ConditionSelectiveSlot {
    /// Condition does not establish a positive selective filter on a single slot.
    None,
    /// Condition constrains this capture slot selectively.
    Slot(Count),
}

/// Pre-indexed set of capture slots constrained by positive selective clause-level `MatchCondition`s.
pub(in crate::pattern_plan) struct SelectiveConditionSlots {
    /// Capture slots with at least one positive selective literal/name/op/set/regex condition.
    pub(in crate::pattern_plan) slots: FxHashSet<Count>,
}

/// Whether a shape matches exclusively grammar AST nodes with explicit non-empty kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::pattern_plan) enum InvertNodeShape {
    /// Non-empty AST node kind set without line-spatial filters.
    PureNode,
    /// Token, file, line, wildcard, or mixed shape.
    Other,
}

/// Whether every kind on a shape belongs to the provider's file-root grammar productions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::pattern_plan) enum InvertRootStatus {
    /// All kinds are declared grammar roots.
    GrammarRoot,
    /// At least one kind is not a declared grammar root.
    NonRoot,
}

/// Eligibility classification for one upward root edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::pattern_plan) enum UpwardStepKind {
    /// Direct unique immediate parent edge.
    Parent,
    /// Direct self-acyclic ancestor edge.
    Ancestor,
    /// Edge cannot be soundly inverted.
    Ineligible,
}

/// Whether `build_vocab_index` needs grammar-closure tables for `Navigation::Ancestor` acyclicity checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::pattern_plan) enum GrammarIndexNeed {
    /// Only grammar root kinds are needed (`Parent`-only inversion or root lookup).
    None,
    /// Full grammar closure and self-recursion sets are needed for `Navigation::Ancestor`.
    AncestorAcyclicity,
}

/// Pre-indexed vocabulary lookup tables built once per candidate clause.
pub(in crate::pattern_plan) struct InvertVocabIndex {
    /// Vocabulary kind codes corresponding to `vocabulary.roots`.
    pub(in crate::pattern_plan) root_kinds: FxHashSet<KindBits>,
    /// Production kind codes that have an explicit `GrammarClosure` declaration.
    pub(in crate::pattern_plan) declared_grammar: FxHashSet<KindBits>,
    /// Declared grammar production kinds that can transitively contain themselves.
    pub(in crate::pattern_plan) self_recursive_grammar: FxHashSet<KindBits>,
}

/// Precomputed bottom-up and local facts for one node in a `StructuralMatch` tree.
#[derive(Clone, Copy)]
pub(in crate::pattern_plan) struct InvertNodeFacts {
    /// Starting offset of this node's outgoing edges inside `InvertTreeFacts::edges`.
    pub(in crate::pattern_plan) edge_start: Count,
    /// Whether this node is a pure AST node shape with non-empty explicit kinds.
    pub(in crate::pattern_plan) pure_node: InvertNodeShape,
    /// Whether every kind on this node is a declared grammar root.
    pub(in crate::pattern_plan) grammar_root: InvertRootStatus,
    /// Whether this node's own tests or clause conditions include a positive selective filter.
    pub(in crate::pattern_plan) narrow_self: InvertPresence,
    /// Tightest positive selective filter depth across self or direct positive `Field` hops (<= 2).
    pub(in crate::pattern_plan) narrow_field_depth: NarrowFieldDepth,
    /// Tightest positive selective filter depth across self or direct single-valued positive `Field` hops (<= 2).
    pub(in crate::pattern_plan) narrow_single_field_depth: NarrowFieldDepth,
    /// Whether this node is a narrow leaf (selective on self, direct positive `Field` <= 2, or direct positive `Child`).
    pub(in crate::pattern_plan) narrow_leaf: InvertPresence,
    /// Whether this node or any non-`Absent`/non-zero-count descendant exports a capture.
    pub(in crate::pattern_plan) exports: InvertPresence,
    /// Whether this node or any descendant binds a user capture (`Project` or `Operand`).
    pub(in crate::pattern_plan) any_user_cap: InvertPresence,
    /// Whether this node can emit multiple rows per matched element.
    pub(in crate::pattern_plan) unbounded: InvertPresence,
    /// Whether any edge in this subtree navigates `Navigation::Descendant`.
    pub(in crate::pattern_plan) has_descendant: InvertPresence,
    /// Whether any edge in this subtree navigates `Navigation::After | Navigation::Before`.
    pub(in crate::pattern_plan) has_range_sibling: InvertPresence,
    /// Whether this node has a non-trivial fan-out edge.
    pub(in crate::pattern_plan) has_fan_out: InvertPresence,
    /// Whether this node has a non-trivial multi-fanout edge.
    pub(in crate::pattern_plan) has_multi_fan_out: InvertPresence,
}

/// Precomputed per-edge summary entry aligned with `InvertTreeFacts::edges`.
#[derive(Clone, Copy)]
pub(in crate::pattern_plan) struct InvertEdgeFacts {
    /// Preorder node identifier of this edge's target shape.
    pub(in crate::pattern_plan) target_id: Count,
    /// Whether this edge can yield multiple candidate elements per owner.
    pub(in crate::pattern_plan) multi_fanout: InvertPresence,
    /// Whether this edge is an unkeyed unbounded exporting axis under `DescendantScans`.
    pub(in crate::pattern_plan) unbounded_export: InvertPresence,
    /// Upward eligibility classification for this edge.
    pub(in crate::pattern_plan) upward_kind: UpwardStepKind,
}

/// Parent link carried on a bottom-up `Leave` frame to fold child facts in O(1).
#[derive(Clone, Copy)]
pub(in crate::pattern_plan) enum ParentLink<'a> {
    /// Topmost root node has no parent.
    Root,
    /// Child reached from `parent_id` via `edge` at flat `edge_slot`.
    Child {
        /// Preorder identifier of the parent node.
        parent_id: Count,
        /// Flat index into `InvertTreeFacts::edges`.
        edge_slot: Count,
        /// Outgoing edge linking parent to this child.
        edge: &'a StructuralEdge,
    },
}

/// Flat worklist item for O(S + T + B) iterative `InvertTreeFacts` construction.
pub(in crate::pattern_plan) enum FactsStep<'a> {
    /// Enter `shape`, assign its preorder identifier, and schedule tests, kinds, and children.
    Enter {
        /// Borrowed shape being entered.
        shape: &'a StructuralMatch,
        /// Parent link used when folding this node's summary back up.
        parent: ParentLink<'a>,
    },
    /// Inspect one kind code on `node_id` to refine `pure_node` and `grammar_root`.
    KindCheck {
        /// Owning node identifier.
        node_id: Count,
        /// Shape element category.
        element: MatchElement,
        /// Kind code being checked.
        kind: KindBits,
    },
    /// Inspect one local `StructuralTest` on `node_id`.
    TestCheck {
        /// Owning node identifier.
        node_id: Count,
        /// Local structural test.
        test: &'a StructuralTest,
    },
    /// Inspect one `ThroughAny` wrapper branch on `edge_slot`.
    BranchCheck {
        /// Owning edge slot in `InvertTreeFacts::edges`.
        edge_slot: Count,
        /// Wrapper branch being inspected.
        branch: &'a BoundWrapperBranch,
    },
    /// Fold completed `node_id` into its parent in O(1).
    Leave {
        /// Preorder identifier of the completed node.
        node_id: Count,
        /// Parent link receiving this child's summary.
        parent: ParentLink<'a>,
    },
}

/// Single-pass O(S + T + B) bottom-up summary of a `StructuralMatch` tree.
pub(in crate::pattern_plan) struct InvertTreeFacts {
    /// Per-node summaries indexed by dense preorder `node_id`.
    pub(in crate::pattern_plan) nodes: Vec<InvertNodeFacts>,
    /// Flat array of outgoing edge summaries indexed by `nodes[id].edge_start + edge_idx`.
    pub(in crate::pattern_plan) edges: Vec<InvertEdgeFacts>,
}

/// Outcome of validating a candidate upward inversion chain.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::pattern_plan) enum ChainSafety {
    /// All join dependencies and scan bounds are preserved.
    Safe,
    /// Inverting this chain would reorder a dependency or exceed scan bounds.
    Unsafe,
}

/// Optional excluded edge index on a chain band.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::pattern_plan) enum ExcludedEdge {
    /// All edges belong to side-subtrees.
    None,
    /// Edge at this index continues the upward chain.
    At(Count),
}

/// Capture slot provenance within a candidate upward inversion chain.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::pattern_plan) enum SlotOrigin {
    /// Bound directly on the `band`-th chain node's own `capture` field.
    Root(Count),
    /// Bound inside a non-chain side-subtree of the `band`-th chain node.
    Side(Count),
}

/// Earliest band ordinal that exports a user-visible capture slot.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::pattern_plan) enum EarliestBand {
    /// No band inspected so far exports a capture slot.
    None,
    /// Earliest exporting band index.
    At(Count),
}

/// Parent back-link in a flat O(N) parent-pointer candidate forest.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::pattern_plan) enum TracePrev {
    /// Clause root (depth 0; chain starts after this entry).
    Root,
    /// Index of the preceding step entry in `ParentChainForest::links`.
    Entry(Count),
}

/// One parent-pointer back-link recording an upward `Parent` step without O(N²) path copying.
#[derive(Clone, Copy)]
pub(in crate::pattern_plan) struct TraceLink {
    /// Back-link to the preceding step entry (`TracePrev::Root` for hop 1).
    pub(in crate::pattern_plan) prev: TracePrev,
    /// Outgoing edge index on the parent node.
    pub(in crate::pattern_plan) edge_idx: Count,
    /// Hop depth of this entry (`1` for a direct root edge).
    pub(in crate::pattern_plan) depth: Count,
}

/// Role of a visited shape within its chain band during provenance auditing.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::pattern_plan) enum BandNodeRole {
    /// Chain node itself, with its preorder id and excluded continuation edge.
    Root {
        /// Preorder node identifier in `InvertTreeFacts`.
        node_id: Count,
        /// Chain continuation edge excluded from side-subtrees.
        excluded: ExcludedEdge,
    },
    /// Nested node inside a band's non-chain side-subtree.
    Side,
}

/// Whether a side edge is directly attached to a chain band node or nested deeper.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::pattern_plan) enum SideEdgeSlot {
    /// Direct non-chain side edge with its flat index into `InvertTreeFacts::edges`.
    Direct(Count),
    /// Deeper nested edge inside a band's side-subtree.
    Nested,
}

/// Worklist item for flat single-pass chain band dependency and export validation.
pub(in crate::pattern_plan) enum BandWork<'a> {
    /// Inspect a chain root or side-subtree shape.
    Shape {
        /// Owning band ordinal (`0` = original root, `k` = final inverted root).
        band: Count,
        /// Whether this shape is the band root or a nested side shape.
        role: BandNodeRole,
        /// Borrowed shape node.
        shape: &'a StructuralMatch,
    },
    /// Inspect a direct or nested edge inside a band's side-subtree.
    Edge {
        /// Owning band ordinal.
        band: Count,
        /// Whether this edge is directly on the band node (checked for export axes).
        slot: SideEdgeSlot,
        /// Borrowed edge.
        edge: &'a StructuralEdge,
    },
    /// Collect inline `Join` slot references from one test slice.
    Tests {
        /// Owning band ordinal.
        band: Count,
        /// Borrowed slice of local structural tests.
        tests: &'a [StructuralTest],
    },
}

/// One `(band, slot)` reference collected during chain provenance auditing.
#[derive(Clone, Copy)]
pub(in crate::pattern_plan) struct BandSlotRef {
    /// Band ordinal containing the reference.
    pub(in crate::pattern_plan) band: Count,
    /// Referenced capture slot ordinal.
    pub(in crate::pattern_plan) slot: Count,
}

/// Accumulated band provenance and export state produced by one flat validation walk.
pub(in crate::pattern_plan) struct ChainAudit {
    /// Safety verdict after recording provenance (before final reference checks).
    pub(in crate::pattern_plan) status: ChainSafety,
    /// Slot provenance table mapping each bound slot to its owning band.
    pub(in crate::pattern_plan) origins: FxHashMap<Count, SlotOrigin>,
    /// Flat list of all inline `Join` and `EdgeKey` references.
    pub(in crate::pattern_plan) refs: Vec<BandSlotRef>,
    /// Earliest band index exporting a capture slot.
    pub(in crate::pattern_plan) earliest_export: EarliestBand,
    /// Band indices containing at least one unkeyed unbounded exporting side-edge.
    pub(in crate::pattern_plan) unbounded_side_bands: Vec<Count>,
}

/// O(1) lookup outcome for one side-edge audit step.
pub(in crate::pattern_plan) struct DirectEdgeAudit {
    /// Whether the lookup succeeded.
    pub(in crate::pattern_plan) status: ChainSafety,
    /// Whether this edge is an unkeyed unbounded exporting axis.
    pub(in crate::pattern_plan) unbounded: InvertPresence,
    /// Whether this edge exports any capture slot.
    pub(in crate::pattern_plan) exports: InvertPresence,
}

/// Selected root inversion plan to apply in place.
pub(in crate::pattern_plan) enum InversionPlan {
    /// No sound and profitable inversion applies.
    None,
    /// Rotate a chain of `Parent` edge indices up to a grammar root.
    ParentChain(Vec<Count>),
    /// Rotate one upward edge (`Parent` -> `Child` or `Ancestor` -> `Descendant`).
    SingleStep {
        /// Edge index on the original root.
        edge_idx: Count,
        /// Replacement downward navigation axis.
        axis: Navigation,
    },
}

/// Iterative DFS frame for collecting `Parent` chains via O(N) parent-pointer back-links.
pub(in crate::pattern_plan) struct ChainSearchFrame<'a> {
    /// Current node along the upward `Parent` chain.
    pub(in crate::pattern_plan) node: &'a StructuralMatch,
    /// Preorder identifier of `node`.
    pub(in crate::pattern_plan) node_id: Count,
    /// Next outgoing edge index to inspect on `node`.
    pub(in crate::pattern_plan) next_edge: Count,
    /// Back-link into `ParentChainForest::links` for reaching `node`.
    pub(in crate::pattern_plan) trace: TracePrev,
    /// Hop depth of `node` from the clause root.
    pub(in crate::pattern_plan) depth: Count,
}

/// Flat O(N) parent-pointer forest of candidate upward `Parent` chains.
pub(in crate::pattern_plan) struct ParentChainForest {
    /// Flat arena of back-linked steps (at most one entry per visited `Parent` edge).
    pub(in crate::pattern_plan) links: Vec<TraceLink>,
    /// Terminal entry indices inside `links` identifying candidate chains.
    pub(in crate::pattern_plan) terminals: Vec<Count>,
}
