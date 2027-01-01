//! Structural shape capture validation and dependency-preserving edge ordering.

use super::super::types::EdgeTopoWalkScratch;
use super::classify;
use crate::direct_match::concepts::compiler_shape::constants::RETAIN_CAP_MEDIUM;
use crate::direct_match::concepts::compiler_shape::schema::{
    EdgeOwnerReq, EdgeSlot, EdgeTopoState, FrameFieldKey, ShapeRowCardinality, SlotProducer,
    ValidateEdgeKey, ValidateFrame, ValidateState,
};
use crate::direct_match::concepts::compiler_shape::types::SlotCapabilityDomain;
use crate::direct_match::concepts::program_ir::schema::{CompiledEdge, CompiledShape};
use crate::direct_match::concepts::vm_ir::schema::CapturePattern;
use crate::direct_match::errors::DirectCompileError;
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{Count, Flag, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    BoundWrapperField, CaptureMode, EdgeKey, EdgePath, MatchElement, MatchProperty, Navigation,
    Seal, StructuralMatch,
};
use ryo_relations::description::types::{
    FieldMultiplicity, MultiValuedFields, PropertySupport, ProviderCapabilities, SyntaxPropertyMask,
};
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
    if supported[property] == PropertySupport::Unsupported {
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
            through_fans_out = multi_valued_fields[wrapper.field] == FieldMultiplicity::Multiple;
        }
        EdgePath::ThroughAny(branches) => {
            for wrapper in branches {
                let multi = match wrapper.field {
                    BoundWrapperField::Any => true,
                    BoundWrapperField::Field(field) => {
                        multi_valued_fields[field] == FieldMultiplicity::Multiple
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
            if multi_valued_fields[field] == FieldMultiplicity::Multiple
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

/// Registers a shape's capture binding and pushes its validation frame onto `state.stack`.
pub(super) fn enter_validate_frame<'s>(
    state: &mut ValidateState<'s>,
    shape: &'s CompiledShape,
    key_only: &FxHashSet<Count>,
) -> Result<(), DirectCompileError> {
    let frame_id = state.next_frame_id;
    state.next_frame_id.0 += 1;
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
            if !state.seen.insert(bound_slot) {
                return Err(DirectCompileError::InvalidCapture);
            }
            let log_idx = Count(state.seen_log.len());
            state.seen_log.push(bound_slot);
            state.bound_at_idx.extend([(bound_slot, log_idx)]);
            if state.avail.insert(bound_slot) {
                state.avail_log.push(bound_slot);
            }
            if key_only.contains(&bound_slot) {
                Flag::Lowered
            } else {
                Flag::Raised
            }
        }
        None => Flag::Lowered,
    };
    let cardinality = if matches!(shape.capture_pattern, CapturePattern::Group(_)) {
        ShapeRowCardinality::Unbounded
    } else {
        ShapeRowCardinality::AtMostOne
    };
    state.stack.push(ValidateFrame {
        shape,
        edge_idx: Count(0),
        frame_id,
        cardinality,
        has_exported_cap,
        unbounded_axes: Count(0),
        child_seen_save: Count(0),
        child_avail_save: Count(0),
    });
    Ok(())
}

/// Validates keyed-edge sibling binding, rolls back non-binding branches, and checks fanout.
pub(super) fn finish_validate_edge(
    state: &mut ValidateState<'_>,
    finished: &ValidateFrame<'_>,
) -> Result<(), DirectCompileError> {
    let Some(parent) = state.stack.last_mut() else {
        return Ok(());
    };
    let Some(edge) = parent.shape.edges.get(parent.edge_idx.0) else {
        parent.edge_idx.0 += 1;
        return Ok(());
    };
    if let EdgeKey::Equal { sibling, .. } = edge.key {
        let bound_inside = match state.bound_at_idx.get(&sibling) {
            Some(&idx) => idx.0 >= parent.child_seen_save.0,
            None => false,
        };
        if !bound_inside {
            return Err(DirectCompileError::CyclicEdgeKey);
        }
    }
    if classify::bind_seal(edge.seal) == Flag::Lowered {
        for slot in state.seen_log.drain(parent.child_seen_save.0..) {
            if !state.seen.remove(&slot) || state.bound_at_idx.remove(&slot).is_none() {
                return Err(DirectCompileError::InvalidCapture);
            }
        }
        for slot in state.avail_log.drain(parent.child_avail_save.0..) {
            if !state.avail.remove(&slot) {
                return Err(DirectCompileError::InvalidCapture);
            }
        }
    }
    let fans_out = edge_fans_out(edge, state.multi_valued_fields) == Flag::Raised;
    let is_unkeyed_stream = classify::bind_seal(edge.seal) == Flag::Raised
        && matches!(edge.seal, Seal::Exists | Seal::MoreThan(_))
        && finished.has_exported_cap == Flag::Raised
        && edge.key == EdgeKey::Unkeyed;
    if is_unkeyed_stream {
        if fans_out || finished.cardinality == ShapeRowCardinality::Unbounded {
            parent.unbounded_axes.0 += 1;
            if parent.unbounded_axes.0 >= 2 {
                return Err(DirectCompileError::CartesianDescendantScan);
            }
        } else if let Navigation::Field(field) = edge.navigation {
            let key = FrameFieldKey {
                frame_id: parent.frame_id,
                field,
            };
            if !state.streaming_fields.insert(key) {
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
        if finished.cardinality == ShapeRowCardinality::Unbounded
            || (matches!(edge.seal, Seal::Exists | Seal::MoreThan(_))
                && fans_out
                && finished.has_exported_cap == Flag::Raised)
        {
            parent.cardinality = ShapeRowCardinality::Unbounded;
        }
    }
    parent.edge_idx.0 += 1;
    Ok(())
}

/// Runs the iterative validation loop over `state.stack` starting from `shape`.
pub(super) fn run_validate_shape<'s>(
    state: &mut ValidateState<'s>,
    shape: &'s CompiledShape,
    key_only: &FxHashSet<Count>,
) -> Result<(), DirectCompileError> {
    enter_validate_frame(state, shape, key_only)?;
    while let Some(frame) = state.stack.last_mut() {
        if let Some(edge) = frame.shape.edges.get(frame.edge_idx.0) {
            validate_edge_key_entry(edge, &state.avail)?;
            frame.child_seen_save = Count(state.seen_log.len());
            frame.child_avail_save = Count(state.avail_log.len());
            let target = &edge.target;
            enter_validate_frame(state, target, key_only)?;
        } else if let Some(finished) = state.stack.pop() {
            finish_validate_edge(state, &finished)?;
        } else {
            break;
        }
    }
    Ok(())
}

/// Validates unique slot bindings, keyed edge properties, and bounded Stage-1 axis scans.
pub(super) fn validate_shape(
    shape: &CompiledShape,
    seen: &mut BTreeSet<Count>,
    multi_valued_fields: MultiValuedFields,
    key_only: &FxHashSet<Count>,
) -> Result<(), DirectCompileError> {
    let mut state = ValidateState {
        seen: mem::take(seen),
        seen_log: Vec::with_capacity(8),
        bound_at_idx: FxHashMap::with_hasher(FxBuildHasher),
        avail: BTreeSet::new(),
        avail_log: Vec::with_capacity(8),
        streaming_fields: FxHashSet::with_hasher(FxBuildHasher),
        multi_valued_fields,
        next_frame_id: Count(0),
        stack: Vec::with_capacity(8),
    };
    let result = run_validate_shape(&mut state, shape, key_only);
    *seen = state.seen;
    result
}

/// Returns [`Flag::Raised`] when multiple binding capturing edges must keep relative window order.
fn preserve_captures_with_window(edges: &[CompiledEdge]) -> Flag {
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

/// Returns the static navigation axis priority rank for validation-time edge ordering.
const fn navigation_axis_rank(nav: Navigation) -> Count {
    Count(match nav {
        Navigation::Parent | Navigation::Declaration | Navigation::Shadowed => 0,
        Navigation::Prev | Navigation::Prior | Navigation::Next | Navigation::Leading => 1,
        Navigation::Field(_) => 2,
        Navigation::Child => 3,
        Navigation::Nearest | Navigation::Ancestor => 4,
        Navigation::After | Navigation::Before => 5,
        Navigation::Descendant => 6,
    })
}

/// Builds validation ordering keys that preserve relative order of capturing edges.
fn build_validate_keys_preserving(edges: &[CompiledEdge]) -> Vec<ValidateEdgeKey> {
    edges
        .iter()
        .enumerate()
        .map(|(idx, edge)| {
            let cap = usize::from(
                classify::bind_seal(edge.seal) == Flag::Raised
                    && edge.target.has_captures == Flag::Raised,
            );
            let axis = if cap == 1 {
                Count(usize::MAX)
            } else {
                navigation_axis_rank(edge.navigation)
            };
            ValidateEdgeKey {
                cap: Count(cap),
                axis,
                original: Count(idx),
            }
        })
        .collect()
}

/// Builds validation ordering keys strictly by navigation axis rank.
fn build_validate_keys_free(edges: &[CompiledEdge]) -> Vec<ValidateEdgeKey> {
    edges
        .iter()
        .enumerate()
        .map(|(idx, edge)| ValidateEdgeKey {
            cap: Count(0),
            axis: navigation_axis_rank(edge.navigation),
            original: Count(idx),
        })
        .collect()
}

impl<'a> EdgeTopoWalkScratch<'a> {
    /// Collects bound slots and external owner dependencies for sibling edge `idx`.
    fn collect_edge_topo_deps(
        &mut self,
        state: &mut EdgeTopoState,
        idx: Count,
        edge: &'a CompiledEdge,
    ) -> Result<(), DirectCompileError> {
        state.bound_scratch.clear();
        if state.bound_scratch.capacity() > RETAIN_CAP_MEDIUM {
            state.bound_scratch.shrink_to(RETAIN_CAP_MEDIUM);
        }
        state.owners_scratch.clear();
        if state.owners_scratch.capacity() > RETAIN_CAP_MEDIUM {
            state.owners_scratch.shrink_to(RETAIN_CAP_MEDIUM);
        }
        let binds_edge = classify::bind_seal(edge.seal) == Flag::Raised;
        self.shape_stack.clear();
        if self.shape_stack.capacity() > RETAIN_CAP_MEDIUM {
            self.shape_stack.shrink_to(RETAIN_CAP_MEDIUM);
        }
        self.shape_stack.push(&edge.target);
        while let Some(cur) = self.shape_stack.pop() {
            let bound_slot = match cur.capture {
                CaptureMode::Project => Some(Count(0)),
                CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => Some(slot),
                CaptureMode::Local => None,
            };
            if let Some(slot) = bound_slot
                && state.bound_scratch.insert(slot)
                && binds_edge
            {
                state.producers.push(SlotProducer {
                    slot,
                    edge_idx: idx,
                });
            }
            self.shape_stack.extend(
                cur.edges
                    .iter()
                    .filter(|sub| classify::bind_seal(sub.seal) == Flag::Raised)
                    .map(|sub| &sub.target),
            );
        }
        if let EdgeKey::Equal { owner, .. } = edge.key
            && FxHashSet::contains(&state.bound_scratch, &owner)
        {
            return Err(DirectCompileError::CyclicEdgeKey);
        }
        if !binds_edge {
            state.bound_scratch.clear();
            if state.bound_scratch.capacity() > RETAIN_CAP_MEDIUM {
                state.bound_scratch.shrink_to(RETAIN_CAP_MEDIUM);
            }
        }
        self.edge_stack.clear();
        if self.edge_stack.capacity() > RETAIN_CAP_MEDIUM {
            self.edge_stack.shrink_to(RETAIN_CAP_MEDIUM);
        }
        self.edge_stack.push(edge);
        while let Some(cur) = self.edge_stack.pop() {
            if let EdgeKey::Equal { owner, .. } = cur.key
                && !FxHashSet::contains(&state.bound_scratch, &owner)
                && state.owners_scratch.insert(owner)
            {
                state.owner_reqs.push(EdgeOwnerReq {
                    edge_idx: idx,
                    owner,
                });
            }
            self.edge_stack.extend(cur.target.edges.iter());
        }
        if let EdgeKey::Equal { owner, .. } = edge.key
            && state.owners_scratch.insert(owner)
        {
            state.owner_reqs.push(EdgeOwnerReq {
                edge_idx: idx,
                owner,
            });
        }
        Ok(())
    }
}

/// Links all producer edges exporting `owner` as predecessors of `idx`.
pub(super) fn link_owner_producers(state: &mut EdgeTopoState, idx: Count, owner: Count) {
    let start = state.producers.partition_point(|rec| rec.slot < owner);
    let Some(tail) = state.producers.get(start..) else {
        return;
    };
    for &rec in tail {
        if rec.slot != owner {
            break;
        }
        if rec.edge_idx != idx && state.seen_preds.insert(rec.edge_idx) {
            if let Some(list) = state.dependents.get_mut(rec.edge_idx.0) {
                list.push(idx);
            }
            if let Some(deg) = state.in_degree.get_mut(idx.0) {
                deg.0 += 1;
            }
        }
    }
}

/// Links unique predecessor edges for every recorded `(edge_idx, owner)` dependency.
pub(super) fn link_all_predecessors(state: &mut EdgeTopoState) {
    state.producers.sort_unstable();
    state.owner_reqs.sort_unstable_by_key(|req| req.edge_idx);
    let mut cur_idx = usize::MAX;
    for i in 0..state.owner_reqs.len() {
        let Some(&req) = state.owner_reqs.get(i) else {
            continue;
        };
        if req.edge_idx.0 != cur_idx {
            cur_idx = req.edge_idx.0;
            state.seen_preds.clear();
            if state.seen_preds.capacity() > RETAIN_CAP_MEDIUM {
                state.seen_preds.shrink_to(RETAIN_CAP_MEDIUM);
            }
        }
        link_owner_producers(state, req.edge_idx, req.owner);
    }
}

/// Decrements dependent in-degrees after placing `chosen` and pushes newly ready edges.
pub(super) fn release_topo_dependents(
    state: &mut EdgeTopoState,
    chosen: Count,
    keys: &[ValidateEdgeKey],
) {
    let Some(list) = state.dependents.get(chosen.0) else {
        return;
    };
    for &dep in list {
        if let Some(deg) = state.in_degree.get_mut(dep.0) {
            deg.0 = deg.0.saturating_sub(1);
            if deg.0 == 0
                && let Some(&key) = keys.get(dep.0)
            {
                state.ready.push(Reverse(key));
            }
        }
    }
}

/// Prepares sibling dependency state and validates self-cyclic edge keys across `edges`.
pub(super) fn prepare_edge_topo(
    edges: &[CompiledEdge],
) -> Result<EdgeTopoState, DirectCompileError> {
    let edge_count = edges.len();
    let mut state = EdgeTopoState {
        producers: Vec::with_capacity(edge_count),
        owner_reqs: Vec::with_capacity(edge_count),
        dependents: vec![Vec::new(); edge_count],
        in_degree: vec![Count(0); edge_count],
        seen_preds: FxHashSet::with_hasher(FxBuildHasher),
        bound_scratch: FxHashSet::with_hasher(FxBuildHasher),
        owners_scratch: FxHashSet::with_hasher(FxBuildHasher),
        ready: BinaryHeap::with_capacity(edge_count),
    };
    let mut scratch = EdgeTopoWalkScratch {
        shape_stack: Vec::with_capacity(8),
        edge_stack: Vec::with_capacity(8),
    };
    for (idx, edge) in edges.iter().enumerate() {
        scratch.collect_edge_topo_deps(&mut state, Count(idx), edge)?;
    }
    Ok(state)
}

/// Applies topological Kahn ordering to `edges` using precomputed `state` and `keys`.
pub(super) fn apply_edge_topo_order(
    mut state: EdgeTopoState,
    keys: &[ValidateEdgeKey],
    edges: &mut Vec<CompiledEdge>,
) -> Result<(), DirectCompileError> {
    let edge_count = edges.len();
    link_all_predecessors(&mut state);
    for (idx, &deg) in state.in_degree.iter().enumerate() {
        if deg.0 == 0
            && let Some(&key) = keys.get(idx)
        {
            state.ready.push(Reverse(key));
        }
    }
    let mut order = Vec::with_capacity(edge_count);
    while let Some(Reverse(key)) = state.ready.pop() {
        order.push(key.original);
        release_topo_dependents(&mut state, key.original, keys);
    }
    if order.len() != edge_count {
        return Err(DirectCompileError::CyclicEdgeKey);
    }
    let mut tmp: Vec<EdgeSlot> = edges
        .drain(..)
        .map(|edge| EdgeSlot::Edge(Box::new(edge)))
        .collect();
    for idx in order {
        if let Some(slot) = tmp.get_mut(idx.0)
            && let EdgeSlot::Edge(edge) = mem::replace(slot, EdgeSlot::Empty)
        {
            edges.push(*edge);
        }
    }
    Ok(())
}

/// Topologically orders `edges` while preserving window-sensitive capture order.
pub(super) fn order_edges_with_window(
    edges: &mut Vec<CompiledEdge>,
) -> Result<(), DirectCompileError> {
    let state = prepare_edge_topo(edges)?;
    if edges.len() <= 1 {
        return Ok(());
    }
    let keys = if preserve_captures_with_window(edges) == Flag::Raised {
        build_validate_keys_preserving(edges)
    } else {
        build_validate_keys_free(edges)
    };
    apply_edge_topo_order(state, &keys, edges)
}

/// Topologically orders `edges` without window-order capture constraints.
pub(super) fn order_edges_without_window(
    edges: &mut Vec<CompiledEdge>,
) -> Result<(), DirectCompileError> {
    let state = prepare_edge_topo(edges)?;
    if edges.len() <= 1 {
        return Ok(());
    }
    let keys = build_validate_keys_free(edges);
    apply_edge_topo_order(state, &keys, edges)
}
