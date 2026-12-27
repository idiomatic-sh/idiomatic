//! Cacheability analysis for `KeyedNested` descendant edge key inference.

use super::super::super::types::{
    CaptureMode, Comparison, EdgeKey, MatchCondition, MatchValue, Navigation, Seal, Series,
    StructuralEdge, StructuralMatch, StructuralTest,
};
use rustc_hash::{FxBuildHasher, FxHashSet};
use ryo_table::table::types::Count;
use std::collections::{BTreeMap, BTreeSet};

/// Whether a quantifier seal can export capture bindings.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SealBinding {
    /// Seal binds slots inside its target.
    Binds,
    /// Seal is negated (`Absent` or `Count(0)`) and exports no bindings.
    NonBinding,
}

/// Classify whether `seal` exports capture bindings.
pub(super) const fn seal_binding(seal: Seal) -> SealBinding {
    match seal {
        Seal::Absent | Seal::Count(Count(0)) => SealBinding::NonBinding,
        Seal::Exists | Seal::First | Seal::Last | Seal::Count(_) | Seal::MoreThan(_) => {
            SealBinding::Binds
        }
    }
}

/// Whether a `KeyedNested` descendant target can build an outer-invariant cached hash index.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TargetCacheability {
    /// No outer-slot or transitively skipped-producer dependency inside a bounded quantifier.
    Cacheable,
    /// Bounded quantifier depends on an outer or transitively skipped slot; cannot cache across owners.
    Uncacheable,
}

/// Whether a shape's own capture is the direct root target of an `EdgeKey::Equal`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum RootKeyTarget {
    /// Sibling slot is `target`'s own whole root capture (`KeyedRoot`).
    Root,
    /// Sibling slot is nested inside `target` or uses a regex capture group (`KeyedNested`).
    Nested,
}

/// Binary presence flag used inside pure key-analysis helpers.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SeenRef {
    /// Condition not yet observed.
    No,
    /// Condition observed.
    Yes,
}

/// Traversal scope while scanning a `KeyedNested` descendant target for outer-slot dependencies.
#[derive(Clone, Copy, PartialEq, Eq)]
enum QuantifierScope {
    /// Strictly outside bounded quantifiers (`Exists` only); exports slots and skips non-binding probes.
    Unbounded,
    /// Inside a binding `First` or `Last` bounded quantifier; exports bounded slots, forbids outer deps.
    BoundedPosition,
    /// Inside a binding `Count` or `MoreThan` cardinality quantifier; exports bounded and cardinality slots.
    BoundedCardinality,
    /// Inside a non-binding probe (`Absent` or `Count(0)`) nested under a bounded quantifier;
    /// exports no slots, but still forbids outer-slot dependencies anywhere in its subtree.
    BoundedNonBinding,
}

/// Summary of `KeyedNested` cacheability across a descendant target.
pub(super) struct TargetCacheSummary {
    /// Whether bounded quantifiers in `target` are free of outer/skipped-producer dependencies.
    pub(super) bounded_ok: TargetCacheability,
    /// Slots bound inside `Count` or `MoreThan` cardinality sub-edges (unsafe as `KeyedNested` siblings).
    pub(super) cardinality_slots: FxHashSet<Count>,
}

/// Whether an edge's navigation axis supports `EdgeKey::Equal` inference (and thus `CollectKeys` skipping).
const fn edge_is_keyable(edge: &StructuralEdge) -> SeenRef {
    if matches!(edge.seal, Seal::Exists)
        && matches!(
            edge.navigation,
            Navigation::Descendant
                | Navigation::Field(_)
                | Navigation::Child
                | Navigation::After
                | Navigation::Before
        )
    {
        SeenRef::Yes
    } else {
        SeenRef::No
    }
}

/// Advance the quantifier scope across `edge.seal`.
const fn child_quantifier_scope(scope: QuantifierScope, seal: Seal) -> QuantifierScope {
    match (scope, seal) {
        (QuantifierScope::BoundedNonBinding, _) => QuantifierScope::BoundedNonBinding,
        (QuantifierScope::BoundedCardinality, _) | (_, Seal::Count(_) | Seal::MoreThan(_)) => {
            QuantifierScope::BoundedCardinality
        }
        (QuantifierScope::BoundedPosition, _) | (_, Seal::First | Seal::Last) => {
            QuantifierScope::BoundedPosition
        }
        (QuantifierScope::Unbounded, Seal::Exists | Seal::Absent) => QuantifierScope::Unbounded,
    }
}

/// Capture slot bound directly on a `StructuralMatch` node.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ShapeSlot {
    /// Shape does not bind a capture slot.
    None,
    /// Shape binds this capture slot ordinal.
    Slot(Count),
}

/// Extract the capture slot bound directly on `shape`.
const fn shape_capture_slot(shape: &StructuralMatch) -> ShapeSlot {
    match shape.capture {
        CaptureMode::Project => ShapeSlot::Slot(Count(0)),
        CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => ShapeSlot::Slot(slot),
        CaptureMode::Local => ShapeSlot::None,
    }
}

/// Push targets of all binding edges in `edges` onto `stack`.
fn push_binding_edge_targets<'a>(
    edges: &'a [StructuralEdge],
    stack: &mut Vec<&'a StructuralMatch>,
) {
    for edge in edges {
        if seal_binding(edge.seal) == SealBinding::Binds {
            stack.push(&edge.target);
        }
    }
}

/// Collect all capture slots positively bound inside `root` into `out`.
fn collect_subtree_bound_slots(root: &StructuralMatch, out: &mut BTreeSet<Count>) {
    let mut stack = vec![root];
    while let Some(shape) = stack.pop() {
        if let ShapeSlot::Slot(slot) = shape_capture_slot(shape) {
            out.extend([slot]);
        }
        push_binding_edge_targets(&shape.edges, &mut stack);
    }
}

/// Collect equality-join referenced slots from `tests` into `out`.
fn collect_shape_eq_join_refs(tests: &[StructuralTest], out: &mut Vec<Count>) {
    for test in tests {
        if let StructuralTest::Join {
            other_slot,
            comparison: Comparison::Equal,
            ..
        } = test
        {
            out.push(*other_slot);
        }
    }
}

/// Collect `EdgeKey::Equal` owners from `edges` into `out` and push binding targets onto `stack`.
fn collect_child_edge_key_refs<'a>(
    edges: &'a [StructuralEdge],
    out: &mut Vec<Count>,
    stack: &mut Vec<&'a StructuralMatch>,
) {
    for child in edges {
        if let EdgeKey::Equal { owner, .. } = child.key {
            out.push(owner);
        }
        if seal_binding(child.seal) == SealBinding::Binds {
            stack.push(&child.target);
        }
    }
}

/// Collect all slots referenced by equality joins or existing `EdgeKey::Equal` inside `edge`'s subtree.
fn collect_edge_key_refs(edge: &StructuralEdge, out: &mut Vec<Count>) {
    if let EdgeKey::Equal { owner, .. } = edge.key {
        out.push(owner);
    }
    let mut stack = vec![&edge.target];
    while let Some(shape) = stack.pop() {
        collect_shape_eq_join_refs(&shape.tests, out);
        collect_child_edge_key_refs(&shape.edges, out, &mut stack);
    }
}

/// Collect every capture slot referenced anywhere inside `cond` into `out`.
fn collect_condition_slots<'a>(
    cond: &'a MatchCondition,
    vals: &mut Vec<&'a MatchValue>,
    out: &mut Vec<Count>,
) {
    vals.clear();
    out.clear();
    vals.push(&cond.left);
    vals.push(&cond.right);
    while let Some(val) = vals.pop() {
        match val {
            MatchValue::Read(slot, _)
            | MatchValue::LeadingGap(slot)
            | MatchValue::TrailingGap(slot)
            | MatchValue::AncestorCount(slot, _)
            | MatchValue::ChildCount(slot, _) => out.push(*slot),
            MatchValue::Between(lhs, rhs) => {
                out.push(*lhs);
                out.push(*rhs);
            }
            MatchValue::StripPrefix(inner, _)
            | MatchValue::StripSuffix(inner, _)
            | MatchValue::Lower(inner)
            | MatchValue::NaturalKey(inner)
            | MatchValue::CharLen(inner)
            | MatchValue::CountMatches(inner, _)
            | MatchValue::DistinctMatches(inner, _)
            | MatchValue::FirstInFile(inner)
            | MatchValue::PrevInFile(inner)
            | MatchValue::PriorCountInFile(inner)
            | MatchValue::CountInFile(inner)
            | MatchValue::Maximum(Series::Value(inner))
            | MatchValue::DistinctCount(Series::Value(inner)) => vals.push(inner),
            MatchValue::Tuple(items) => vals.extend(items.iter()),
            MatchValue::Concat(lhs, rhs)
            | MatchValue::Add(lhs, rhs)
            | MatchValue::Subtract(lhs, rhs) => {
                vals.push(lhs);
                vals.push(rhs);
            }
            MatchValue::Path(_)
            | MatchValue::Bytes(_)
            | MatchValue::ByteSet(_)
            | MatchValue::TupleSet(_)
            | MatchValue::Number(_)
            | MatchValue::Maximum(_)
            | MatchValue::DistinctCount(_) => {}
        }
    }
}

/// Collected graph of slots, bounded-scope references, and keyable inner edges within a target.
struct CacheScanGraph {
    /// All positively bound slots inside `target`.
    inner_slots: FxHashSet<Count>,
    /// Slots bound under a bounded quantifier (`First`, `Last`, `Count`, `MoreThan`).
    bounded_slots: FxHashSet<Count>,
    /// Slots bound under a cardinality quantifier (`Count`, `MoreThan`).
    cardinality_slots: FxHashSet<Count>,
    /// All slots referenced by joins or edge keys inside any bounded quantifier scope.
    bounded_refs: Vec<Count>,
    /// Bound slots produced by each keyable `Unbounded` edge inside `target`.
    edge_bounds: Vec<BTreeSet<Count>>,
    /// Map from producer slot `u` to keyable edge indices that can key on `u`.
    slot_listeners: BTreeMap<Count, Vec<usize>>,
    /// Map from inner slot `s` to keyable edge indices whose subtree binds `s`.
    slot_to_edges: BTreeMap<Count, Vec<usize>>,
}

/// Register one keyable `Unbounded` edge into `graph` for transitive skipped-producer propagation.
fn register_keyable_edge(edge: &StructuralEdge, graph: &mut CacheScanGraph) {
    let mut bound = BTreeSet::new();
    collect_subtree_bound_slots(&edge.target, &mut bound);
    if bound.is_empty() {
        return;
    }
    let edge_idx = graph.edge_bounds.len();
    for &slot in &bound {
        graph.slot_to_edges.entry(slot).or_default().push(edge_idx);
    }
    let mut refs = Vec::new();
    collect_edge_key_refs(edge, &mut refs);
    for producer in refs {
        if !bound.contains(&producer) {
            graph
                .slot_listeners
                .entry(producer)
                .or_default()
                .push(edge_idx);
        }
    }
    graph.edge_bounds.push(bound);
}

/// Push child edges of `shape` onto `stack`, recording bounded references and keyable inner edges.
fn scan_shape_edges<'a>(
    shape: &'a StructuralMatch,
    scope: QuantifierScope,
    graph: &mut CacheScanGraph,
    stack: &mut Vec<(&'a StructuralMatch, QuantifierScope)>,
) {
    for edge in &shape.edges {
        if seal_binding(edge.seal) == SealBinding::NonBinding {
            if scope == QuantifierScope::Unbounded {
                continue;
            }
            if let EdgeKey::Equal { owner, .. } = edge.key {
                graph.bounded_refs.push(owner);
            }
            stack.push((&edge.target, QuantifierScope::BoundedNonBinding));
            continue;
        }
        if scope == QuantifierScope::Unbounded && edge_is_keyable(edge) == SeenRef::Yes {
            register_keyable_edge(edge, graph);
        }
        let next_scope = child_quantifier_scope(scope, edge.seal);
        if next_scope != QuantifierScope::Unbounded
            && let EdgeKey::Equal { owner, .. } = edge.key
        {
            graph.bounded_refs.push(owner);
        }
        stack.push((&edge.target, next_scope));
    }
}

/// Link top-level equality `MatchCondition`s into `graph.slot_listeners` so `where a.x = b.x`
/// propagates skipped-producer taint to `b`'s enclosing keyable edge(s).
fn register_condition_equality_deps(conditions: &[MatchCondition], graph: &mut CacheScanGraph) {
    let mut vals = Vec::new();
    let mut slots = Vec::new();
    for cond in conditions {
        if cond.comparison != Comparison::Equal {
            continue;
        }
        collect_condition_slots(cond, &mut vals, &mut slots);
        register_equality_pair_listeners(&slots, graph);
    }
}

/// Wire pairwise producer->edge listeners for every inner slot referenced in one equality condition.
fn register_equality_pair_listeners(slots: &[Count], graph: &mut CacheScanGraph) {
    let mut edge_ids = Vec::new();
    for &consumer in slots {
        edge_ids.clear();
        if let Some(edges) = graph.slot_to_edges.get(&consumer) {
            edge_ids.extend_from_slice(edges);
        }
        if !edge_ids.is_empty() {
            wire_all_producers_to_edges(consumer, slots, &edge_ids, graph);
        }
    }
}

/// Register every distinct `producer` in `slots` against `edge_ids`.
fn wire_all_producers_to_edges(
    consumer: Count,
    slots: &[Count],
    edge_ids: &[usize],
    graph: &mut CacheScanGraph,
) {
    for &producer in slots {
        if producer != consumer {
            wire_producer_to_edges(producer, edge_ids, graph);
        }
    }
}

/// Register `producer` as a listener for `edge_idx` unless `bound` binds `producer`.
fn wire_producer_to_edge(
    producer: Count,
    edge_idx: usize,
    bound: &BTreeSet<Count>,
    slot_listeners: &mut BTreeMap<Count, Vec<usize>>,
) {
    if !bound.contains(&producer) {
        slot_listeners.entry(producer).or_default().push(edge_idx);
    }
}

/// Register `producer` as a listener for each keyable edge in `edge_ids` that does not bind `producer`.
fn wire_producer_to_edges(producer: Count, edge_ids: &[usize], graph: &mut CacheScanGraph) {
    for &edge_idx in edge_ids {
        let Some(bound) = graph.edge_bounds.get(edge_idx) else {
            continue;
        };
        wire_producer_to_edge(producer, edge_idx, bound, &mut graph.slot_listeners);
    }
}

/// Propagate outer/skipped-producer slots transitively through all listening keyable edges via BFS.
fn compute_unavailable_slots(
    owner_set: &FxHashSet<Count>,
    graph: &CacheScanGraph,
) -> FxHashSet<Count> {
    let mut unavail: FxHashSet<Count> = owner_set.iter().copied().collect();
    let mut queue: Vec<Count> = owner_set.iter().copied().collect();
    for &producer in graph.slot_listeners.keys() {
        if !graph.inner_slots.contains(&producer) && unavail.insert(producer) {
            queue.push(producer);
        }
    }
    let mut visited_edges: FxHashSet<usize> = FxHashSet::with_hasher(FxBuildHasher);
    while let Some(slot) = queue.pop() {
        let Some(edge_ids) = graph.slot_listeners.get(&slot) else {
            continue;
        };
        propagate_tainted_edges(
            edge_ids,
            &graph.edge_bounds,
            &mut visited_edges,
            &mut unavail,
            &mut queue,
        );
    }
    unavail
}

/// Mark every listening edge in `edge_ids` skipped and enqueue its newly tainted bound slots.
fn propagate_tainted_edges(
    edge_ids: &[usize],
    edge_bounds: &[BTreeSet<Count>],
    visited_edges: &mut FxHashSet<usize>,
    unavail: &mut FxHashSet<Count>,
    queue: &mut Vec<Count>,
) {
    for &edge_idx in edge_ids {
        if !visited_edges.insert(edge_idx) {
            continue;
        }
        if let Some(bound) = edge_bounds.get(edge_idx) {
            enqueue_bound_slots(bound, unavail, queue);
        }
    }
}

/// Insert every slot in `bound` into `unavail` and `queue` if not yet seen.
fn enqueue_bound_slots(
    bound: &BTreeSet<Count>,
    unavail: &mut FxHashSet<Count>,
    queue: &mut Vec<Count>,
) {
    for &slot in bound {
        if unavail.insert(slot) {
            queue.push(slot);
        }
    }
}

/// Check whether `cond` references both a bounded inner slot and an unavailable (outer or skipped) slot.
fn condition_links_bounded_and_unavail<'a>(
    cond: &'a MatchCondition,
    inner_slots: &FxHashSet<Count>,
    bounded_slots: &FxHashSet<Count>,
    unavail_slots: &FxHashSet<Count>,
    vals: &mut Vec<&'a MatchValue>,
    slots: &mut Vec<Count>,
) -> TargetCacheability {
    collect_condition_slots(cond, vals, slots);
    let mut touches_bounded = SeenRef::No;
    let mut touches_unavail = SeenRef::No;
    for slot in slots.iter() {
        if bounded_slots.contains(slot) {
            touches_bounded = SeenRef::Yes;
        }
        if !inner_slots.contains(slot) || unavail_slots.contains(slot) {
            touches_unavail = SeenRef::Yes;
        }
        if touches_bounded == SeenRef::Yes && touches_unavail == SeenRef::Yes {
            return TargetCacheability::Uncacheable;
        }
    }
    TargetCacheability::Cacheable
}

/// Return `Uncacheable` if any bounded-scope reference reads an outer or unavailable slot.
fn check_bounded_refs_available(
    bounded_refs: &[Count],
    inner_slots: &FxHashSet<Count>,
    unavail: &FxHashSet<Count>,
) -> TargetCacheability {
    for slot in bounded_refs {
        if !inner_slots.contains(slot) || unavail.contains(slot) {
            return TargetCacheability::Uncacheable;
        }
    }
    TargetCacheability::Cacheable
}

/// Analyze whether `target` can safely build a cacheable `KeyedNested` descendant index.
pub(super) fn analyze_nested_desc_cacheability(
    target: &StructuralMatch,
    owner_set: &FxHashSet<Count>,
    conditions: &[MatchCondition],
) -> TargetCacheSummary {
    let mut graph = CacheScanGraph {
        inner_slots: FxHashSet::with_hasher(FxBuildHasher),
        bounded_slots: FxHashSet::with_hasher(FxBuildHasher),
        cardinality_slots: FxHashSet::with_hasher(FxBuildHasher),
        bounded_refs: Vec::new(),
        edge_bounds: Vec::new(),
        slot_listeners: BTreeMap::new(),
        slot_to_edges: BTreeMap::new(),
    };
    let mut stack = vec![(target, QuantifierScope::Unbounded)];
    while let Some((shape, scope)) = stack.pop() {
        if scope != QuantifierScope::BoundedNonBinding
            && let ShapeSlot::Slot(slot) = shape_capture_slot(shape)
        {
            graph.inner_slots.extend([slot]);
            if scope != QuantifierScope::Unbounded {
                graph.bounded_slots.extend([slot]);
            }
            if scope == QuantifierScope::BoundedCardinality {
                graph.cardinality_slots.extend([slot]);
            }
        }
        if scope != QuantifierScope::Unbounded {
            collect_shape_bounded_joins(shape, &mut graph.bounded_refs);
        }
        scan_shape_edges(shape, scope, &mut graph, &mut stack);
    }
    if graph.bounded_slots.is_empty() && graph.bounded_refs.is_empty() {
        return TargetCacheSummary {
            bounded_ok: TargetCacheability::Cacheable,
            cardinality_slots: graph.cardinality_slots,
        };
    }
    register_condition_equality_deps(conditions, &mut graph);
    let unavail = compute_unavailable_slots(owner_set, &graph);
    if check_bounded_refs_available(&graph.bounded_refs, &graph.inner_slots, &unavail)
        == TargetCacheability::Uncacheable
    {
        return TargetCacheSummary {
            bounded_ok: TargetCacheability::Uncacheable,
            cardinality_slots: graph.cardinality_slots,
        };
    }
    let mut vals = Vec::new();
    let mut slots = Vec::new();
    for cond in conditions {
        if condition_links_bounded_and_unavail(
            cond,
            &graph.inner_slots,
            &graph.bounded_slots,
            &unavail,
            &mut vals,
            &mut slots,
        ) == TargetCacheability::Uncacheable
        {
            return TargetCacheSummary {
                bounded_ok: TargetCacheability::Uncacheable,
                cardinality_slots: graph.cardinality_slots,
            };
        }
    }
    TargetCacheSummary {
        bounded_ok: TargetCacheability::Cacheable,
        cardinality_slots: graph.cardinality_slots,
    }
}

/// Record all inline `StructuralTest::Join` target slots on `shape` into `out`.
fn collect_shape_bounded_joins(shape: &StructuralMatch, out: &mut Vec<Count>) {
    for test in &shape.tests {
        if let StructuralTest::Join { other_slot, .. } = test {
            out.push(*other_slot);
        }
    }
}

/// Whether `sibling` resolves to `target`'s own whole root capture (making the key `KeyedRoot`).
pub(super) fn classify_key_target(target: &StructuralMatch, sibling: Count) -> RootKeyTarget {
    let has_capture_group = target
        .tests
        .iter()
        .any(|test| matches!(test, StructuralTest::Capture(_)));
    if has_capture_group {
        return RootKeyTarget::Nested;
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
