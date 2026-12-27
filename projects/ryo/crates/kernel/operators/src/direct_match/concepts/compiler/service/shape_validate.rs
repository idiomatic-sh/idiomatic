//! Structural shape capture validation and dependency-preserving edge ordering.

use super::super::types::SlotCapabilityDomain;
use super::super::types::local::{EdgeSlot, ValidateEdgeKey};
use super::classify;
use crate::direct_match::concepts::vm_ir::schema::CapturePattern;
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::internal::{CompiledEdge, CompiledShape};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{FieldCode, Flag, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, EdgeKey, EdgePath, MatchElement, MatchProperty, Navigation, Seal, StructuralMatch,
    WrapperField,
};
use ryo_relations::description::types::{
    FieldMultiplicity, MultiValuedFields, PropertySupport, ProviderCapabilities, SyntaxPropertyMask,
};
use ryo_table::table::types::Count;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};
use std::mem;

/// Classify `(element, kinds)` into its provider capability validation domain.
pub(super) fn classify_element_domain(
    element: MatchElement,
    kinds: &[KindBits],
    node_kinds: KindMask,
) -> SlotCapabilityDomain {
    match element {
        MatchElement::Token => SlotCapabilityDomain::Token,
        MatchElement::Node | MatchElement::Line | MatchElement::File => SlotCapabilityDomain::Node,
        MatchElement::Element => {
            if kinds.is_empty() {
                return SlotCapabilityDomain::Mixed;
            }
            let mut all_nodes = true;
            let mut all_tokens = true;
            for &kind in kinds {
                if node_kinds[kind] == Flag::Raised {
                    all_tokens = false;
                } else {
                    all_nodes = false;
                }
            }
            if all_nodes {
                SlotCapabilityDomain::Node
            } else if all_tokens {
                SlotCapabilityDomain::Token
            } else {
                SlotCapabilityDomain::Mixed
            }
        }
    }
}

/// Pre-collect the capability domain of every capture slot bound inside `shape`.
pub(super) fn collect_slot_domains(
    shape: &StructuralMatch,
    node_kinds: KindMask,
    out: &mut BTreeMap<Count, SlotCapabilityDomain>,
) {
    let mut stack = vec![shape];
    while let Some(cur) = stack.pop() {
        let domain = classify_element_domain(cur.element, &cur.kinds, node_kinds);
        let slot_opt = match cur.capture {
            CaptureMode::Project => Some(Count(0)),
            CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => Some(slot),
            CaptureMode::Local => None,
        };
        if let Some(slot) = slot_opt {
            if let Some(prev) = out.get_mut(&slot) {
                if *prev != domain {
                    *prev = SlotCapabilityDomain::Mixed;
                }
            } else {
                out.extend([(slot, domain)]);
            }
        }
        stack.extend(cur.edges.iter().rev().map(|edge| &edge.target));
    }
}

/// Enforce compile-time provider capability support for `property` against `supported`.
#[inline]
pub(super) fn require_property_supported(
    supported: SyntaxPropertyMask,
    property: SyntaxProperty,
) -> Result<(), DirectCompileError> {
    if supported.support(property) == PropertySupport::Unsupported {
        return Err(DirectCompileError::UnsupportedProperty(property));
    }
    Ok(())
}

/// Enforce domain-specific provider capability support for `property`.
pub(super) fn require_domain_property_supported(
    capabilities: ProviderCapabilities,
    domain: SlotCapabilityDomain,
    property: SyntaxProperty,
) -> Result<(), DirectCompileError> {
    match domain {
        SlotCapabilityDomain::Token => {
            require_property_supported(capabilities.token_properties, property)
        }
        SlotCapabilityDomain::Node => {
            require_property_supported(capabilities.supported_properties, property)
        }
        SlotCapabilityDomain::Mixed => {
            require_property_supported(capabilities.supported_properties, property)?;
            require_property_supported(capabilities.token_properties, property)
        }
    }
}

/// Enforce element-specific provider capability support for `property` on `(element, kinds)`.
pub(super) fn require_element_property_supported(
    capabilities: ProviderCapabilities,
    element: MatchElement,
    kinds: &[KindBits],
    node_kinds: KindMask,
    property: SyntaxProperty,
) -> Result<(), DirectCompileError> {
    let domain = classify_element_domain(element, kinds, node_kinds);
    require_domain_property_supported(capabilities, domain, property)
}

/// Upper bound on capture rows emitted by a lowered structural subtree for one matched owner.
#[derive(Clone, Copy, PartialEq, Eq)]
enum RowCardinality {
    /// Produces at most one binding row per matched element.
    AtMostOne,
    /// May produce multiple binding rows per matched element.
    Unbounded,
}

/// Returns [`Flag::Raised`] if `shape` positively binds at least one capture outside `key_only`.
pub(super) fn shape_has_exported_capture(
    shape: &CompiledShape,
    key_only: &FxHashSet<Count>,
) -> Flag {
    let mut stack = vec![shape];
    while let Some(cur) = stack.pop() {
        let exported = match cur.capture {
            CaptureMode::Project => true,
            CaptureMode::Operand(slot) => !key_only.contains(&slot),
            CaptureMode::Local | CaptureMode::KeyOnly(_) => false,
        };
        if exported {
            return Flag::Raised;
        }
        stack.extend(
            cur.edges
                .iter()
                .filter(|edge| classify::bind_seal(edge.seal) == Flag::Raised)
                .map(|edge| &edge.target),
        );
    }
    Flag::Lowered
}

/// Validates an edge key's property domain and owner availability before descending into `edge.target`.
fn validate_edge_key_entry(
    edge: &CompiledEdge,
    avail: &BTreeSet<Count>,
) -> Result<(), DirectCompileError> {
    let EdgeKey::Equal {
        owner, property, ..
    } = edge.key
    else {
        return Ok(());
    };
    if edge.navigation == Navigation::Descendant
        && (property == MatchProperty::FieldIndex || edge.target.element != MatchElement::Node)
    {
        return Err(DirectCompileError::CyclicEdgeKey);
    }
    let ok_prop = matches!(
        property,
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
                    | SyntaxProperty::ConstantKey
            )
    );
    if !ok_prop || !avail.contains(&owner) {
        return Err(DirectCompileError::CyclicEdgeKey);
    }
    Ok(())
}

/// Returns whether navigating `edge` can produce multiple candidate nodes under `multi_valued_fields`.
fn edge_fans_out(edge: &CompiledEdge, multi_valued_fields: MultiValuedFields) -> Flag {
    let mut through_fans_out = false;
    match &edge.through {
        EdgePath::Direct | EdgePath::Outside(_) => {}
        EdgePath::Through(wrapper) => {
            through_fans_out =
                multi_valued_fields.multiplicity(wrapper.field) == FieldMultiplicity::Multiple;
        }
        EdgePath::ThroughAny(branches) => {
            for wrapper in branches {
                let multi = match wrapper.field {
                    WrapperField::Any => true,
                    WrapperField::Field(field) => {
                        multi_valued_fields.multiplicity(field) == FieldMultiplicity::Multiple
                    }
                };
                if multi {
                    through_fans_out = true;
                    break;
                }
            }
        }
    }
    let is_multi_field = matches!(
        edge.navigation,
        Navigation::Field(field)
            if multi_valued_fields.multiplicity(field) == FieldMultiplicity::Multiple
    );
    let fans = matches!(
        edge.navigation,
        Navigation::Descendant
            | Navigation::Child
            | Navigation::After
            | Navigation::Before
            | Navigation::Ancestor
    ) || through_fans_out
        || is_multi_field;
    if fans { Flag::Raised } else { Flag::Lowered }
}

/// Active stack frame for iterative structural shape validation.
struct ValidateFrame<'a> {
    /// Compiled shape currently being validated.
    shape: &'a CompiledShape,
    /// Next outgoing edge index to validate.
    edge_idx: usize,
    /// Unique identifier for keying per-frame streaming field checks.
    frame_id: usize,
    /// Accumulated upper-bound row cardinality for `shape`.
    cardinality: RowCardinality,
    /// Whether `shape` exports any non-key-only capture slot.
    has_exported_cap: Flag,
    /// Count of unbounded unkeyed streaming axes seen on `shape`.
    unbounded_axes: usize,
    /// Saved undo-log length for `seen` before descending into the current edge.
    child_seen_save: usize,
    /// Saved undo-log length for `avail` before descending into the current edge.
    child_avail_save: usize,
}

/// Single-pass iterative validator verifying capture uniqueness, edge keys, and bounded scans.
struct ShapeValidator<'a> {
    /// Currently live bound slots along active binding paths.
    seen: &'a mut BTreeSet<Count>,
    /// Undo log of insertions into `seen` for non-binding branch rollback.
    seen_log: Vec<Count>,
    /// Maps each live bound slot to its index in `seen_log` for O(1) subtree-binding checks.
    bound_at_idx: FxHashMap<Count, usize>,
    /// Slots available as keyed-edge owners at the current traversal point.
    avail: BTreeSet<Count>,
    /// Undo log of insertions into `avail` for non-binding branch rollback.
    avail_log: Vec<Count>,
    /// Streaming single-valued field axes already used per frame.
    streaming_fields: FxHashSet<(usize, FieldCode)>,
    /// Grammar field multiplicity metadata.
    multi_valued_fields: MultiValuedFields,
    /// Key-only capture slots that do not export rows.
    key_only: &'a FxHashSet<Count>,
    /// Monotonic frame identifier counter.
    next_frame_id: usize,
}

impl<'a> ShapeValidator<'a> {
    /// Creates a validator initialized with caller-owned `seen` and metadata.
    fn new(
        seen: &'a mut BTreeSet<Count>,
        multi_valued_fields: MultiValuedFields,
        key_only: &'a FxHashSet<Count>,
    ) -> Self {
        Self {
            seen,
            seen_log: Vec::with_capacity(8),
            bound_at_idx: FxHashMap::default(),
            avail: BTreeSet::new(),
            avail_log: Vec::with_capacity(8),
            streaming_fields: FxHashSet::default(),
            multi_valued_fields,
            key_only,
            next_frame_id: 0,
        }
    }

    /// Registers a shape's capture binding and initializes its validation frame.
    fn enter_frame<'s>(
        &mut self,
        shape: &'s CompiledShape,
    ) -> Result<ValidateFrame<'s>, DirectCompileError> {
        let frame_id = self.next_frame_id;
        self.next_frame_id += 1;
        let slot = match shape.capture {
            CaptureMode::Project => Some(Count(0)),
            CaptureMode::Operand(Count(0)) | CaptureMode::KeyOnly(Count(0)) => {
                return Err(DirectCompileError::InvalidCapture);
            }
            CaptureMode::Operand(operand) | CaptureMode::KeyOnly(operand) => Some(operand),
            CaptureMode::Local => None,
        };
        let has_exported_cap = match slot {
            Some(bound_slot) => {
                if !self.seen.insert(bound_slot) {
                    return Err(DirectCompileError::InvalidCapture);
                }
                let log_idx = self.seen_log.len();
                self.seen_log.push(bound_slot);
                self.bound_at_idx.extend([(bound_slot, log_idx)]);
                if self.avail.insert(bound_slot) {
                    self.avail_log.push(bound_slot);
                }
                if self.key_only.contains(&bound_slot) {
                    Flag::Lowered
                } else {
                    Flag::Raised
                }
            }
            None => Flag::Lowered,
        };
        let cardinality = if matches!(shape.capture_pattern, CapturePattern::Group(_)) {
            RowCardinality::Unbounded
        } else {
            RowCardinality::AtMostOne
        };
        Ok(ValidateFrame {
            shape,
            edge_idx: 0,
            frame_id,
            cardinality,
            has_exported_cap,
            unbounded_axes: 0,
            child_seen_save: 0,
            child_avail_save: 0,
        })
    }

    /// Validates keyed-edge sibling binding, rolls back non-binding branches, and checks fanout.
    fn finish_edge(
        &mut self,
        edge: &CompiledEdge,
        finished: &ValidateFrame<'_>,
        parent: &mut ValidateFrame<'_>,
    ) -> Result<(), DirectCompileError> {
        if let EdgeKey::Equal { sibling, .. } = edge.key {
            let bound_inside = match self.bound_at_idx.get(&sibling) {
                Some(&idx) => idx >= parent.child_seen_save,
                None => false,
            };
            if !bound_inside {
                return Err(DirectCompileError::CyclicEdgeKey);
            }
        }
        if classify::bind_seal(edge.seal) == Flag::Lowered {
            for slot in self.seen_log.drain(parent.child_seen_save..) {
                if !self.seen.remove(&slot) || self.bound_at_idx.remove(&slot).is_none() {
                    return Err(DirectCompileError::InvalidCapture);
                }
            }
            for slot in self.avail_log.drain(parent.child_avail_save..) {
                if !self.avail.remove(&slot) {
                    return Err(DirectCompileError::InvalidCapture);
                }
            }
        }
        let fans_out = edge_fans_out(edge, self.multi_valued_fields) == Flag::Raised;
        let is_unkeyed_stream = classify::bind_seal(edge.seal) == Flag::Raised
            && matches!(edge.seal, Seal::Exists | Seal::MoreThan(_))
            && finished.has_exported_cap == Flag::Raised
            && edge.key == EdgeKey::Unkeyed;
        if is_unkeyed_stream {
            if fans_out || finished.cardinality == RowCardinality::Unbounded {
                parent.unbounded_axes += 1;
                if parent.unbounded_axes >= 2 {
                    return Err(DirectCompileError::CartesianDescendantScan);
                }
            } else if let Navigation::Field(field) = edge.navigation {
                if !self.streaming_fields.insert((parent.frame_id, field)) {
                    return Err(DirectCompileError::CartesianDescendantScan);
                }
            } else {
                // Single-candidate axes with at-most-one child cardinality do not multiply rows.
            }
        }
        if edge.seal != Seal::Absent {
            if finished.has_exported_cap == Flag::Raised {
                parent.has_exported_cap = Flag::Raised;
            }
            if finished.cardinality == RowCardinality::Unbounded
                || (matches!(edge.seal, Seal::Exists | Seal::MoreThan(_))
                    && fans_out
                    && finished.has_exported_cap == Flag::Raised)
            {
                parent.cardinality = RowCardinality::Unbounded;
            }
        }
        Ok(())
    }
}

/// Validates unique slot bindings, keyed edge properties, and bounded Stage-1 axis scans.
pub(super) fn validate_shape(
    shape: &CompiledShape,
    seen: &mut BTreeSet<Count>,
    multi_valued_fields: MultiValuedFields,
    key_only: &FxHashSet<Count>,
) -> Result<(), DirectCompileError> {
    let mut validator = ShapeValidator::new(seen, multi_valued_fields, key_only);
    let root_frame = validator.enter_frame(shape)?;
    let mut stack = vec![root_frame];
    while let Some(frame) = stack.last_mut() {
        if let Some(edge) = frame.shape.edges.get(frame.edge_idx) {
            validate_edge_key_entry(edge, &validator.avail)?;
            frame.child_seen_save = validator.seen_log.len();
            frame.child_avail_save = validator.avail_log.len();
            let child_frame = validator.enter_frame(&edge.target)?;
            stack.push(child_frame);
        } else if let Some(finished) = stack.pop() {
            if let Some(parent) = stack.last_mut() {
                if let Some(edge) = parent.shape.edges.get(parent.edge_idx) {
                    validator.finish_edge(edge, &finished, parent)?;
                }
                parent.edge_idx += 1;
            }
        } else {
            break;
        }
    }
    Ok(())
}

/// Static policy determining whether validation-time edge ordering preserves capture order.
trait ValidateWindowPolicy {
    /// Returns [`Flag::Raised`] when multiple binding capturing edges must keep relative order.
    fn preserve_captures(edges: &[CompiledEdge]) -> Flag;
}

/// Window-aware validation ordering policy.
struct ValidateWithWindow;

impl ValidateWindowPolicy for ValidateWithWindow {
    fn preserve_captures(edges: &[CompiledEdge]) -> Flag {
        if edges
            .iter()
            .filter(|edge| {
                classify::bind_seal(edge.seal) == Flag::Raised
                    && edge.target.has_captures == Flag::Raised
            })
            .count()
            > 1
        {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
}

/// Free validation ordering policy for clauses without window operators.
struct ValidateWithoutWindow;

impl ValidateWindowPolicy for ValidateWithoutWindow {
    fn preserve_captures(_: &[CompiledEdge]) -> Flag {
        Flag::Lowered
    }
}

/// Returns the static navigation axis priority rank for validation-time edge ordering.
const fn navigation_axis_rank(nav: Navigation) -> usize {
    match nav {
        Navigation::Parent | Navigation::Declaration | Navigation::Shadowed => 0,
        Navigation::Prev | Navigation::Prior | Navigation::Next | Navigation::Leading => 1,
        Navigation::Field(_) => 2,
        Navigation::Child => 3,
        Navigation::Nearest | Navigation::Ancestor => 4,
        Navigation::After | Navigation::Before => 5,
        Navigation::Descendant => 6,
    }
}

/// Static key-builder policy for validation-time topological edge ordering.
trait ValidateKeyPolicy {
    /// Builds the deterministic sort key for edge `idx`.
    fn key_for(idx: usize, edge: &CompiledEdge) -> ValidateEdgeKey;
}

/// Validation key policy that preserves relative order of capturing edges.
struct PreserveCapValidateKey;

impl ValidateKeyPolicy for PreserveCapValidateKey {
    fn key_for(idx: usize, edge: &CompiledEdge) -> ValidateEdgeKey {
        let cap = usize::from(
            classify::bind_seal(edge.seal) == Flag::Raised
                && edge.target.has_captures == Flag::Raised,
        );
        let axis = if cap == 1 {
            usize::MAX
        } else {
            navigation_axis_rank(edge.navigation)
        };
        ValidateEdgeKey {
            cap: Count(cap),
            axis: Count(axis),
            original: Count(idx),
        }
    }
}

/// Validation key policy that orders edges strictly by navigation axis rank.
struct FreeCapValidateKey;

impl ValidateKeyPolicy for FreeCapValidateKey {
    fn key_for(idx: usize, edge: &CompiledEdge) -> ValidateEdgeKey {
        ValidateEdgeKey {
            cap: Count(0),
            axis: Count(navigation_axis_rank(edge.navigation)),
            original: Count(idx),
        }
    }
}

/// Builds static validation ordering keys for all edges under policy `K`.
fn build_validate_keys<K>(edges: &[CompiledEdge]) -> Vec<ValidateEdgeKey>
where
    K: ValidateKeyPolicy,
{
    edges
        .iter()
        .enumerate()
        .map(|(idx, edge)| K::key_for(idx, edge))
        .collect()
}

/// Stateful topological sorter ordering sibling edges so keyed-edge owners precede dependents.
struct EdgeTopoOrderer {
    /// Flat sorted index of `(bound_slot, producer_edge_idx)` pairs.
    producers: Vec<(Count, usize)>,
    /// Flat list of `(dependent_edge_idx, required_owner_slot)` pairs.
    owner_reqs: Vec<(usize, Count)>,
    /// Adjacency lists from producer edge index to dependent edge indices.
    dependents: Vec<Vec<usize>>,
    /// Remaining unsatisfied predecessor count per edge index.
    in_degree: Vec<usize>,
    /// Reusable deduplication set for predecessor edges of the current edge.
    seen_preds: FxHashSet<usize>,
    /// Reusable scratch set of slots bound along binding-seal paths in one edge target.
    bound_scratch: FxHashSet<Count>,
    /// Reusable scratch set of external owner slots referenced in one edge subtree.
    owners_scratch: FxHashSet<Count>,
    /// Min-heap of ready edges ordered by deterministic validation key.
    ready: BinaryHeap<Reverse<ValidateEdgeKey>>,
}

impl EdgeTopoOrderer {
    /// Creates topological ordering state sized for `edge_count` sibling edges.
    fn new(edge_count: usize) -> Self {
        Self {
            producers: Vec::with_capacity(edge_count),
            owner_reqs: Vec::with_capacity(edge_count),
            dependents: vec![Vec::new(); edge_count],
            in_degree: vec![0_usize; edge_count],
            seen_preds: FxHashSet::default(),
            bound_scratch: FxHashSet::default(),
            owners_scratch: FxHashSet::default(),
            ready: BinaryHeap::with_capacity(edge_count),
        }
    }

    /// Collects bound slots and external owner dependencies for edge `idx`.
    fn collect_edge_deps(
        &mut self,
        idx: usize,
        edge: &CompiledEdge,
    ) -> Result<(), DirectCompileError> {
        const RETAIN_CAP: usize = 64;
        self.bound_scratch.clear();
        if self.bound_scratch.capacity() > RETAIN_CAP {
            self.bound_scratch.shrink_to(RETAIN_CAP);
        }
        self.owners_scratch.clear();
        if self.owners_scratch.capacity() > RETAIN_CAP {
            self.owners_scratch.shrink_to(RETAIN_CAP);
        }
        let binds_edge = classify::bind_seal(edge.seal) == Flag::Raised;
        let mut shape_stack = vec![&edge.target];
        while let Some(cur) = shape_stack.pop() {
            let bound_slot = match cur.capture {
                CaptureMode::Project => Some(Count(0)),
                CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => Some(slot),
                CaptureMode::Local => None,
            };
            if let Some(slot) = bound_slot
                && self.bound_scratch.insert(slot)
                && binds_edge
            {
                self.producers.push((slot, idx));
            }
            shape_stack.extend(
                cur.edges
                    .iter()
                    .filter(|sub| classify::bind_seal(sub.seal) == Flag::Raised)
                    .map(|sub| &sub.target),
            );
        }
        if let EdgeKey::Equal { owner, .. } = edge.key
            && self.bound_scratch.contains(&owner)
        {
            return Err(DirectCompileError::CyclicEdgeKey);
        }
        if !binds_edge {
            self.bound_scratch.clear();
            if self.bound_scratch.capacity() > RETAIN_CAP {
                self.bound_scratch.shrink_to(RETAIN_CAP);
            }
        }
        let mut edge_stack = vec![edge];
        while let Some(cur) = edge_stack.pop() {
            if let EdgeKey::Equal { owner, .. } = cur.key
                && !self.bound_scratch.contains(&owner)
                && self.owners_scratch.insert(owner)
            {
                self.owner_reqs.push((idx, owner));
            }
            edge_stack.extend(cur.target.edges.iter());
        }
        if let EdgeKey::Equal { owner, .. } = edge.key
            && self.owners_scratch.insert(owner)
        {
            self.owner_reqs.push((idx, owner));
        }
        Ok(())
    }

    /// Links all producer edges exporting `owner` as predecessors of `idx` (bounded by sibling count).
    fn link_owner_producers(&mut self, idx: usize, owner: Count) {
        let start = self.producers.partition_point(|&(slot, _)| slot < owner);
        let Some(tail) = self.producers.get(start..) else {
            return;
        };
        for &(slot, pred) in tail {
            if slot != owner {
                break;
            }
            if pred != idx && self.seen_preds.insert(pred) {
                if let Some(list) = self.dependents.get_mut(pred) {
                    list.push(idx);
                }
                if let Some(deg) = self.in_degree.get_mut(idx) {
                    *deg += 1;
                }
            }
        }
    }

    /// Links unique predecessor edges for every recorded `(idx, owner)` dependency.
    fn link_all_predecessors(&mut self) {
        const RETAIN_CAP: usize = 64;
        self.producers.sort_unstable();
        self.owner_reqs.sort_unstable_by_key(|&(idx, _)| idx);
        let mut cur_idx = usize::MAX;
        for i in 0..self.owner_reqs.len() {
            let Some(&(idx, owner)) = self.owner_reqs.get(i) else {
                continue;
            };
            if idx != cur_idx {
                cur_idx = idx;
                self.seen_preds.clear();
                if self.seen_preds.capacity() > RETAIN_CAP {
                    self.seen_preds.shrink_to(RETAIN_CAP);
                }
            }
            self.link_owner_producers(idx, owner);
        }
    }

    /// Decrements dependent in-degrees after placing `chosen` and pushes newly ready edges.
    fn release_dependents(&mut self, chosen: usize, keys: &[ValidateEdgeKey]) {
        let Some(list) = self.dependents.get(chosen) else {
            return;
        };
        for &dep in list {
            if let Some(deg) = self.in_degree.get_mut(dep) {
                *deg = deg.saturating_sub(1);
                if *deg == 0
                    && let Some(&key) = keys.get(dep)
                {
                    self.ready.push(Reverse(key));
                }
            }
        }
    }

    /// Topologically orders `edges` under policy `P` so keyed-edge owners are bound before dependents.
    fn order_edges<P>(edges: &mut Vec<CompiledEdge>) -> Result<(), DirectCompileError>
    where
        P: ValidateWindowPolicy,
    {
        let edge_count = edges.len();
        let mut state = Self::new(edge_count);
        for (idx, edge) in edges.iter().enumerate() {
            state.collect_edge_deps(idx, edge)?;
        }
        if edge_count <= 1 {
            return Ok(());
        }
        let keys = if P::preserve_captures(edges) == Flag::Raised {
            build_validate_keys::<PreserveCapValidateKey>(edges)
        } else {
            build_validate_keys::<FreeCapValidateKey>(edges)
        };
        state.link_all_predecessors();
        for (idx, &deg) in state.in_degree.iter().enumerate() {
            if deg == 0
                && let Some(&key) = keys.get(idx)
            {
                state.ready.push(Reverse(key));
            }
        }
        let mut order = Vec::with_capacity(edge_count);
        while let Some(Reverse(key)) = state.ready.pop() {
            let chosen = key.original.0;
            order.push(chosen);
            state.release_dependents(chosen, &keys);
        }
        if order.len() != edge_count {
            return Err(DirectCompileError::CyclicEdgeKey);
        }
        let mut tmp: Vec<EdgeSlot> = edges
            .drain(..)
            .map(|edge| EdgeSlot::Edge(Box::new(edge)))
            .collect();
        for idx in order {
            if let Some(slot) = tmp.get_mut(idx)
                && let EdgeSlot::Edge(edge) = mem::replace(slot, EdgeSlot::Empty)
            {
                edges.push(*edge);
            }
        }
        Ok(())
    }
}

/// Topologically orders `edges` while preserving window-sensitive capture order.
pub(super) fn order_edges_with_window(
    edges: &mut Vec<CompiledEdge>,
) -> Result<(), DirectCompileError> {
    EdgeTopoOrderer::order_edges::<ValidateWithWindow>(edges)
}

/// Topologically orders `edges` without window-order capture constraints.
pub(super) fn order_edges_without_window(
    edges: &mut Vec<CompiledEdge>,
) -> Result<(), DirectCompileError> {
    EdgeTopoOrderer::order_edges::<ValidateWithoutWindow>(edges)
}
