//! Single canonical lowering from `CompiledShape` into `ClauseIr` (`DagAtom` + `VmTail`).
//!
//! Every node-only AST clause routed through `DecisionDag` is lowered **once** here:
//! - All DAG-owned local and closed-structural predicates are extracted out of `CompiledShape`
//!   into [`ShapeIr::atoms`] (`Box<[DagAtom]>`).
//! - Positive direct node-only field edges (`StreamExists | ProbeExists`) are lowered recursively
//!   into [`ShapeIr::dag_fields`] (`NodeClauseIr::nodes[1..]`).
//! - Only genuinely VM-only remainder (`Descendant`, `Sibling`, `Join`, `SemanticEdge`, complex
//!   facts/edges, non-whole captures) remains in [`ShapeIr::vm_shape`].
//!
//! Because `DagAtom` is removed from `vm_shape` once and consumed exhaustively by `DecisionDag`
//! (zero wildcards), no `DagAtom` can ever silently fall through to `VmProgram`.

mod extract;

use super::super::types::{DraftClause, ExportCaps};
use super::pack::slots;
use super::trie_select::fields::ThroughFieldKinds;
use super::{classify, gates, trie_select, vm_analysis};
use crate::direct_match::concepts::vm_ir::ops::VmTupleSetCheck;
use crate::direct_match::concepts::vm_ir::schema::{
    AxisExec, CapturePattern, CompiledRegex, EdgeId, KeyOrderGuard, KindFilter, LineExact,
    OpSpellingFilter, RequiredNeedle, SlotTarget,
};
use crate::direct_match::concepts::vm_ir::trie::ChildScanFact;
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::ClauseScopedGuards;
use crate::direct_match::schema::internal::{CompiledEdge, CompiledShape, TokenRootPresence};
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, TokenSelection};
use ryo_language::{Count, FieldCode, Flag, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, EdgeKey, EdgePath, MatchElement, Navigation, Seal,
};
use ryo_relations::description::types::{FieldMultiplicity, MultiValuedFields};
use std::collections::BTreeSet;
use std::mem;

/// Maximum `DagAtom`s stored per [`ShapeIr`] (`u64` remaining-atom bitmask).
pub(in super::super) const MAX_SHAPE_ATOMS: usize = 64;
/// Maximum `ShapeIr` nodes per [`NodeClauseIr`] (`nodes[0]` = root, `1..64` = field targets).
pub(in super::super) const MAX_IR_NODES: usize = 64;

/// Exhaustive typed predicate atom owned EXCLUSIVELY by `DecisionDag`.
///
/// Adding any variant here forces a `rustc` compile error in `trie_splits::drain` until
/// `DecisionDag` compiles and executes it.
#[derive(Clone, Debug)]
pub(in super::super) enum DagAtom {
    /// Hoisted closed scoped-ancestor guard bitmask (`req`, `forbid`), zero tree calls.
    ScopedGuards(ClauseScopedGuards),
    /// Single exact operator tag (`tags == [only]`).
    Tag(KindBits),
    /// Bounded positive operator-spelling allow-set (`1..=8` spellings, no excludes).
    OpExact(Box<[Box<[u8]>]>),
    /// Bounded positive exact source-text allow-set (1 group of `1..=64` non-empty words).
    SourceExact(Box<[Box<[u8]>]>),
    /// Negated exact source-text exclusion set (`not in` / `!=`).
    SourceNotIn(Box<[Box<[u8]>]>),
    /// Source-text prefix (`positive == Raised`) or excluded prefix (`Lowered`).
    SourcePrefix {
        /// Byte prefix matched against node source text.
        prefix: Box<[u8]>,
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
        words: Box<[Box<[u8]>]>,
    },
    /// Zero-valued numeric syntax fact (`prop == 0`).
    FactZero(SyntaxProperty),
    /// Negated exact syntax fact set (`StaticName` or `StringDecoded` `not in` / `!=`).
    FactNotIn {
        /// Syntax fact property (`StaticName` or `StringDecoded`).
        property: SyntaxProperty,
        /// Sorted deduplicated excluded byte slices.
        excluded: Box<[Box<[u8]>]>,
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

/// One positive direct node-only `Navigation::Field` edge recursively lowered inside [`NodeClauseIr`].
#[derive(Clone, Debug)]
pub(in super::super) struct DagFieldRef {
    /// Original edge index in the parent shape's `edge_order`-sorted `edges` slice.
    pub(in super::super) orig_edge_idx: u16,
    /// Index (`1..64`) of this edge's lowered child [`ShapeIr`] inside `NodeClauseIr::nodes`.
    pub(in super::super) child_idx: u16,
    /// Named AST field traversed.
    pub(in super::super) field: FieldCode,
    /// Target allowed syntax kinds (`empty` = any kind).
    pub(in super::super) kinds: Box<[KindBits]>,
    /// Raised iff `kinds` is a narrow kind set eligible for `TrieNode::Field::by_kind`.
    pub(in super::super) narrow_kind: Flag,
    /// Resolved axis execution strategy (`StreamExists` or `ProbeExists`).
    pub(in super::super) exec: AxisExec,
    /// Raised when the child subtree needs ancestor tracking across this field edge.
    pub(in super::super) track_anc: Flag,
    /// Original edge identifier.
    pub(in super::super) edge_id: EdgeId,
    /// Original edge seal (`Exists`, `First`, or `Last`).
    pub(in super::super) seal: Seal,
    /// Original `row_independent` flag.
    pub(in super::super) row_independent: Flag,
    /// Original `order_guard` flag.
    pub(in super::super) order_guard: KeyOrderGuard,
    /// Original `skip_descend_mask`.
    pub(in super::super) skip_descend_mask: KindMask,
}

/// Pre-strip screen-pruning hints preserved across `DagAtom` extraction for `UnscreenedPackPruner`.
#[derive(Clone, Copy, Debug)]
pub(in super::super) struct ScreenPruneHints {
    /// Raised when root/child fact tests retain a heavy fact screen.
    pub(in super::super) keeps_heavy_fact_screen: Flag,
    /// Raised when root has a tight source-text or identifier-name filter.
    pub(in super::super) has_selective_root_filter: Flag,
    /// Raised when root has an expensive semantic/descendant/ancestor/non-direct edge.
    pub(in super::super) has_expensive_root_edge: Flag,
}

/// Non-correctness filter hints precomputed from `CompiledShape` before stripping `DagAtom`s.
#[derive(Clone, Debug)]
pub(in super::super) struct ShapeFilterHints {
    /// ASCII first-byte acceptance mask for `SplitKey::FirstByte`.
    pub(super) first_byte: gates::FirstByteInfo,
    /// 256-bit mask of bytes required by `required_needles` for `SplitKey::HasByte`.
    pub(super) required_byte_mask: [u64; 4],
    /// Raised when `shape` requires a positive `SemanticEdge::Shadowed`.
    pub(super) has_shadowed: Flag,
    /// Root fields requiring multiple distinct children (`TrieNode::Field::multi_only`).
    pub(super) multi_fields: Box<[FieldCode]>,
    /// Root through-wrapped fields with narrow or wide immediate child kinds.
    pub(super) through_fields: Box<[(FieldCode, ThroughFieldKinds)]>,
    /// Narrowest direct positive node-only child edge kinds (for `TrieNode::ChildKind` LUT).
    pub(super) child_kind_hint: Box<[KindBits]>,
    /// Index of the `ClosedChildScan` atom discharged by `child_kind_hint`, or `u8::MAX`.
    pub(super) child_kind_atom_idx: u8,
    /// Narrow immediate parent kinds when the parent edge has nested work (not `ParentKindOnly`).
    pub(super) parent_hint_kinds: Box<[KindBits]>,
}

/// Lowered IR for one AST shape node (`root` or recursively lowered `DagFieldRef` target).
#[derive(Debug)]
pub(in super::super) struct ShapeIr {
    /// Exhaustive DAG-owned atoms on this node (`len <= 64`).
    pub(in super::super) atoms: Box<[DagAtom]>,
    /// Positive direct node-only field edges descendable by `DecisionDag`.
    pub(in super::super) dag_fields: Box<[DagFieldRef]>,
    /// Whole-node capture slot bound directly on this node when inline-capturable.
    pub(in super::super) whole_capture: SlotTarget,
    /// Pure VM-only remainder (`VmOnly` facts, joins, `fact_or`, complex edges, non-whole captures).
    pub(in super::super) vm_shape: CompiledShape,
    /// Original `edge_order`-sorted edge indices parallel to `vm_shape.edges`.
    pub(in super::super) orig_vm_edge_indices: Box<[u16]>,
    /// Raised iff `vm_shape` has any local VM check, non-whole capture, or VM-only edge.
    pub(in super::super) has_local_vm_work: Flag,
    /// Filter hints precomputed before `DagAtom` extraction.
    pub(super) hints: ShapeFilterHints,
}

impl ShapeIr {
    /// Bitmask with bits `0..self.atoms.len()` set (`0` when empty).
    #[inline]
    pub(in super::super) fn all_atoms_mask(&self) -> u64 {
        let len = self.atoms.len();
        if len >= 64 {
            u64::MAX
        } else {
            (1_u64 << len) - 1
        }
    }
}

/// Single-IR representation for one AST node-only clause routed through `DecisionDag`.
#[derive(Debug)]
pub(in super::super) struct NodeClauseIr {
    /// Flat node arena (`nodes[0]` = root, `nodes[1..]` = recursively lowered `DagFieldRef` targets).
    pub(in super::super) nodes: Box<[ShapeIr]>,
    /// Raised iff whole-node captures can be materialized inline (`!uses_index && anc_count_queries.is_empty()`).
    pub(in super::super) can_capture_inline: Flag,
    /// Precomputed screen-pruning hints captured before `DagAtom` extraction.
    pub(in super::super) screen_hints: ScreenPruneHints,
    /// Saved root required needles for `CompiledClause::root_needles`.
    pub(in super::super) root_needles: Box<[RequiredNeedle]>,
    /// Capture slots read outside their binding edge.
    pub(in super::super) live_slots: BTreeSet<Count>,
    /// Trailing tuple-set checks appended after root VM emission.
    pub(in super::super) tuple_checks: Vec<VmTupleSetCheck>,
    /// Bitmask of capture slots whose owner node is referenced by conditions.
    pub(in super::super) owner_dep_slots: u64,
    /// Raised when `anc_count_queries` requires unconditional ancestor tracking.
    pub(in super::super) track_anc_all: Flag,
}

/// Lowered IR for any clause in a pack (`Node` routed through `DecisionDag` vs `Passthrough`).
#[derive(Debug)]
pub(in super::super) enum ClauseIr {
    /// Node-only AST clause routed through `DecisionDag` (`emit_by_kind` / `exclude_by_kind`).
    Node(Box<NodeClauseIr>),
    /// Token-root, file-root, line-root, mixed-element, or binding-root clause kept intact for VM.
    Passthrough {
        /// Precomputed screen-pruning hints.
        screen_hints: ScreenPruneHints,
        /// Capture slots read outside their binding edge.
        live_slots: BTreeSet<Count>,
        /// Trailing tuple-set checks appended after root VM emission.
        tuple_checks: Vec<VmTupleSetCheck>,
        /// Bitmask of capture slots whose owner node is referenced by conditions.
        owner_dep_slots: u64,
        /// Raised when `anc_count_queries` requires unconditional ancestor tracking.
        track_anc_all: Flag,
    },
}

impl ClauseIr {
    /// Precomputed pre-strip screen-pruning hints for `UnscreenedPackPruner`.
    #[inline]
    pub(in super::super) fn screen_hints(&self) -> ScreenPruneHints {
        match self {
            Self::Node(ir) => ir.screen_hints,
            Self::Passthrough { screen_hints, .. } => *screen_hints,
        }
    }
}

/// Shared immutable parameters for recursive [`ShapeIr`] lowering of one clause.
struct LowerCtx<'a> {
    /// Mask of AST node-only kinds.
    node_kinds: KindMask,
    /// Exclusive upper bound on grammar kind codes.
    max_kind: Count,
    /// Field multiplicity contract.
    multi_valued_fields: &'a MultiValuedFields,
    /// Live capture slots read outside their binding edge.
    live_slots: &'a BTreeSet<Count>,
    /// Raised when whole-node captures can be materialized inline.
    can_capture_inline: Flag,
    /// Raised when `anc_count_queries` requires unconditional ancestor tracking.
    track_anc_all: Flag,
}

/// Slot state while populating the flat [`NodeClauseIr::nodes`] arena during recursive lowering.
enum ShapeSlot {
    /// Reserved child slot not yet lowered.
    Pending,
    /// Lowered [`ShapeIr`] ready for final collection.
    Ready(Box<ShapeIr>),
}

/// Per-node recursive lowering parameters bundled to keep function signatures compact.
#[derive(Clone, Copy)]
struct LowerNodeSpec {
    /// Target slot index inside `nodes`.
    slot_idx: usize,
    /// Raised iff lowering the clause root (`nodes[0]`).
    is_root: Flag,
    /// Hoisted scoped-ancestor guard bitmask (root only).
    scoped_guards: ClauseScopedGuards,
    /// Whether this subtree exports captures or probes only.
    export_caps: ExportCaps,
    /// Raised once inside any enclosing `StreamExists` field edge.
    inside_stream_exists: Flag,
}

/// Outcome of classifying one edge inside [`lower_shape_recursive`].
enum LoweredEdge {
    /// Consumed as a closed `DagAtom`.
    Atom(DagAtom),
    /// Consumed as a recursively lowered `DagFieldRef`.
    Field(DagFieldRef),
    /// Retained on `vm_shape.edges`.
    VmOnly(Box<CompiledEdge>),
}

/// Mutable arena and iterative work queue owned during [`lower_shape_iterative`].
struct LowerWork {
    /// Reserved and lowered node slots.
    nodes: Vec<ShapeSlot>,
    /// Iterative pending `(shape, spec)` work stack.
    queue: Vec<(CompiledShape, LowerNodeSpec)>,
}

/// Attempt to lower a positive direct node-only `Navigation::Field` edge into `DagFieldRef`,
/// pushing its target onto `work.queue` for iterative lowering.
fn try_lower_dag_field_edge(
    edge: CompiledEdge,
    orig_edge_idx: u16,
    field: FieldCode,
    spec: LowerNodeSpec,
    ctx: &LowerCtx<'_>,
    work: &mut LowerWork,
) -> Result<LoweredEdge, DirectCompileError> {
    let sub_export = if spec.export_caps == ExportCaps::Export
        && classify::bind_seal(edge.seal) == Flag::Raised
        && edge.target.has_captures == Flag::Raised
        && extract::shape_binds_live_slot(&edge.target, ctx.live_slots) == Flag::Raised
    {
        ExportCaps::Export
    } else {
        ExportCaps::Probe
    };
    let exec = vm_analysis::resolve_axis_exec(edge.seal, sub_export)?;
    let probe_under_stream_multi = spec.inside_stream_exists == Flag::Raised
        && exec == AxisExec::ProbeExists
        && ctx.multi_valued_fields.multiplicity(field) == FieldMultiplicity::Multiple;
    if !matches!(exec, AxisExec::StreamExists | AxisExec::ProbeExists) || probe_under_stream_multi {
        return Ok(LoweredEdge::VmOnly(Box::new(edge)));
    }
    let Ok(child_idx) = u16::try_from(work.nodes.len()) else {
        return Ok(LoweredEdge::VmOnly(Box::new(edge)));
    };
    let narrow_kind = trie_select::is_narrow_kind_set(&edge.target, ctx.max_kind);
    if narrow_kind == Flag::Lowered && !edge.target.kinds.is_empty() {
        return Ok(LoweredEdge::VmOnly(Box::new(edge)));
    }
    let track_anc = if ctx.track_anc_all == Flag::Raised || edge.target.needs_parent == Flag::Raised
    {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    let child_kinds = edge.target.kinds.clone();
    let next_stream = if spec.inside_stream_exists == Flag::Raised || exec == AxisExec::StreamExists
    {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    work.nodes.push(ShapeSlot::Pending);
    work.queue.push((
        edge.target,
        LowerNodeSpec {
            slot_idx: usize::from(child_idx),
            is_root: Flag::Lowered,
            scoped_guards: ClauseScopedGuards::EMPTY,
            export_caps: sub_export,
            inside_stream_exists: next_stream,
        },
    ));
    Ok(LoweredEdge::Field(DagFieldRef {
        orig_edge_idx,
        child_idx,
        field,
        kinds: child_kinds,
        narrow_kind,
        exec,
        track_anc,
        edge_id: edge.id,
        seal: edge.seal,
        row_independent: edge.row_independent,
        order_guard: edge.order_guard,
        skip_descend_mask: edge.skip_descend_mask,
    }))
}

/// Classify and lower one outgoing `CompiledEdge` of `shape`.
fn lower_single_edge(
    mut edge: CompiledEdge,
    orig_edge_idx: u16,
    spec: LowerNodeSpec,
    ctx: &LowerCtx<'_>,
    hints: &mut ShapeFilterHints,
    next_atom_idx: usize,
    work: &mut LowerWork,
) -> Result<LoweredEdge, DirectCompileError> {
    if spec.is_root == Flag::Raised
        && edge.navigation == Navigation::Parent
        && edge.seal == Seal::Exists
        && matches!(edge.through, EdgePath::Direct)
        && matches!(edge.key, EdgeKey::Unkeyed)
        && edge.target.element == MatchElement::Node
        && edge.target.capture == CaptureMode::Local
        && edge.target.has_captures == Flag::Lowered
        && edge.target.edges.is_empty()
        && classify::shape_has_no_local_tests(&edge.target) == Flag::Raised
        && trie_select::is_narrow_kind_set(&edge.target, ctx.max_kind) == Flag::Raised
    {
        return Ok(LoweredEdge::Atom(DagAtom::ParentKindOnly(mem::take(
            &mut edge.target.kinds,
        ))));
    }
    if let Navigation::Field(field) = edge.navigation
        && matches!(edge.seal, Seal::Absent | Seal::Count(Count(0)))
        && matches!(edge.through, EdgePath::Direct)
        && matches!(edge.key, EdgeKey::Unkeyed)
        && edge.target.element == MatchElement::Node
        && edge.target.kinds.is_empty()
        && edge.target.capture == CaptureMode::Local
        && edge.target.has_captures == Flag::Lowered
        && edge.target.edges.is_empty()
        && classify::shape_has_no_local_tests(&edge.target) == Flag::Raised
    {
        return Ok(LoweredEdge::Atom(DagAtom::AbsentField(field)));
    }
    if edge.navigation == Navigation::Child
        && matches!(
            edge.seal,
            Seal::Exists | Seal::Absent | Seal::Count(Count(0))
        )
        && matches!(edge.through, EdgePath::Direct)
        && matches!(edge.key, EdgeKey::Unkeyed)
        && extract::is_closed_child_target(&edge.target) == Flag::Raised
    {
        let expect_exists = if edge.seal == Seal::Exists {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        let kinds = KindFilter::from((edge.target.kinds.as_ref(), edge.target.kind_mask));
        let fact = match mem::take(&mut edge.target.fact_tests).into_vec().pop() {
            Some(ft) => ChildScanFact::Borrowed(Box::new(ft)),
            None => ChildScanFact::Any,
        };
        if expect_exists == Flag::Raised
            && matches!(fact, ChildScanFact::Any)
            && hints.child_kind_atom_idx == u8::MAX
            && hints.child_kind_hint.as_ref() == edge.target.kinds.as_ref()
            && let Ok(atom_u8) = u8::try_from(next_atom_idx)
        {
            hints.child_kind_atom_idx = atom_u8;
        }
        return Ok(LoweredEdge::Atom(DagAtom::ClosedChildScan {
            kinds,
            fact,
            expect_exists,
            raw_kinds: mem::take(&mut edge.target.kinds),
        }));
    }
    if let Navigation::Field(field) = edge.navigation
        && matches!(edge.through, EdgePath::Direct)
        && matches!(edge.key, EdgeKey::Unkeyed)
        && edge.target.requires_after == Flag::Lowered
        && edge.target.requires_before == Flag::Lowered
        && trie_select::is_node_only_target(&edge.target, ctx.node_kinds) == Flag::Raised
        && work.nodes.len() < MAX_IR_NODES
    {
        return try_lower_dag_field_edge(edge, orig_edge_idx, field, spec, ctx, work);
    }
    Ok(LoweredEdge::VmOnly(Box::new(edge)))
}

/// Iteratively lower `root_shape` and all eligible `DagFieldRef` descendants into `nodes`.
fn lower_shape_iterative(
    root_shape: CompiledShape,
    root_spec: LowerNodeSpec,
    ctx: &LowerCtx<'_>,
    nodes: &mut Vec<ShapeSlot>,
) -> Result<(), DirectCompileError> {
    let mut work = LowerWork {
        nodes: mem::take(nodes),
        queue: vec![(root_shape, root_spec)],
    };
    while let Some((mut shape, spec)) = work.queue.pop() {
        let mut hints =
            extract::extract_filter_hints(&shape, spec.is_root, ctx.node_kinds, ctx.max_kind);
        let mut atoms: Vec<DagAtom> = Vec::new();
        extract::extract_local_atoms(&mut shape, spec.is_root, spec.scoped_guards, &mut atoms);
        let mut dag_fields: Vec<DagFieldRef> = Vec::new();
        let mut kept_edges: Vec<CompiledEdge> = Vec::new();
        let mut orig_vm_edge_indices: Vec<u16> = Vec::new();
        for (orig_idx, edge) in mem::take(&mut shape.edges)
            .into_vec()
            .into_iter()
            .enumerate()
        {
            let orig_edge_idx = u16::try_from(orig_idx).unwrap_or(u16::MAX);
            match lower_single_edge(
                edge,
                orig_edge_idx,
                spec,
                ctx,
                &mut hints,
                atoms.len(),
                &mut work,
            )? {
                LoweredEdge::Atom(atom) => atoms.push(atom),
                LoweredEdge::Field(field_ref) => dag_fields.push(field_ref),
                LoweredEdge::VmOnly(rem) => {
                    kept_edges.push(*rem);
                    orig_vm_edge_indices.push(orig_edge_idx);
                }
            }
        }
        if atoms.len() > MAX_SHAPE_ATOMS {
            return Err(DirectCompileError::VmCapacityExceeded);
        }
        shape.edges = kept_edges.into_boxed_slice();
        let whole_capture = if ctx.can_capture_inline == Flag::Raised
            && spec.export_caps == ExportCaps::Export
            && matches!(shape.capture_pattern, CapturePattern::Whole)
        {
            match shape.capture {
                CaptureMode::Project => SlotTarget::Slot(Count(0)),
                CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => SlotTarget::Slot(slot),
                CaptureMode::Local => SlotTarget::Absent,
            }
        } else {
            SlotTarget::Absent
        };
        let has_local_vm_work = extract::shape_has_local_vm_work(&shape, whole_capture);
        if let Some(slot) = work.nodes.get_mut(spec.slot_idx) {
            *slot = ShapeSlot::Ready(Box::new(ShapeIr {
                atoms: atoms.into_boxed_slice(),
                dag_fields: dag_fields.into_boxed_slice(),
                whole_capture,
                vm_shape: shape,
                orig_vm_edge_indices: orig_vm_edge_indices.into_boxed_slice(),
                has_local_vm_work,
                hints,
            }));
        }
    }
    *nodes = work.nodes;
    Ok(())
}

/// Build an empty node-only placeholder root preserving `kinds` and `kind_mask` for post-lowering metadata.
fn placeholder_node_root(kinds: Box<[KindBits]>, kind_mask: TokenSelection) -> CompiledShape {
    CompiledShape {
        element: MatchElement::Node,
        kinds,
        kind_mask,
        tags: Box::new([]),
        op_spellings: OpSpellingFilter::Any,
        exclude_op_spellings: Box::new([]),
        source_one_of: Box::new([]),
        exclude_source_one_of: Box::new([]),
        field_index_tests: Box::new([]),
        fact_tests: Box::new([]),
        fact_or_tests: Box::new([]),
        join_tests: Box::new([]),
        matches: Box::new([]),
        excludes: Box::new([]),
        required_needles: Box::new([]),
        line_head: Flag::Lowered,
        line_exact: LineExact::Any,
        capture: CaptureMode::Local,
        capture_pattern: CapturePattern::Whole,
        edges: Box::new([]),
        has_captures: Flag::Lowered,
        uses_index: Flag::Lowered,
        requires_after: Flag::Lowered,
        requires_before: Flag::Lowered,
        needs_parent: Flag::Lowered,
    }
}

/// Lower every draft clause ONCE into [`ClauseIr`], extracting all `DagAtom`s out of AST node-only clauses.
pub(super) fn lower_drafts_to_ir(
    drafts: &mut [DraftClause],
    in_dag_flags: &[Flag],
    node_kinds: KindMask,
    max_kind: Count,
    multi_valued_fields: &MultiValuedFields,
    extra_exported: &[Box<[Count]>],
) -> Result<Vec<ClauseIr>, DirectCompileError> {
    let mut out = Vec::with_capacity(drafts.len());
    for (idx, draft) in drafts.iter_mut().enumerate() {
        let screen_hints = extract::compute_screen_prune_hints(&draft.root);
        let track_anc_all = if draft.clause.anc_count_queries.is_empty() {
            Flag::Lowered
        } else {
            Flag::Raised
        };
        let owner_dep_slots =
            slots::compute_owner_dep_slots(&draft.clause.conditions, &draft.clause.or_groups);
        let extra = extra_exported
            .get(draft.clause.rule.0)
            .map_or(&[][..], Box::as_ref);
        let live_slots = slots::compute_live_export_slots(&draft.clause, &draft.root, extra);
        let tuple_checks = slots::extract_vm_tuple_checks(&mut draft.clause);
        let routed_in_dag = in_dag_flags.get(idx).copied().unwrap_or(Flag::Lowered);
        let is_node_only_dag = routed_in_dag == Flag::Raised
            && matches!(draft.clause.token_root, TokenRootPresence::NodeOnly)
            && trie_select::is_node_only_target(&draft.root, node_kinds) == Flag::Raised;
        if !is_node_only_dag {
            out.push(ClauseIr::Passthrough {
                screen_hints,
                live_slots,
                tuple_checks,
                owner_dep_slots,
                track_anc_all,
            });
            continue;
        }
        let can_capture_inline = if draft.clause.uses_index == Flag::Lowered
            && draft.clause.anc_count_queries.is_empty()
        {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        let root_needles = draft.root.required_needles.clone();
        let ctx = LowerCtx {
            node_kinds,
            max_kind,
            multi_valued_fields,
            live_slots: &live_slots,
            can_capture_inline,
            track_anc_all,
        };
        let placeholder = placeholder_node_root(draft.root.kinds.clone(), draft.root.kind_mask);
        let root_owned = mem::replace(&mut draft.root, placeholder);
        let mut slot_nodes: Vec<ShapeSlot> = vec![ShapeSlot::Pending];
        lower_shape_iterative(
            root_owned,
            LowerNodeSpec {
                slot_idx: 0,
                is_root: Flag::Raised,
                scoped_guards: draft.clause.scoped_guards,
                export_caps: ExportCaps::Export,
                inside_stream_exists: Flag::Lowered,
            },
            &ctx,
            &mut slot_nodes,
        )?;
        let mut nodes: Vec<ShapeIr> = Vec::with_capacity(slot_nodes.len());
        for slot in slot_nodes {
            let ShapeSlot::Ready(node_ir) = slot else {
                return Err(DirectCompileError::InvalidCapture);
            };
            nodes.push(*node_ir);
        }
        out.push(ClauseIr::Node(Box::new(NodeClauseIr {
            nodes: nodes.into_boxed_slice(),
            can_capture_inline,
            screen_hints,
            root_needles,
            live_slots,
            tuple_checks,
            owner_dep_slots,
            track_anc_all,
        })));
    }
    Ok(out)
}
