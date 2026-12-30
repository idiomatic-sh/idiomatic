//! Pure data shapes for single-IR `DecisionDag` lowering (`DagAtom`, `ShapeIr`, `ClauseIr`).

use super::types::{
    AtomBitMask, AtomSlotIdx, EdgeOrderIdx, IrNodeIdx, OwnerSlotMask, RequiredByteMask,
};
use crate::direct_match::concepts::compiler_shape::types::{
    ByteBox, ExportCaps, FirstByteInfo, ThroughFieldKinds, WordList,
};
use crate::direct_match::concepts::program_ir::schema::{
    ClauseScopedGuards, CompiledEdge, CompiledShape,
};
use crate::direct_match::concepts::vm_ir::schema::{
    AxisExec, CompiledFactTest, CompiledRegex, EdgeId, KeyOrderGuard, KindFilter, RequiredNeedle,
    SlotTarget,
};
use crate::direct_match::concepts::vm_ops::schema::VmTupleSetCheck;
use crate::direct_match::concepts::vm_trie::schema::ChildScanFact;
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{Count, FieldCode, Flag, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::Seal;
use ryo_relations::description::types::MultiValuedFields;
use std::collections::BTreeSet;

/// Exhaustive typed predicate atom owned EXCLUSIVELY by `DecisionDag`.
#[derive(Clone, Debug)]
pub(crate) enum DagAtom {
    /// Hoisted closed scoped-ancestor guard bitmask (`req`, `forbid`), zero tree calls.
    ScopedGuards(ClauseScopedGuards),
    /// Single exact operator tag (`tags == [only]`).
    Tag(KindBits),
    /// Bounded positive operator-spelling allow-set (`1..=8` spellings, no excludes).
    OpExact(WordList),
    /// Bounded positive exact source-text allow-set (1 group of `1..=64` non-empty words).
    SourceExact(WordList),
    /// Negated exact source-text exclusion set (`not in` / `!=`).
    SourceNotIn(WordList),
    /// Source-text prefix (`positive == Raised`) or excluded prefix (`Lowered`).
    SourcePrefix {
        /// Byte prefix matched against node source text.
        prefix: ByteBox,
        /// `Flag::Raised` for `StartsWith`, `Flag::Lowered` for `NotStartsWith`.
        positive: Flag,
    },
    /// Non-prefix source-text regex/affix (`expect_match == Raised` for `matches`, `Lowered` for `excludes`).
    SourceRegex {
        /// Compiled regex or affix matcher.
        regex: CompiledRegex,
        /// Required polarity.
        expect_match: Flag,
    },
    /// Exact positive syntax fact set (`StaticName`, `QualifiedName`, `BindingState`, `BindingAccess`, `BindingKind`, `BindingTarget`).
    FactExact {
        /// Syntax fact property tested.
        property: SyntaxProperty,
        /// Accepted non-empty exact byte slices (`1..=64`).
        words: WordList,
    },
    /// Zero-valued numeric syntax fact (`prop == 0`).
    FactZero(SyntaxProperty),
    /// Negated exact syntax fact set (`StaticName` or `StringDecoded` `not in` / `!=`).
    FactNotIn {
        /// Syntax fact property (`StaticName` or `StringDecoded`).
        property: SyntaxProperty,
        /// Sorted deduplicated excluded byte slices.
        excluded: WordList,
    },
    /// Borrowed-text syntax fact regex/affix (`Matches` or `Excludes`).
    FactRegex {
        /// Borrowed textual syntax property.
        property: SyntaxProperty,
        /// Compiled regex or affix matcher.
        regex: CompiledRegex,
        /// `Flag::Raised` for `Matches`, `Flag::Lowered` for `Excludes`.
        expect_match: Flag,
    },
    /// Closed direct unfielded node-only child existence/absence scan (`<= 1` borrowed-text fact).
    ClosedChildScan {
        /// Child syntax kind filter.
        kinds: KindFilter,
        /// Optional single borrowed-text fact predicate.
        fact: ChildScanFact,
        /// `Flag::Raised` for `Exists`, `Flag::Lowered` for `Absent` / `Count(0)`.
        expect_exists: Flag,
        /// Original raw target kinds (used for canonical key ordering).
        raw_kinds: Box<[KindBits]>,
    },
    /// Closed direct immediate-parent kind guard (`exists parent <narrow kinds>`, empty target, no captures).
    ParentKindOnly(Box<[KindBits]>),
    /// Closed absent direct named-field guard (`not exists has field: _`, empty target).
    AbsentField(FieldCode),
}

/// One positive direct node-only `Navigation::Field` edge lowered into a clause's IR node arena.
#[derive(Clone, Debug)]
pub(crate) struct DagFieldEdge {
    /// Original edge index in the parent shape's `edge_order`-sorted `edges` slice.
    pub(crate) orig_edge_idx: EdgeOrderIdx,
    /// Index (`1..64`) of this edge's lowered child [`ShapeIr`] inside `NodeClauseIr::nodes`.
    pub(crate) child_idx: IrNodeIdx,
    /// Named AST field traversed.
    pub(crate) field: FieldCode,
    /// Target allowed syntax kinds (`empty` = any kind).
    pub(crate) kinds: Box<[KindBits]>,
    /// Raised iff `kinds` is a narrow kind set eligible for `TrieNode::Field::by_kind`.
    pub(crate) narrow_kind: Flag,
    /// Resolved axis execution strategy (`StreamExists` or `ProbeExists`).
    pub(crate) exec: AxisExec,
    /// Raised when the child subtree needs ancestor tracking across this field edge.
    pub(crate) track_anc: Flag,
    /// Original edge identifier.
    pub(crate) edge_id: EdgeId,
    /// Original edge seal (`Exists`, `First`, or `Last`).
    pub(crate) seal: Seal,
    /// Original `row_independent` flag.
    pub(crate) row_independent: Flag,
    /// Original `order_guard` flag.
    pub(crate) order_guard: KeyOrderGuard,
    /// Original `skip_descend_mask`.
    pub(crate) skip_descend_mask: KindMask,
}

/// Pre-strip screen-pruning hints preserved across `DagAtom` extraction for unscreened pack pruning.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ScreenPruneHints {
    /// Raised when root/child fact tests retain a heavy fact screen.
    pub(crate) keeps_heavy_fact_screen: Flag,
    /// Raised when root has a tight source-text or identifier-name filter.
    pub(crate) has_selective_root_filter: Flag,
    /// Raised when root has an expensive semantic/descendant/ancestor/non-direct edge.
    pub(crate) has_expensive_root_edge: Flag,
}

/// Paired field code and through-wrapped allowed child kinds.
#[derive(Clone, Debug)]
pub(crate) struct ThroughFieldEntry {
    /// Named field traversed through wrappers.
    pub(crate) field: FieldCode,
    /// Allowed immediate child kinds under that field.
    pub(crate) kinds: ThroughFieldKinds,
}

/// Non-correctness filter hints precomputed from `CompiledShape` before stripping `DagAtom`s.
#[derive(Clone, Debug)]
pub(crate) struct ShapeFilterHints {
    /// ASCII first-byte acceptance mask for `SplitKey::FirstByte`.
    pub(crate) first_byte: FirstByteInfo,
    /// 256-bit mask of bytes required by `required_needles` for `SplitKey::HasByte`.
    pub(crate) required_byte_mask: RequiredByteMask,
    /// Raised when `shape` requires a positive `SemanticEdge::Shadowed`.
    pub(crate) has_shadowed: Flag,
    /// Root fields requiring multiple distinct children (`TrieNode::Field::multi_only`).
    pub(crate) multi_fields: Box<[FieldCode]>,
    /// Root through-wrapped fields with narrow or wide immediate child kinds.
    pub(crate) through_fields: Box<[ThroughFieldEntry]>,
    /// Narrowest direct positive node-only child edge kinds (for `TrieNode::ChildKind` LUT).
    pub(crate) child_kind_hint: Box<[KindBits]>,
    /// Index of the `ClosedChildScan` atom discharged by `child_kind_hint`, or `NO_CHILD_KIND_ATOM`.
    pub(crate) child_kind_atom_idx: AtomSlotIdx,
    /// Narrow immediate parent kinds when the parent edge has nested work (not `ParentKindOnly`).
    pub(crate) parent_hint_kinds: Box<[KindBits]>,
}

/// Lowered IR for one AST shape node (`root` or recursively lowered [`DagFieldEdge`] target).
#[derive(Debug)]
pub(crate) struct ShapeIr {
    /// Exhaustive DAG-owned atoms on this node (`len <= 64`).
    pub(crate) atoms: Box<[DagAtom]>,
    /// Precomputed bitmask with bits `0..atoms.len()` set (`0` when empty).
    pub(crate) all_atoms_mask: AtomBitMask,
    /// Positive direct node-only field edges descendable by `DecisionDag`.
    pub(crate) dag_fields: Box<[DagFieldEdge]>,
    /// Whole-node capture slot bound directly on this node when inline-capturable.
    pub(crate) whole_capture: SlotTarget,
    /// Pure VM-only remainder (`VmOnly` facts, joins, `fact_or`, complex edges, non-whole captures).
    pub(crate) vm_shape: CompiledShape,
    /// Original `edge_order`-sorted edge indices parallel to `vm_shape.edges`.
    pub(crate) orig_vm_edge_indices: Box<[EdgeOrderIdx]>,
    /// Raised iff `vm_shape` has any local VM check, non-whole capture, or VM-only edge.
    pub(crate) has_local_vm_work: Flag,
    /// Filter hints precomputed before `DagAtom` extraction.
    pub(crate) hints: ShapeFilterHints,
}

/// Single-IR representation for one AST node-only clause routed through `DecisionDag`.
#[derive(Debug)]
pub(crate) struct NodeClauseIr {
    /// Flat node arena (`nodes[0]` = root, `nodes[1..]` = recursively lowered [`DagFieldEdge`] targets).
    pub(crate) nodes: Box<[ShapeIr]>,
    /// Raised iff whole-node captures can be materialized inline (`!uses_index && anc_count_queries.is_empty()`).
    pub(crate) can_capture_inline: Flag,
    /// Precomputed screen-pruning hints captured before `DagAtom` extraction.
    pub(crate) screen_hints: ScreenPruneHints,
    /// Saved root required needles for `CompiledClause::root_needles`.
    pub(crate) root_needles: Box<[RequiredNeedle]>,
    /// Capture slots read outside their binding edge.
    pub(crate) live_slots: BTreeSet<Count>,
    /// Trailing tuple-set checks appended after root VM emission.
    pub(crate) tuple_checks: Vec<VmTupleSetCheck>,
    /// Bitmask of capture slots whose owner node is referenced by conditions.
    pub(crate) owner_dep_slots: OwnerSlotMask,
    /// Raised when `anc_count_queries` requires unconditional ancestor tracking.
    pub(crate) track_anc_all: Flag,
}

/// Lowered IR for any clause in a pack (`Node` routed through `DecisionDag` vs `NonDag`).
#[derive(Debug)]
pub(crate) enum ClauseIr {
    /// AST clause routed through `DecisionDag` (`emit_by_kind` / `exclude_by_kind`),
    /// including mixed `MatchElement::Element` roots.
    Node(Box<NodeClauseIr>),
    /// Non-DAG clause (`File`, `Line`, pure `Token`, or `BindingRootOnly`) never entering `DecisionDag`.
    NonDag {
        /// Precomputed screen-pruning hints.
        screen_hints: ScreenPruneHints,
        /// Capture slots read outside their binding edge.
        live_slots: BTreeSet<Count>,
        /// Trailing tuple-set checks appended after root VM emission.
        tuple_checks: Vec<VmTupleSetCheck>,
        /// Bitmask of capture slots whose owner node is referenced by conditions.
        owner_dep_slots: OwnerSlotMask,
        /// Raised when `anc_count_queries` requires unconditional ancestor tracking.
        track_anc_all: Flag,
    },
}

/// Pack-wide immutable inputs for lowering draft clauses into single-IR [`ClauseIr`].
pub(crate) struct DagLowerInputs<'a> {
    /// Per-clause routing flag raised iff the clause enters `emit_by_kind` or `exclude_by_kind`.
    pub(crate) in_dag: &'a [Flag],
    /// Mask of AST node-only kinds.
    pub(crate) node_kinds: KindMask,
    /// Exclusive upper bound on grammar kind codes.
    pub(crate) max_kind: Count,
    /// Field multiplicity contract.
    pub(crate) multi_valued_fields: &'a MultiValuedFields,
    /// Per-rule extra exported capture slots.
    pub(crate) extra_exported: &'a [Box<[Count]>],
}

/// Shared immutable parameters for iterative [`ShapeIr`] lowering of one clause.
pub(crate) struct LowerCtx<'a> {
    /// Mask of AST node-only kinds.
    pub(crate) node_kinds: KindMask,
    /// Exclusive upper bound on grammar kind codes.
    pub(crate) max_kind: Count,
    /// Field multiplicity contract.
    pub(crate) multi_valued_fields: &'a MultiValuedFields,
    /// Live capture slots read outside their binding edge.
    pub(crate) live_slots: &'a BTreeSet<Count>,
    /// Raised when whole-node captures can be materialized inline.
    pub(crate) can_capture_inline: Flag,
    /// Raised when `anc_count_queries` requires unconditional ancestor tracking.
    pub(crate) track_anc_all: Flag,
}

/// Slot state while populating the flat [`NodeClauseIr::nodes`] arena during iterative lowering.
pub(crate) enum IrNodeSlot {
    /// Reserved child slot not yet lowered.
    Pending,
    /// Lowered [`ShapeIr`] ready for final collection.
    Ready(Box<ShapeIr>),
}

/// Per-node lowering parameters bundled to keep function signatures compact.
#[derive(Clone, Copy)]
pub(crate) struct LowerNodeSpec {
    /// Target slot index inside `nodes`.
    pub(crate) slot_idx: IrNodeIdx,
    /// Raised iff lowering the clause root (`nodes[0]`).
    pub(crate) is_root: Flag,
    /// Hoisted scoped-ancestor guard bitmask (root only).
    pub(crate) scoped_guards: ClauseScopedGuards,
    /// Whether this subtree exports captures or probes only.
    pub(crate) export_caps: ExportCaps,
    /// Raised once inside any enclosing `StreamExists` field edge.
    pub(crate) inside_stream_exists: Flag,
}

/// One pending shape and its lowering specification on the iterative work stack.
pub(crate) struct LowerWorkItem {
    /// Shape to lower into `spec.slot_idx`.
    pub(crate) shape: CompiledShape,
    /// Node lowering specification.
    pub(crate) spec: LowerNodeSpec,
}

/// Active per-node state held while draining outgoing edges in the iterative lowering worklist.
pub(crate) struct ActiveLowerNode {
    /// Partially lowered `vm_shape` (edges removed and drained into `remaining_edges`).
    pub(crate) shape: CompiledShape,
    /// Node lowering specification.
    pub(crate) spec: LowerNodeSpec,
    /// Pre-strip filter hints updated as `ClosedChildScan` atoms are extracted.
    pub(crate) hints: ShapeFilterHints,
    /// Remaining outgoing edges in reverse pop order.
    pub(crate) remaining_edges: Vec<CompiledEdge>,
    /// Next original `edge_order` ordinal for the next popped edge.
    pub(crate) next_orig_idx: Count,
}

/// Iterative worklist step for stack-safe, single-loop `ShapeIr` lowering.
pub(crate) enum LowerWorkStep {
    /// Enter a queued shape: compute hints, extract local atoms, and begin edge classification.
    Enter(Box<LowerWorkItem>),
    /// Classify the next outgoing edge (or finalize the node when `remaining_edges` is empty).
    DrainEdges(Box<ActiveLowerNode>),
}

/// Outcome of classifying one edge during [`ShapeIr`] lowering.
pub(crate) enum LoweredEdge {
    /// Consumed as a closed `DagAtom`, optionally discharging `child_kind_hint` at `child_kind_atom_idx`.
    Atom {
        /// Extracted DAG atom.
        atom: DagAtom,
        /// Updated `child_kind_atom_idx` for the parent node's hints.
        child_kind_atom_idx: AtomSlotIdx,
    },
    /// Consumed as a recursively lowered `DagFieldEdge`.
    Field(DagFieldEdge),
    /// Retained on `vm_shape.edges`.
    VmOnly(Box<CompiledEdge>),
}

/// Mutable arena, work queue, and reusable scratch buffers for iterative `ShapeIr` lowering.
pub(crate) struct LowerWork {
    /// Reserved and lowered node slots.
    pub(crate) nodes: Vec<IrNodeSlot>,
    /// Iterative pending shape work stack.
    pub(crate) queue: Vec<LowerWorkItem>,
    /// Saved root required needles extracted after computing root filter hints.
    pub(crate) root_needles: Box<[RequiredNeedle]>,
    /// Reusable per-node `DagAtom` scratch buffer.
    pub(crate) atoms_buf: Vec<DagAtom>,
    /// Reusable per-node `DagFieldEdge` scratch buffer.
    pub(crate) fields_buf: Vec<DagFieldEdge>,
    /// Reusable per-node retained VM-only edges scratch buffer.
    pub(crate) kept_edges_buf: Vec<CompiledEdge>,
    /// Reusable per-node VM edge original-ordinal scratch buffer.
    pub(crate) vm_edge_indices_buf: Vec<EdgeOrderIdx>,
}

/// Output of lowering one AST node-only clause root into its flat `ShapeIr` arena and saved needles.
pub(crate) struct LoweredNodeClause {
    /// Flat node arena (`nodes[0]` = root, `nodes[1..]` = lowered field targets).
    pub(crate) nodes: Box<[ShapeIr]>,
    /// Saved root required needles for `CompiledClause::root_needles`.
    pub(crate) root_needles: Box<[RequiredNeedle]>,
}

/// Classification outcome for a single `CompiledFactTest` during fact-atom extraction.
pub(crate) enum FactAtomClass {
    /// Exact positive set, zero check, or borrowed regex atom.
    Atom(DagAtom),
    /// Single excluded `StaticName` byte word.
    NotInStaticSingle(ByteBox),
    /// Excluded `StaticName` byte-word set.
    NotInStaticSet(WordList),
    /// Single excluded `StringDecoded` byte word.
    NotInDecodedSingle(ByteBox),
    /// Excluded `StringDecoded` byte-word set.
    NotInDecodedSet(WordList),
    /// Genuinely VM-only fact test retained on `vm_shape`.
    VmOnly(CompiledFactTest),
}
