//! Compile-time hoisting of closed `exists ancestor` / `not exists ancestor` guards into walk scopes.
//!
//! Any closed ancestor predicate (`has_captures == Lowered`, no outer-slot joins, explicit trigger
//! AST kinds) on a clause root—or on a positive direct child chain whose intermediate kinds are
//! disjoint from the ancestor's kinds—is lifted out of the per-node VM and deduplicated across the
//! pack into `ScopedGuardCatalog` (up to 64 unique guards). At runtime, `WalkPassReader` evaluates
//! each live guard once upon entering its trigger scope and exposes the active guard bitmask to
//! `DecisionDag` leaf gates in two bitwise instructions.

use super::{classify, vm};
use crate::direct_match::concepts::compiler_dag_ir::types::OwnerSlotMask;
use crate::direct_match::concepts::compiler_screening::constants::{
    MAX_HOIST_CHAIN_DEPTH, MAX_SCOPED_GUARDS,
};
use crate::direct_match::concepts::compiler_screening::schema::{
    DirectParentEdge, FinishedScopedGuards, GuardHoistState, GuardScanStep, HoistFrame,
    HoistOutcome, HoistedShape, InternGuardOutcome, ParentPrefilters, ScopedGuardCatalog,
    ScopedGuardKindMasks,
};
use crate::direct_match::concepts::compiler_screening::types::{ScopedGuardBit, ScopedGuardKey};
use crate::direct_match::concepts::compiler_shape::types::CompilerString;
use crate::direct_match::concepts::compiler_vm::schema::{
    LiveSlots, TupleCheckBatch, VmCompileConfig,
};
use crate::direct_match::concepts::program_ir::schema::{
    CLAUSE_SCOPED_GUARDS_EMPTY, ClauseSpatialRef, CompiledEdge, CompiledPolicy, CompiledShape,
    RowStrategy, TokenRootPresence,
};
use crate::direct_match::concepts::vm_ir::schema::{
    CapturePattern, DESCEND_BITS_EMPTY, LineExact, OpSpellingFilter, RequiredAdjacentToken,
};
use crate::direct_match::concepts::vm_ops::schema::VmProgram;
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::{CompiledClause, RuleOrdinal, ScopedAncestorGuard};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::walk::concepts::syntax_tree::schema::{EMPTY_KIND_MASK, KindMask, SEMANTIC_SUMMARY_EMPTY};
use ryo_language::{Count, Flag, KindBits};
use ryo_plan::pattern_plan::types::{
    CaptureMode, EdgeKey, EdgePath, LineSpatialFilter, MatchElement, MatchExtent, Navigation, Seal,
};
use std::collections::BTreeSet;
use std::fmt::{Error as FmtError, Write};
use std::mem;

/// Constructs an empty pack-wide scoped-guard catalog.
pub(super) fn new_catalog() -> ScopedGuardCatalog {
    ScopedGuardCatalog {
        guards: Vec::new(),
        dedup: FxHashMap::with_hasher(FxBuildHasher),
    }
}

/// Consumes `catalog` and produces the finalized guard slice plus per-kind trigger bitmasks.
pub(super) fn finish_catalog(catalog: ScopedGuardCatalog, max_kind: Count) -> FinishedScopedGuards {
    if catalog.guards.is_empty() {
        return FinishedScopedGuards {
            guards: Box::new([]),
            kind_masks: ScopedGuardKindMasks(Box::new([])),
        };
    }
    let mut kind_masks = vec![0_u64; max_kind.0];
    for (gid, kind) in catalog
        .guards
        .iter()
        .enumerate()
        .flat_map(|(gid, guard)| guard.trigger_kinds.iter().map(move |&kind| (gid, kind)))
    {
        let kidx = usize::from(u16::from(kind));
        if let Some(slot) = kind_masks.get_mut(kidx) {
            *slot |= 1_u64 << gid;
        }
    }
    FinishedScopedGuards {
        guards: catalog.guards.into_boxed_slice(),
        kind_masks: ScopedGuardKindMasks(kind_masks.into_boxed_slice()),
    }
}

/// Builds the minimal zero-capture probe `CompiledClause` backing one `ScopedAncestorGuard`.
fn build_guard_clause(vm: VmProgram) -> CompiledClause {
    CompiledClause {
        rule: RuleOrdinal(0),
        clause_in_rule: Count(0),
        vm,
        root_needles: Box::new([]),
        token_root: TokenRootPresence::NodeOnly,
        line_spatial: LineSpatialFilter::Any,
        spatial_ref: ClauseSpatialRef::None,
        anc_count_queries: Box::new([]),
        extent: MatchExtent::Single,
        file_guards: Box::new([]),
        file_or_groups: Box::new([]),
        conditions: Box::new([]),
        or_groups: Box::new([]),
        policy: CompiledPolicy::Unconditional,
        literal_groups: Box::new([]),
        regex_ids: Box::new([]),
        needs_tokens: Flag::Lowered,
        needs_cfg: Flag::Lowered,
        rows: RowStrategy::Scalar,
        uses_index: Flag::Lowered,
        indexed_slots: Box::new([]),
        first_byte: [u64::MAX; 2],
        root_needs_tokens: Flag::Lowered,
        reuses_root_tokens: Flag::Lowered,
        needs_ancestors: Flag::Lowered,
        exclude_in_root: Flag::Lowered,
        required_semantic: SEMANTIC_SUMMARY_EMPTY,
        req_node_mask: EMPTY_KIND_MASK,
        req_node_mask_any: Flag::Lowered,
        req_token_mask: EMPTY_KIND_MASK,
        req_token_mask_any: Flag::Lowered,
        required_node_kinds: Box::new([]),
        required_token_kinds: Box::new([]),
        required_adj_token_kind: RequiredAdjacentToken::Any,
        descend_bits: DESCEND_BITS_EMPTY,
        descend_unknown: Flag::Lowered,
        scoped_guards: CLAUSE_SCOPED_GUARDS_EMPTY,
    }
}

/// Finds the first direct positive `Parent` edge carrying explicit target kinds.
fn find_direct_parent_edge(edges: &[CompiledEdge]) -> DirectParentEdge<'_> {
    for edge in edges {
        if edge.navigation == Navigation::Parent
            && edge.seal == Seal::Exists
            && matches!(edge.through, EdgePath::Direct)
            && !edge.target.kinds.is_empty()
        {
            return DirectParentEdge::Found(edge);
        }
    }
    DirectParentEdge::Absent
}

/// Extracts optional immediate-parent and grandparent `KindMask` prefilters from direct `Parent` edges.
fn extract_parent_prefilters(shape: &CompiledShape) -> ParentPrefilters {
    match find_direct_parent_edge(&shape.edges) {
        DirectParentEdge::Absent => ParentPrefilters {
            parent_mask: EMPTY_KIND_MASK,
            has_parent_mask: Flag::Lowered,
            grandparent_mask: EMPTY_KIND_MASK,
            has_grandparent_mask: Flag::Lowered,
        },
        DirectParentEdge::Found(parent_edge) => {
            let parent_mask: KindMask = parent_edge.target.kinds.iter().copied().collect();
            let (grandparent_mask, has_grandparent_mask) =
                match find_direct_parent_edge(&parent_edge.target.edges) {
                    DirectParentEdge::Found(grand_edge) => (
                        grand_edge.target.kinds.iter().copied().collect(),
                        Flag::Raised,
                    ),
                    DirectParentEdge::Absent => (EMPTY_KIND_MASK, Flag::Lowered),
                };
            ParentPrefilters {
                parent_mask,
                has_parent_mask: Flag::Raised,
                grandparent_mask,
                has_grandparent_mask,
            }
        }
    }
}

/// Returns [`Flag::Raised`] when `shape` itself satisfies all local closed-guard invariants.
fn node_is_closed_guard(shape: &CompiledShape) -> Flag {
    if shape.element == MatchElement::Node
        && matches!(shape.capture, CaptureMode::Local)
        && matches!(shape.has_captures, Flag::Lowered)
        && matches!(shape.uses_index, Flag::Lowered)
        && shape.join_tests.is_empty()
        && shape.field_index_tests.is_empty()
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Tests whether `edge` is a direct `exists ancestor` / `not exists ancestor` candidate disjoint from `chain_mask`.
fn edge_is_candidate_ancestor(edge: &CompiledEdge, chain_mask: KindMask) -> Flag {
    if edge.navigation != Navigation::Ancestor
        || !matches!(edge.seal, Seal::Exists | Seal::Absent)
        || !matches!(edge.through, EdgePath::Direct)
        || !matches!(edge.key, EdgeKey::Unkeyed)
        || edge.target.kinds.is_empty()
    {
        return Flag::Lowered;
    }
    for &target_kind in &edge.target.kinds {
        if chain_mask[target_kind] == Flag::Raised {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Returns [`Flag::Raised`] when `edge` is a positive direct child edge eligible for guard hoisting descent.
const fn is_positive_direct_child(edge: &CompiledEdge) -> Flag {
    if matches!(edge.navigation, Navigation::Field(_) | Navigation::Child)
        && matches!(edge.seal, Seal::Exists | Seal::First | Seal::Last)
        && matches!(edge.through, EdgePath::Direct)
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Single-pass read-only DFS worklist computing closed-guard verdicts for every candidate `Ancestor` edge.
fn scan_closed_ancestor_candidates(root: &CompiledShape) -> Vec<Flag> {
    if root.edges.is_empty() {
        return Vec::new();
    }
    let mut closed_candidates: Vec<Flag> = Vec::with_capacity(root.edges.len().min(4));
    let mut stack: Vec<GuardScanStep<'_>> = Vec::with_capacity(8);
    stack.push(GuardScanStep::Shape {
        shape: root,
        depth: Count(0),
        chain_mask: EMPTY_KIND_MASK,
    });
    while let Some(step) = stack.pop() {
        match step {
            GuardScanStep::Shape {
                shape,
                depth,
                chain_mask,
            } => {
                if depth.0 < MAX_HOIST_CHAIN_DEPTH && !shape.kinds.is_empty() {
                    let mut next_mask = chain_mask;
                    next_mask.extend(shape.kinds.iter().copied());
                    let next_depth = Count(depth.0 + 1);
                    stack.extend(
                        shape
                            .edges
                            .iter()
                            .rev()
                            .filter(|edge| is_positive_direct_child(edge) == Flag::Raised)
                            .map(|edge| GuardScanStep::Shape {
                                shape: &edge.target,
                                depth: next_depth,
                                chain_mask: next_mask,
                            }),
                    );
                }
                if !shape.edges.is_empty() {
                    stack.push(GuardScanStep::ScanAncestors {
                        edges: &shape.edges,
                        chain_mask,
                    });
                }
            }
            GuardScanStep::ScanAncestors { edges, chain_mask } => {
                let Some((edge, rest)) = edges.split_first() else {
                    continue;
                };
                if !rest.is_empty() {
                    stack.push(GuardScanStep::ScanAncestors {
                        edges: rest,
                        chain_mask,
                    });
                }
                if edge_is_candidate_ancestor(edge, chain_mask) == Flag::Raised {
                    let cand_idx = Count(closed_candidates.len());
                    if node_is_closed_guard(&edge.target) == Flag::Raised {
                        closed_candidates.push(Flag::Raised);
                        if !edge.target.edges.is_empty() {
                            stack.push(GuardScanStep::CheckGuardEdges {
                                cand_idx,
                                edges: &edge.target.edges,
                            });
                        }
                    } else {
                        closed_candidates.push(Flag::Lowered);
                    }
                }
            }
            GuardScanStep::CheckGuardEdges { cand_idx, edges } => {
                let Some((edge, rest)) = edges.split_first() else {
                    continue;
                };
                if closed_candidates.get(cand_idx.0).copied() != Some(Flag::Raised) {
                    continue;
                }
                if !rest.is_empty() {
                    stack.push(GuardScanStep::CheckGuardEdges {
                        cand_idx,
                        edges: rest,
                    });
                }
                if !matches!(edge.key, EdgeKey::Unkeyed)
                    || node_is_closed_guard(&edge.target) == Flag::Lowered
                {
                    if let Some(slot) = closed_candidates.get_mut(cand_idx.0) {
                        *slot = Flag::Lowered;
                    }
                } else if !edge.target.edges.is_empty() {
                    stack.push(GuardScanStep::CheckGuardEdges {
                        cand_idx,
                        edges: &edge.target.edges,
                    });
                } else {
                    // Leaf edge target already verified closed.
                }
            }
        }
    }
    closed_candidates
}

/// Interns a closed ancestor target shape into `state.catalog`, returning its guard bit ordinal (`0..64`) if admitted.
pub(super) fn intern_guard(
    mut target: CompiledShape,
    state: &mut GuardHoistState<'_>,
) -> Result<InternGuardOutcome, DirectCompileError> {
    const RETAIN_KEY_CAP: usize = 512;
    state.trigger_set.clear();
    state.trigger_set.extend(target.kinds.iter().copied());
    if state.trigger_set.is_empty() {
        return Ok(InternGuardOutcome::Full(target));
    }
    let trigger_kinds: Box<[KindBits]> = state.trigger_set.iter().copied().collect();
    let needs_ancestors = classify::shape_needs_ancestors(&target);
    let prefilters = extract_parent_prefilters(&target);
    let vm_prog = vm::compile_vm(
        &mut target,
        VmCompileConfig {
            track_anc_all: Flag::Lowered,
            owner_dep_slots: OwnerSlotMask(0),
            node_kinds: state.node_kinds,
            live_slots: LiveSlots::Empty,
        },
        TupleCheckBatch::Empty,
    )?;
    state.key_buf.0.clear();
    if state.key_buf.0.capacity() > RETAIN_KEY_CAP {
        state.key_buf.0.shrink_to(RETAIN_KEY_CAP);
    }
    match Write::write_fmt(
        &mut state.key_buf.0,
        format_args!("{trigger_kinds:?}|{vm_prog:?}"),
    ) {
        Ok(()) => {}
        Err(FmtError) => return Err(DirectCompileError::InvalidCapture),
    }
    let dedup_key = ScopedGuardKey(Box::from(state.key_buf.0.as_str()));
    if let Some(&gid) = state.catalog.dedup.get(&dedup_key) {
        return Ok(InternGuardOutcome::Assigned {
            gid,
            needs_ancestors,
            target,
        });
    }
    if state.catalog.guards.len() >= MAX_SCOPED_GUARDS {
        return Ok(InternGuardOutcome::Full(target));
    }
    let gid = match u8::try_from(state.catalog.guards.len()) {
        Ok(val) => ScopedGuardBit(val),
        Err(..) => return Ok(InternGuardOutcome::Full(target)),
    };
    let mut clause = build_guard_clause(vm_prog);
    clause.needs_ancestors = needs_ancestors;
    state.catalog.guards.push(ScopedAncestorGuard {
        trigger_kinds,
        parent_mask: prefilters.parent_mask,
        has_parent_mask: prefilters.has_parent_mask,
        grandparent_mask: prefilters.grandparent_mask,
        has_grandparent_mask: prefilters.has_grandparent_mask,
        clause,
    });
    let prev = state.catalog.dedup.insert(dedup_key, gid);
    debug_assert!(prev.is_none(), "scoped guard key must not overwrite slot");
    Ok(InternGuardOutcome::Assigned {
        gid,
        needs_ancestors,
        target,
    })
}

/// Detaches hoistable closed `Ancestor` edges from `old_edges` and returns the remaining edges.
pub(super) fn hoist_shape_edges(
    old_edges: Box<[CompiledEdge]>,
    chain_mask: KindMask,
    state: &mut GuardHoistState<'_>,
) -> Result<Box<[CompiledEdge]>, DirectCompileError> {
    if old_edges.is_empty() || state.next_cand.0 >= state.closed_candidates.len() {
        return Ok(old_edges);
    }
    const RETAIN_EDGES_CAP: usize = 32;
    state.kept_edges.clear();
    if state.kept_edges.capacity() > RETAIN_EDGES_CAP {
        state.kept_edges.shrink_to(RETAIN_EDGES_CAP);
    }
    for mut edge in old_edges.into_vec() {
        if edge_is_candidate_ancestor(&edge, chain_mask) == Flag::Raised {
            let cand_idx = state.next_cand.0;
            state.next_cand.0 += 1;
            let is_closed = state.closed_candidates.get(cand_idx).copied() == Some(Flag::Raised);
            if !is_closed {
                state.kept_edges.push(edge);
                continue;
            }
            let seal = edge.seal;
            let empty_shape = CompiledShape {
                element: MatchElement::Node,
                kinds: Box::new([]),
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
            };
            let target = mem::replace(&mut edge.target, empty_shape);
            match intern_guard(target, state)? {
                InternGuardOutcome::Assigned {
                    gid,
                    needs_ancestors,
                    target,
                } => {
                    let bit = 1_u64 << gid.0;
                    if seal == Seal::Exists {
                        state.out.guards.req |= bit;
                        state.out.hoisted_positive_targets.push(target);
                    } else {
                        state.out.guards.forbid |= bit;
                    }
                    if needs_ancestors == Flag::Raised {
                        state.out.needs_ancestors = Flag::Raised;
                    }
                }
                InternGuardOutcome::Full(target) => {
                    edge.target = target;
                    state.kept_edges.push(edge);
                }
            }
        } else {
            state.kept_edges.push(edge);
        }
    }
    Ok(state.kept_edges.drain(..).collect())
}

/// Iteratively hoists all eligible closed `exists ancestor` / `not exists ancestor` guards out of `root`.
pub(super) fn hoist_closed_ancestor_guards(
    mut root: CompiledShape,
    catalog: &mut ScopedGuardCatalog,
    node_kinds: KindMask,
) -> Result<HoistedShape, DirectCompileError> {
    let empty_outcome = HoistOutcome {
        guards: CLAUSE_SCOPED_GUARDS_EMPTY,
        needs_ancestors: Flag::Lowered,
        hoisted_positive_targets: Vec::new(),
    };
    if root.element != MatchElement::Node || root.edges.is_empty() {
        return Ok(HoistedShape {
            root,
            outcome: empty_outcome,
        });
    }
    let closed_candidates = scan_closed_ancestor_candidates(&root);
    if !closed_candidates.contains(&Flag::Raised) {
        return Ok(HoistedShape {
            root,
            outcome: empty_outcome,
        });
    }
    let mut state = GuardHoistState {
        catalog,
        node_kinds,
        closed_candidates,
        next_cand: Count(0),
        out: empty_outcome,
        trigger_set: BTreeSet::new(),
        key_buf: CompilerString(String::with_capacity(128)),
        kept_edges: Vec::with_capacity(16),
    };
    let mut stack: Vec<HoistFrame<'_>> = Vec::with_capacity(16);
    stack.push(HoistFrame {
        shape: &mut root,
        depth: Count(0),
        chain_mask: EMPTY_KIND_MASK,
    });
    while let Some(frame) = stack.pop() {
        let old_edges = mem::replace(&mut frame.shape.edges, Box::new([]));
        frame.shape.edges = hoist_shape_edges(old_edges, frame.chain_mask, &mut state)?;
        if frame.depth.0 < MAX_HOIST_CHAIN_DEPTH && !frame.shape.kinds.is_empty() {
            let mut next_mask = frame.chain_mask;
            next_mask.extend(frame.shape.kinds.iter().copied());
            let next_depth = Count(frame.depth.0 + 1);
            stack.extend(
                frame
                    .shape
                    .edges
                    .iter_mut()
                    .rev()
                    .filter(|edge| is_positive_direct_child(edge) == Flag::Raised)
                    .map(|edge| HoistFrame {
                        shape: &mut edge.target,
                        depth: next_depth,
                        chain_mask: next_mask,
                    }),
            );
        }
    }
    debug_assert_eq!(
        state.next_cand.0,
        state.closed_candidates.len(),
        "hoist candidate scan and pass must stay in lockstep"
    );
    Ok(HoistedShape {
        root,
        outcome: state.out,
    })
}
