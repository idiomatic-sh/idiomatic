//! Single-pass O(S) `PatternTreeSummary` construction and pure key-analysis queries.

use super::super::types::KeyIndexability;
use crate::pattern_plan::concepts::lowerer_keys::types::{
    ActiveBindRun, CacheScanGraph, EdgeNodeId, EdgeTargetId, InlineJoinFound, KeyableEdgeNode,
    NonBindDepth, ParentEdgeSlot, PathFanout, PatternTreeSummary, RawSlotBinding, RefNode,
    RootKeyTarget, SealBinding, SeenRef, ShapeBindingEntry, ShapeId, ShapeSlot, ShapeSummary,
    SlabLink, SliceSpan, SlotPresence, SummaryStep, TaintDsu, TaintFlag, TargetCacheability,
};
use crate::pattern_plan::types::{
    BoundWrapperField, CaptureMode, Comparison, EdgePath, MatchProperty, Navigation, Seal,
    StructuralEdge, StructuralMatch, StructuralTest,
};
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use ryo_relations::description::types::{FieldMultiplicity, MultiValuedFields, SyntaxProperty};
use ryo_relations::table::types::Count;
use std::collections::BTreeSet;

/// Classify whether a scalar property can index a sibling equality key.
pub(super) fn key_indexability(property: MatchProperty) -> KeyIndexability {
    match property {
        MatchProperty::Text
        | MatchProperty::Op
        | MatchProperty::Start
        | MatchProperty::End
        | MatchProperty::FieldIndex
        | MatchProperty::Fact(
            SyntaxProperty::StaticName
            | SyntaxProperty::QualifiedName
            | SyntaxProperty::BindingId
            | SyntaxProperty::ScopeId
            | SyntaxProperty::StringDecoded
            | SyntaxProperty::DecorationTarget
            | SyntaxProperty::ExpressionKey
            | SyntaxProperty::NumericOrder
            | SyntaxProperty::ConstantKey,
        ) => KeyIndexability::Indexable,
        MatchProperty::File
        | MatchProperty::FileLines
        | MatchProperty::FileExecutable
        | MatchProperty::FileModule
        | MatchProperty::FileReadable
        | MatchProperty::Line
        | MatchProperty::EndLine
        | MatchProperty::Column
        | MatchProperty::Fact(_) => KeyIndexability::Unsupported,
    }
}

/// Classify whether a quantifier seal exports bindings.
pub(super) fn seal_binding(seal: Seal) -> SealBinding {
    match seal {
        Seal::Absent | Seal::Count(Count(0)) => SealBinding::NonBinding,
        Seal::Exists | Seal::First | Seal::Last | Seal::Count(_) | Seal::MoreThan(_) => {
            SealBinding::Binds
        }
    }
}

/// Classify whether a sibling slot is `target`'s direct whole root capture (`KeyedRoot`).
pub(super) fn root_key_target(target: &StructuralMatch, sibling: Count) -> RootKeyTarget {
    for test in &target.tests {
        if matches!(test, StructuralTest::Capture(_)) {
            return RootKeyTarget::Nested;
        }
    }
    let is_root = match target.capture {
        CaptureMode::Project => sibling == Count(0),
        CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => sibling == slot,
        CaptureMode::Local => false,
    };
    if is_root {
        RootKeyTarget::Root
    } else {
        RootKeyTarget::Nested
    }
}

/// Extract any capture slot bound directly on `shape`.
pub(super) fn shape_slot(shape: &StructuralMatch) -> ShapeSlot {
    match shape.capture {
        CaptureMode::Project => ShapeSlot::Slot(Count(0)),
        CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => ShapeSlot::Slot(slot),
        CaptureMode::Local => ShapeSlot::None,
    }
}

/// Push one `(producer -> edge_node)` reference onto `graph`'s intrusive slab.
pub(super) fn push_producer_ref(
    graph: &mut CacheScanGraph,
    producer: Count,
    edge_node: EdgeNodeId,
) {
    let next = if let Some(&head) = graph.producer_ref_heads.get(&producer) {
        head
    } else {
        graph.producer_order.push(producer);
        SlabLink::Empty
    };
    let node_idx = Count(graph.producer_ref_nodes.len());
    graph.producer_ref_nodes.push(RefNode { edge_node, next });
    graph
        .producer_ref_heads
        .extend([(producer, SlabLink::Node(node_idx))]);
}

/// Query in O(log B) whether `edge_node` binds `slot` anywhere in its subtree.
pub(super) fn edge_binds_slot(
    graph: &CacheScanGraph,
    edge_node: EdgeNodeId,
    slot: Count,
) -> SeenRef {
    let Some(node) = graph.edges.get(edge_node.0) else {
        return SeenRef::No;
    };
    let Some(&span) = graph.slot_bind_ranges.get(&slot) else {
        return SeenRef::No;
    };
    let end = span.start.0.saturating_add(span.len.0);
    let Some(binds) = graph.slot_bind_data.get(span.start.0..end) else {
        return SeenRef::No;
    };
    if binds.is_empty() {
        return SeenRef::No;
    }
    let pos = binds.partition_point(|&bind_edge| bind_edge.0 < edge_node.0);
    if binds
        .get(pos)
        .is_some_and(|&bind_edge| bind_edge.0 < node.tout.0)
    {
        SeenRef::Yes
    } else {
        SeenRef::No
    }
}

/// Construct an empty `KeyableEdgeNode` outside hot loops.
pub(super) fn empty_keyable_edge_node(parent: EdgeNodeId, tout: EdgeNodeId) -> KeyableEdgeNode {
    KeyableEdgeNode {
        parent,
        tout,
        children: Vec::new(),
        direct_bound_slots: Vec::new(),
    }
}

/// Look up a shape's outgoing edge target `ShapeId` in O(1).
pub(super) fn edge_target_id(
    summary: &PatternTreeSummary,
    shape_id: ShapeId,
    edge_idx: Count,
) -> EdgeTargetId {
    match summary
        .shapes
        .get(shape_id.0)
        .and_then(|entry| summary.edge_targets.get(entry.edge_start.0 + edge_idx.0))
        .copied()
    {
        Some(target_id) => EdgeTargetId::At(target_id),
        None => EdgeTargetId::Absent,
    }
}

/// Look up `has_user_bound` on `PatternTreeSummary` in O(1).
pub(super) fn summary_has_user_bound(summary: &PatternTreeSummary, shape_id: ShapeId) -> SeenRef {
    match summary.shapes.get(shape_id.0) {
        Some(entry) => entry.has_user_bound,
        None => SeenRef::No,
    }
}

/// Look up `has_inline_eq_join` on `PatternTreeSummary` in O(1).
pub(super) fn summary_has_inline_eq_join(
    summary: &PatternTreeSummary,
    shape_id: ShapeId,
) -> SeenRef {
    match summary.shapes.get(shape_id.0) {
        Some(entry) => entry.has_inline_eq_join,
        None => SeenRef::No,
    }
}

/// Look up `has_bounded_quantifier` on `PatternTreeSummary` in O(1).
pub(super) fn summary_has_bounded_quantifier(
    summary: &PatternTreeSummary,
    shape_id: ShapeId,
) -> SeenRef {
    match summary.shapes.get(shape_id.0) {
        Some(entry) => entry.has_bounded_quantifier,
        None => SeenRef::No,
    }
}

/// Look up `direct_user_slot` on `PatternTreeSummary` in O(1).
pub(super) fn summary_direct_user_slot(
    summary: &PatternTreeSummary,
    shape_id: ShapeId,
) -> ShapeSlot {
    match summary.shapes.get(shape_id.0) {
        Some(entry) => entry.direct_user_slot,
        None => ShapeSlot::None,
    }
}

/// Record a freshly synthesized `KeyOnly(slot)` binding into `PatternTreeSummary`.
pub(super) fn record_summary_key_slot(
    summary: &mut PatternTreeSummary,
    shape_id: ShapeId,
    slot: Count,
) {
    let nb = match summary.shapes.get(shape_id.0) {
        Some(entry) => entry.non_binding_depth,
        None => NonBindDepth(0),
    };
    let Some(span) = summary.slot_ranges.get(&slot).copied() else {
        let start = Count(summary.slot_entries.len());
        summary.slot_entries.push(ShapeBindingEntry {
            shape_id,
            non_binding_depth: nb,
        });
        summary.slot_ranges.extend([(
            slot,
            SliceSpan {
                start,
                len: Count(1),
            },
        )]);
        return;
    };
    let end = span.start.0.saturating_add(span.len.0);
    let Some(existing) = summary.slot_entries.get(span.start.0..end) else {
        return;
    };
    let pos = existing.partition_point(|entry| entry.shape_id.0 < shape_id.0);
    if existing
        .get(pos)
        .is_some_and(|entry| entry.shape_id == shape_id)
    {
        return;
    }
    let new_start = Count(summary.slot_entries.len());
    let split = span.start.0.saturating_add(pos);
    summary.slot_entries.reserve(span.len.0 + 1_usize);
    summary.slot_entries.extend_from_within(span.start.0..split);
    summary.slot_entries.push(ShapeBindingEntry {
        shape_id,
        non_binding_depth: nb,
    });
    summary.slot_entries.extend_from_within(split..end);
    summary.slot_ranges.extend([(
        slot,
        SliceSpan {
            start: new_start,
            len: Count(span.len.0 + 1_usize),
        },
    )]);
}

/// Query in O(log B) whether `slot` is bound via binding edges inside `shape_id`'s subtree.
pub(super) fn summary_slot_presence(
    summary: &PatternTreeSummary,
    shape_id: ShapeId,
    slot: Count,
) -> SlotPresence {
    let Some(entry) = summary.shapes.get(shape_id.0) else {
        return SlotPresence::Absent;
    };
    let Some(&span) = summary.slot_ranges.get(&slot) else {
        return SlotPresence::Absent;
    };
    let end = span.start.0.saturating_add(span.len.0);
    let Some(list) = summary.slot_entries.get(span.start.0..end) else {
        return SlotPresence::Absent;
    };
    let pos = list.partition_point(|item| item.shape_id.0 < shape_id.0);
    let Some(tail) = list.get(pos..) else {
        return SlotPresence::Absent;
    };
    for item in tail {
        if item.shape_id.0 >= entry.tout.0 {
            break;
        }
        if item.non_binding_depth == entry.non_binding_depth {
            return SlotPresence::Bound;
        }
    }
    SlotPresence::Absent
}

/// Find the DSU representative root with iterative path compression.
pub(super) fn dsu_root(parent: &mut [EdgeNodeId], mut node: EdgeNodeId) -> EdgeNodeId {
    let mut root = node;
    while let Some(&next) = parent.get(root.0)
        && next != root
    {
        root = next;
    }
    while let Some(&next) = parent.get(node.0)
        && next != root
    {
        if let Some(slot) = parent.get_mut(node.0) {
            *slot = root;
        }
        node = next;
    }
    root
}

/// Mark `edge_node` tainted and link it to `parent_edge`'s untainted representative.
pub(super) fn taint_edge(dsu: &mut TaintDsu, edge_node: EdgeNodeId, parent_edge: EdgeNodeId) {
    let Some(mark) = dsu.tainted.get_mut(edge_node.0) else {
        return;
    };
    if *mark == TaintFlag::Tainted {
        return;
    }
    *mark = TaintFlag::Tainted;
    let root = dsu_root(&mut dsu.parent, parent_edge);
    if let Some(slot) = dsu.parent.get_mut(edge_node.0) {
        *slot = root;
    }
    dsu.edge_queue.push_back(edge_node);
}

/// Remove skipped slots from `restricted_owners`.
pub(super) fn remove_skipped_slots(
    restricted_owners: &mut FxHashSet<Count>,
    skipped: &BTreeSet<Count>,
) {
    restricted_owners.retain(|owner| matches!(skipped.get(owner), None));
}

/// Classify whether navigating `edge` can fan out across multiple nodes.
pub(super) fn path_fanout(
    edge: &StructuralEdge,
    multi_valued_fields: MultiValuedFields,
) -> PathFanout {
    let through_multi = match &edge.through {
        EdgePath::Direct | EdgePath::Outside(_) => false,
        EdgePath::Through(wrapper) => {
            multi_valued_fields[wrapper.field] == FieldMultiplicity::Multiple
        }
        EdgePath::ThroughAny(branches) => branches.iter().any(|branch| match branch.field {
            BoundWrapperField::Any => true,
            BoundWrapperField::Field(field) => {
                multi_valued_fields[field] == FieldMultiplicity::Multiple
            }
        }),
    };
    let is_multi_field = matches!(
        edge.navigation,
        Navigation::Field(field)
            if multi_valued_fields[field] == FieldMultiplicity::Multiple
    );
    if matches!(
        edge.navigation,
        Navigation::Descendant
            | Navigation::Child
            | Navigation::After
            | Navigation::Before
            | Navigation::Ancestor
    ) || through_multi
        || is_multi_field
    {
        PathFanout::Multiple
    } else {
        PathFanout::Single
    }
}

/// Search `shape.tests` for an indexable inline equality join referencing `owner_set`.
pub(super) fn find_inline_join(
    shape: &StructuralMatch,
    owner_set: &FxHashSet<Count>,
) -> InlineJoinFound {
    if shape
        .tests
        .iter()
        .any(|test| matches!(test, StructuralTest::Capture(_)))
    {
        return InlineJoinFound::Absent;
    }
    for (test_idx, test) in shape.tests.iter().enumerate() {
        let StructuralTest::Join {
            other_slot,
            other_prop,
            self_prop,
            comparison: Comparison::Equal,
        } = test
        else {
            continue;
        };
        if self_prop != other_prop
            || *self_prop == MatchProperty::FieldIndex
            || key_indexability(*self_prop) != KeyIndexability::Indexable
            || !owner_set.contains(other_slot)
        {
            continue;
        }
        return InlineJoinFound::Found {
            test_idx: Count(test_idx),
            owner: *other_slot,
            property: *self_prop,
        };
    }
    InlineJoinFound::Absent
}

/// Check whether a condition's slot list links both a bounded inner slot and an unavailable slot.
pub(super) fn cond_links_bounded_unavail(
    slots: &[Count],
    graph: &CacheScanGraph,
    unavail_set: &FxHashSet<Count>,
) -> TargetCacheability {
    let mut touches_bounded = SeenRef::No;
    let mut touches_unavail = SeenRef::No;
    for slot in slots {
        if graph.bounded_slots.contains(slot) {
            touches_bounded = SeenRef::Yes;
        }
        if !graph.inner_slots.contains(slot) || unavail_set.contains(slot) {
            touches_unavail = SeenRef::Yes;
        }
        if touches_bounded == SeenRef::Yes && touches_unavail == SeenRef::Yes {
            return TargetCacheability::Uncacheable;
        }
    }
    TargetCacheability::Cacheable
}

/// Classify whether `shape` has at least one indexable inline equality join and no `Capture`.
fn shape_inline_eq_join(shape: &StructuralMatch) -> SeenRef {
    let mut found = SeenRef::No;
    for test in &shape.tests {
        match test {
            StructuralTest::Capture(_) => return SeenRef::No,
            StructuralTest::Join {
                self_prop,
                other_prop,
                comparison: Comparison::Equal,
                ..
            } if self_prop == other_prop
                && *self_prop != MatchProperty::FieldIndex
                && key_indexability(*self_prop) == KeyIndexability::Indexable =>
            {
                found = SeenRef::Yes;
            }
            StructuralTest::Matches(_)
            | StructuralTest::Excludes(_)
            | StructuralTest::Tag(_)
            | StructuralTest::Op(_)
            | StructuralTest::ExcludeOp(_)
            | StructuralTest::OpSpelling(_)
            | StructuralTest::ExcludeOpSpelling(_)
            | StructuralTest::Source(_)
            | StructuralTest::ExcludeSource(_)
            | StructuralTest::SourceOneOf(_)
            | StructuralTest::ExcludeSourceOneOf(_)
            | StructuralTest::StartsWith(_)
            | StructuralTest::NotStartsWith(_)
            | StructuralTest::EndsWith(_)
            | StructuralTest::NotEndsWith(_)
            | StructuralTest::Line(_)
            | StructuralTest::LineHead
            | StructuralTest::Fact { .. }
            | StructuralTest::Join { .. } => {}
        }
    }
    found
}

/// Fold bottom-up flags from `edges` into `shapes[shape_id]`.
pub(super) fn finalize_summary_shape(
    shapes: &mut [ShapeSummary],
    edge_targets: &[ShapeId],
    shape_id: ShapeId,
    edges: &[StructuralEdge],
) {
    let tout = ShapeId(shapes.len());
    let Some(base) = shapes.get(shape_id.0).copied() else {
        return;
    };
    let mut has_user_bound = base.has_user_bound;
    let mut has_inline_eq_join = base.has_inline_eq_join;
    let mut has_bounded_quantifier = base.has_bounded_quantifier;
    for (offset, edge) in edges.iter().enumerate() {
        let Some(&child_id) = edge_targets.get(base.edge_start.0 + offset) else {
            continue;
        };
        let Some(child) = shapes.get(child_id.0).copied() else {
            continue;
        };
        if seal_binding(edge.seal) == SealBinding::Binds {
            if child.has_user_bound == SeenRef::Yes {
                has_user_bound = SeenRef::Yes;
            }
            if edge.seal != Seal::Exists || child.has_bounded_quantifier == SeenRef::Yes {
                has_bounded_quantifier = SeenRef::Yes;
            }
        }
        if edge.seal == Seal::Exists && child.has_inline_eq_join == SeenRef::Yes {
            has_inline_eq_join = SeenRef::Yes;
        }
    }
    if let Some(entry) = shapes.get_mut(shape_id.0) {
        entry.tout = tout;
        entry.has_user_bound = has_user_bound;
        entry.has_inline_eq_join = has_inline_eq_join;
        entry.has_bounded_quantifier = has_bounded_quantifier;
    }
}

/// Group sorted `raw_bindings` by slot into flat CSR `SliceSpan` ranges.
fn build_slot_ranges(raw_bindings: &[RawSlotBinding]) -> FxHashMap<Count, SliceSpan> {
    let mut slot_ranges: FxHashMap<Count, SliceSpan> = FxHashMap::with_hasher(FxBuildHasher);
    let mut active = ActiveBindRun::Empty;
    for (entry_pos, entry) in raw_bindings.iter().enumerate() {
        let slot = entry.slot;
        match active {
            ActiveBindRun::Empty => {
                active = ActiveBindRun::Run {
                    slot,
                    start: Count(entry_pos),
                };
            }
            ActiveBindRun::Run {
                slot: prev_slot,
                start,
            } if prev_slot != slot => {
                slot_ranges.extend([(
                    prev_slot,
                    SliceSpan {
                        start,
                        len: Count(entry_pos.saturating_sub(start.0)),
                    },
                )]);
                active = ActiveBindRun::Run {
                    slot,
                    start: Count(entry_pos),
                };
            }
            ActiveBindRun::Run { .. } => {}
        }
    }
    if let ActiveBindRun::Run { slot, start } = active {
        let len = Count(raw_bindings.len().saturating_sub(start.0));
        slot_ranges.extend([(slot, SliceSpan { start, len })]);
    }
    slot_ranges
}

/// Build the single-pass O(S) bottom-up `PatternTreeSummary` for `root`.
pub(super) fn build_pattern_tree_summary(root: &StructuralMatch) -> PatternTreeSummary {
    let mut shapes: Vec<ShapeSummary> = Vec::with_capacity(8_usize);
    let mut edge_targets: Vec<ShapeId> = Vec::with_capacity(8_usize);
    let mut raw_bindings: Vec<RawSlotBinding> = Vec::with_capacity(4_usize);
    let mut stack: Vec<SummaryStep<'_>> = Vec::with_capacity(8_usize);
    stack.push(SummaryStep::Enter {
        shape: root,
        parent_edge_slot: ParentEdgeSlot::Root,
        non_binding_depth: NonBindDepth(0),
    });
    while let Some(step) = stack.pop() {
        match step {
            SummaryStep::Enter {
                shape,
                parent_edge_slot,
                non_binding_depth,
            } => {
                let shape_id = ShapeId(shapes.len());
                if let ParentEdgeSlot::Slot(slot_idx) = parent_edge_slot
                    && let Some(target_slot) = edge_targets.get_mut(slot_idx.0)
                {
                    *target_slot = shape_id;
                }
                let user_slot = match shape.capture {
                    CaptureMode::Project => ShapeSlot::Slot(Count(0)),
                    CaptureMode::Operand(slot) => ShapeSlot::Slot(slot),
                    CaptureMode::Local | CaptureMode::KeyOnly(_) => ShapeSlot::None,
                };
                let bind_start = Count(raw_bindings.len());
                if let ShapeSlot::Slot(slot) = shape_slot(shape) {
                    raw_bindings.push(RawSlotBinding {
                        slot,
                        shape_id,
                        non_binding_depth,
                    });
                }
                let bind_end = Count(raw_bindings.len());
                let edge_start = Count(edge_targets.len());
                edge_targets.resize(edge_start.0 + shape.edges.len(), ShapeId(0));
                shapes.push(ShapeSummary {
                    tout: ShapeId(shape_id.0 + 1),
                    non_binding_depth,
                    edge_start,
                    bind_start,
                    bind_end,
                    has_user_bound: if matches!(user_slot, ShapeSlot::Slot(_)) {
                        SeenRef::Yes
                    } else {
                        SeenRef::No
                    },
                    has_inline_eq_join: shape_inline_eq_join(shape),
                    has_bounded_quantifier: SeenRef::No,
                    direct_user_slot: user_slot,
                });
                if !shape.edges.is_empty() {
                    stack.push(SummaryStep::Leave {
                        shape_id,
                        edges: &shape.edges,
                    });
                    stack.extend(shape.edges.iter().enumerate().rev().map(|(offset, edge)| {
                        let child_nb = if seal_binding(edge.seal) == SealBinding::NonBinding {
                            NonBindDepth(non_binding_depth.0.saturating_add(1))
                        } else {
                            non_binding_depth
                        };
                        SummaryStep::Enter {
                            shape: &edge.target,
                            parent_edge_slot: ParentEdgeSlot::Slot(Count(edge_start.0 + offset)),
                            non_binding_depth: child_nb,
                        }
                    }));
                }
            }
            SummaryStep::Leave { shape_id, edges } => {
                finalize_summary_shape(&mut shapes, edge_targets.as_slice(), shape_id, edges);
                if let Some(entry) = shapes.get_mut(shape_id.0) {
                    entry.bind_end = Count(raw_bindings.len());
                }
            }
        }
    }
    let mut preorder_bindings = Vec::with_capacity(raw_bindings.len());
    preorder_bindings.extend_from_slice(raw_bindings.as_slice());
    raw_bindings.sort_unstable_by_key(|entry| (usize::from(entry.slot), entry.shape_id.0));
    let slot_ranges = build_slot_ranges(raw_bindings.as_slice());
    let slot_entries = raw_bindings
        .into_iter()
        .map(|entry| ShapeBindingEntry {
            shape_id: entry.shape_id,
            non_binding_depth: entry.non_binding_depth,
        })
        .collect();
    PatternTreeSummary {
        shapes,
        edge_targets,
        slot_ranges,
        slot_entries,
        preorder_bindings,
    }
}
