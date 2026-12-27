//! Linear-time cacheability analysis for `KeyedNested` descendant edge key inference.

mod build;
mod dsu;
mod taint;

use self::build::{build_cache_scan_graph, link_condition_equality_slots, propagate_producer_refs};
use self::taint::{NextSlot, TaintClosure};
use super::super::super::types::{
    CaptureMode, Comparison, MatchCondition, MatchValue, Seal, Series, StructuralMatch,
    StructuralTest,
};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_table::table::types::Count;

/// Sentinel index marking the end of an intrusive linked list in `producer_ref_nodes`.
const REF_NONE: usize = usize::MAX;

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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TargetCacheability {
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

/// Capture slot bound directly on a `StructuralMatch` node.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ShapeSlot {
    /// Shape does not bind a capture slot.
    None,
    /// Shape binds this capture slot ordinal.
    Slot(Count),
}

/// Extract the capture slot bound directly on `shape`.
pub(super) const fn shape_capture_slot(shape: &StructuralMatch) -> ShapeSlot {
    match shape.capture {
        CaptureMode::Project => ShapeSlot::Slot(Count(0)),
        CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => ShapeSlot::Slot(slot),
        CaptureMode::Local => ShapeSlot::None,
    }
}

/// Summary of `KeyedNested` cacheability across a descendant target.
pub(super) struct TargetCacheSummary {
    /// Whether bounded quantifiers in `target` are free of outer/skipped-producer dependencies.
    pub(super) bounded_ok: TargetCacheability,
    /// Slots bound inside `Count` or `MoreThan` cardinality sub-edges (unsafe as `KeyedNested` siblings).
    pub(super) cardinality_slots: FxHashSet<Count>,
    /// Number of shapes visited while building the cache scan graph.
    pub(super) visits: usize,
}

/// Contiguous slice range inside `CacheScanGraph::slot_bind_data` for one inner capture slot.
#[derive(Clone, Copy)]
struct SliceSpan {
    /// Start index into `slot_bind_data`.
    start: usize,
    /// Number of ascending preorder keyable edge IDs for this slot.
    len: usize,
}

/// Intrusive linked-slab node recording one `(producer -> edge_node)` equality dependency.
#[derive(Clone, Copy)]
struct RefNode {
    /// Keyable edge node ID whose subtree references the producer slot.
    edge_node: usize,
    /// Next node index in `CacheScanGraph::producer_ref_nodes`, or `REF_NONE`.
    next: usize,
}

/// One node in the linear-size tree of `Unbounded` keyable inner edges inside `target`.
///
/// Node `0` is the synthetic root representing `target` itself; nodes `1..` are keyable inner edges
/// numbered in exact DFS preorder so `[id, tout)` is the Euler-tour interval of that edge's subtree.
struct KeyableEdgeNode {
    /// Nearest enclosing `Unbounded` keyable edge (`0` for top-level keyable edges).
    parent: usize,
    /// Exclusive end of this edge's keyable-edge preorder interval `[id, tout)`.
    tout: usize,
    /// Direct child `Unbounded` keyable edges nested inside this edge.
    children: Vec<usize>,
    /// Capture slots bound directly inside this edge (not inside any child keyable edge).
    direct_bound_slots: Vec<Count>,
}

impl KeyableEdgeNode {
    /// Construct an empty keyable edge node with parent `parent` and initial interval end `tout`.
    const fn empty(parent: usize, tout: usize) -> Self {
        Self {
            parent,
            tout,
            children: Vec::new(),
            direct_bound_slots: Vec::new(),
        }
    }
}

/// Single-pass O(M) graph of slots, bounded references, and keyable inner edges within a target.
struct CacheScanGraph {
    /// All positively bound slots inside `target`.
    inner_slots: FxHashSet<Count>,
    /// Slots bound under a bounded quantifier (`First`, `Last`, `Count`, `MoreThan`).
    bounded_slots: FxHashSet<Count>,
    /// Slots bound under a cardinality quantifier (`Count`, `MoreThan`).
    cardinality_slots: FxHashSet<Count>,
    /// All slots referenced by joins or edge keys inside any bounded quantifier scope.
    bounded_refs: Vec<Count>,
    /// Preorder tree of `Unbounded` keyable edges (`edges[0]` is the synthetic root).
    edges: Vec<KeyableEdgeNode>,
    /// Flat CSR range metadata for keyable edge nodes directly binding each inner slot.
    slot_bind_ranges: FxHashMap<Count, SliceSpan>,
    /// Flat CSR array of ascending preorder keyable edge node IDs.
    slot_bind_data: Vec<usize>,
    /// Flat intrusive linked-list head index into `producer_ref_nodes` per producer slot.
    producer_ref_heads: FxHashMap<Count, usize>,
    /// Contiguous intrusive-list slab of `(edge_node, next)` producer references.
    producer_ref_nodes: Vec<RefNode>,
    /// Deterministic insertion order of distinct producer slots in `producer_ref_heads`.
    producer_order: Vec<Count>,
}

impl CacheScanGraph {
    /// Record that `edge_node` (or one of its descendants) references `producer` in an equality.
    fn push_producer_ref(&mut self, producer: Count, edge_node: usize) {
        let next = if let Some(&head) = self.producer_ref_heads.get(&producer) {
            head
        } else {
            self.producer_order.push(producer);
            REF_NONE
        };
        let node_idx = self.producer_ref_nodes.len();
        self.producer_ref_nodes.push(RefNode { edge_node, next });
        self.producer_ref_heads.extend([(producer, node_idx)]);
    }

    /// Link every non-`consumer` producer in `slots` to all edge nodes in `span`.
    fn link_consumer_span(&mut self, consumer: Count, span: SliceSpan, slots: &[Count]) {
        let end = span.start.saturating_add(span.len);
        for &producer in slots {
            if producer != consumer {
                self.push_span_refs(producer, span.start, end);
            }
        }
    }

    /// Push all edge nodes in `self.slot_bind_data[start..end]` as references of `producer`.
    fn push_span_refs(&mut self, producer: Count, start: usize, end: usize) {
        let mut pos = start;
        while pos < end {
            if let Some(&edge_node) = self.slot_bind_data.get(pos) {
                self.push_producer_ref(producer, edge_node);
            }
            pos += 1_usize;
        }
    }

    /// Borrow the ascending preorder slice of keyable edge nodes directly binding `slot`.
    fn bind_edges_of(&self, slot: Count) -> &[usize] {
        let Some(&span) = self.slot_bind_ranges.get(&slot) else {
            return &[];
        };
        let end = span.start.saturating_add(span.len);
        let Some(slice) = self.slot_bind_data.get(span.start..end) else {
            return &[];
        };
        slice
    }

    /// Return `SeenRef::Yes` if keyable edge `edge_node` binds `slot` anywhere in its subtree in O(log B).
    fn edge_binds_slot(&self, edge_node: usize, slot: Count) -> SeenRef {
        let Some(node) = self.edges.get(edge_node) else {
            return SeenRef::No;
        };
        let binds = self.bind_edges_of(slot);
        if binds.is_empty() {
            return SeenRef::No;
        }
        let pos = binds.partition_point(|&bind_edge| bind_edge < edge_node);
        if binds
            .get(pos)
            .is_some_and(|&bind_edge| bind_edge < node.tout)
        {
            SeenRef::Yes
        } else {
            SeenRef::No
        }
    }

    /// Link top-level equality `MatchCondition`s into `producer_ref_heads`/`producer_ref_nodes`.
    fn register_condition_equality_deps(&mut self, conditions: &[MatchCondition]) {
        let mut scratch = CondSlotScratch::new();
        for cond in conditions {
            if cond.comparison != Comparison::Equal {
                continue;
            }
            scratch.fill(cond);
            link_condition_equality_slots(self, &scratch.slots);
        }
    }

    /// Propagate outer/skipped-producer slots transitively in O((M + R) alpha(M)) via FIFO BFS + DSU.
    fn compute_unavailable_slots(&self, owner_set: &FxHashSet<Count>) -> FxHashSet<Count> {
        let mut closure = TaintClosure::new(owner_set, self);
        while let NextSlot::Slot(slot) = closure.pop_slot() {
            propagate_producer_refs(self, &mut closure, slot);
            closure.drain_tainted_edges(self);
        }
        closure.into_unavail_set()
    }
}

/// Reusable scratch buffers collecting every capture slot referenced inside a `MatchCondition`.
struct CondSlotScratch<'a> {
    /// Traversal stack of `MatchValue` references.
    vals: Vec<&'a MatchValue>,
    /// Collected capture slots for the active condition.
    slots: Vec<Count>,
}

impl<'a> CondSlotScratch<'a> {
    /// Create empty pre-sized scratch buffers.
    fn new() -> Self {
        Self {
            vals: Vec::with_capacity(8_usize),
            slots: Vec::with_capacity(8_usize),
        }
    }

    /// Populate `self.slots` with every capture slot referenced inside `cond`.
    fn fill(&mut self, cond: &'a MatchCondition) {
        self.vals.clear();
        self.vals.shrink_to(64_usize);
        self.slots.clear();
        self.slots.shrink_to(64_usize);
        self.vals.push(&cond.left);
        self.vals.push(&cond.right);
        while let Some(val) = self.vals.pop() {
            match val {
                MatchValue::Read(slot, _)
                | MatchValue::LeadingGap(slot)
                | MatchValue::TrailingGap(slot)
                | MatchValue::AncestorCount(slot, _)
                | MatchValue::ChildCount(slot, _) => self.slots.push(*slot),
                MatchValue::Between(lhs, rhs) => {
                    self.slots.push(*lhs);
                    self.slots.push(*rhs);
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
                | MatchValue::DistinctCount(Series::Value(inner)) => self.vals.push(inner),
                MatchValue::Tuple(items) => self.vals.extend(items.iter()),
                MatchValue::Concat(lhs, rhs)
                | MatchValue::Add(lhs, rhs)
                | MatchValue::Subtract(lhs, rhs) => {
                    self.vals.push(lhs);
                    self.vals.push(rhs);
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

    /// Return `Uncacheable` if `cond` links both a bounded inner slot and an unavailable slot.
    fn check_condition_links(
        &mut self,
        cond: &'a MatchCondition,
        graph: &CacheScanGraph,
        unavail_set: &FxHashSet<Count>,
    ) -> TargetCacheability {
        self.fill(cond);
        let mut touches_bounded = SeenRef::No;
        let mut touches_unavail = SeenRef::No;
        for slot in &self.slots {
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
}

/// Return `Uncacheable` if any bounded-scope reference reads an outer or unavailable slot.
fn check_bounded_refs_available(
    bounded_refs: &[Count],
    inner_slots: &FxHashSet<Count>,
    unavail_set: &FxHashSet<Count>,
) -> TargetCacheability {
    for slot in bounded_refs {
        if !inner_slots.contains(slot) || unavail_set.contains(slot) {
            return TargetCacheability::Uncacheable;
        }
    }
    TargetCacheability::Cacheable
}

/// Analyze whether `target` can safely build a cacheable `KeyedNested` descendant index in O(M) time.
pub(super) fn analyze_nested_desc_cacheability(
    target: &StructuralMatch,
    owner_set: &FxHashSet<Count>,
    conditions: &[MatchCondition],
) -> TargetCacheSummary {
    let (mut graph, visits) = build_cache_scan_graph(target);
    if graph.bounded_slots.is_empty() && graph.bounded_refs.is_empty() {
        return TargetCacheSummary {
            bounded_ok: TargetCacheability::Cacheable,
            cardinality_slots: graph.cardinality_slots,
            visits,
        };
    }
    graph.register_condition_equality_deps(conditions);
    let unavail_set = graph.compute_unavailable_slots(owner_set);
    if check_bounded_refs_available(&graph.bounded_refs, &graph.inner_slots, &unavail_set)
        == TargetCacheability::Uncacheable
    {
        return TargetCacheSummary {
            bounded_ok: TargetCacheability::Uncacheable,
            cardinality_slots: graph.cardinality_slots,
            visits,
        };
    }
    let mut scratch = CondSlotScratch::new();
    for cond in conditions {
        if scratch.check_condition_links(cond, &graph, &unavail_set)
            == TargetCacheability::Uncacheable
        {
            return TargetCacheSummary {
                bounded_ok: TargetCacheability::Uncacheable,
                cardinality_slots: graph.cardinality_slots,
                visits,
            };
        }
    }
    TargetCacheSummary {
        bounded_ok: TargetCacheability::Cacheable,
        cardinality_slots: graph.cardinality_slots,
        visits,
    }
}

/// Whether `sibling` resolves to `target`'s own whole root capture (making the key `KeyedRoot`).
pub(super) fn classify_key_target(target: &StructuralMatch, sibling: Count) -> RootKeyTarget {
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
