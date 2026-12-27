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
            let all_nodes =
                !kinds.is_empty() && kinds.iter().all(|&kind| node_kinds[kind] == Flag::Raised);
            let all_tokens =
                !kinds.is_empty() && kinds.iter().all(|&kind| node_kinds[kind] == Flag::Lowered);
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

/// Collects all capture slots exported along binding-seal paths under `shape`.
fn bound_slots(shape: &CompiledShape, out: &mut BTreeSet<Count>) {
    let mut stack = vec![shape];
    while let Some(cur) = stack.pop() {
        match cur.capture {
            CaptureMode::Project => out.extend([Count(0)]),
            CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => out.extend([slot]),
            CaptureMode::Local => {}
        }
        stack.extend(
            cur.edges
                .iter()
                .filter(|edge| classify::bind_seal(edge.seal) == Flag::Raised)
                .map(|edge| &edge.target),
        );
    }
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

/// Validates an edge key's property domain, owner availability, and target slot presence.
fn validate_edge_key(
    edge: &CompiledEdge,
    avail: &BTreeSet<Count>,
    target_slots: &mut BTreeSet<Count>,
) -> Result<(), DirectCompileError> {
    let EdgeKey::Equal {
        sibling,
        owner,
        property,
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
    target_slots.clear();
    bound_slots(&edge.target, target_slots);
    if !ok_prop || !avail.contains(&owner) || !target_slots.contains(&sibling) {
        return Err(DirectCompileError::CyclicEdgeKey);
    }
    Ok(())
}

/// Returns whether navigating `edge` can produce multiple candidate nodes under `multi_valued_fields`.
fn edge_fans_out(edge: &CompiledEdge, multi_valued_fields: MultiValuedFields) -> Flag {
    let through_fans_out = match &edge.through {
        EdgePath::Direct | EdgePath::Outside(_) => false,
        EdgePath::Through(wrapper) => {
            multi_valued_fields.multiplicity(wrapper.field) == FieldMultiplicity::Multiple
        }
        EdgePath::ThroughAny(branches) => branches.iter().any(|wrapper| match wrapper.field {
            WrapperField::Any => true,
            WrapperField::Field(field) => {
                multi_valued_fields.multiplicity(field) == FieldMultiplicity::Multiple
            }
        }),
    };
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

/// Restores `set` by popping entries appended to `log` after `save`.
fn rollback_slot_set(set: &mut BTreeSet<Count>, log: &mut Vec<Count>, save: usize) {
    while log.len() > save {
        if let Some(slot) = log.pop()
            && set.remove(&slot)
        {
            // Removed slot previously inserted during the rolled-back branch.
        }
    }
}

/// Registers a shape's capture binding and initializes its validation frame.
fn enter_validate_frame<'a>(
    shape: &'a CompiledShape,
    frame_id: usize,
    seen: &mut BTreeSet<Count>,
    seen_log: &mut Vec<Count>,
    avail: &mut BTreeSet<Count>,
    avail_log: &mut Vec<Count>,
    key_only: &FxHashSet<Count>,
) -> Result<ValidateFrame<'a>, DirectCompileError> {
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
            if !seen.insert(bound_slot) {
                return Err(DirectCompileError::InvalidCapture);
            }
            seen_log.push(bound_slot);
            if avail.insert(bound_slot) {
                avail_log.push(bound_slot);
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

/// Applies fanout and streaming-axis validation after finishing a child edge.
fn record_finished_edge(
    edge: &CompiledEdge,
    finished: &ValidateFrame<'_>,
    frame: &mut ValidateFrame<'_>,
    multi_valued_fields: MultiValuedFields,
    streaming_fields: &mut FxHashSet<(usize, FieldCode)>,
) -> Result<(), DirectCompileError> {
    let fans_out = edge_fans_out(edge, multi_valued_fields) == Flag::Raised;
    let is_unkeyed_stream = classify::bind_seal(edge.seal) == Flag::Raised
        && matches!(edge.seal, Seal::Exists | Seal::MoreThan(_))
        && finished.has_exported_cap == Flag::Raised
        && edge.key == EdgeKey::Unkeyed;
    if is_unkeyed_stream {
        if fans_out || finished.cardinality == RowCardinality::Unbounded {
            frame.unbounded_axes += 1;
            if frame.unbounded_axes >= 2 {
                return Err(DirectCompileError::CartesianDescendantScan);
            }
        } else if let Navigation::Field(field) = edge.navigation {
            if !streaming_fields.insert((frame.frame_id, field)) {
                return Err(DirectCompileError::CartesianDescendantScan);
            }
        } else {
            // Single-candidate axes with at-most-one child cardinality do not multiply rows.
        }
    }
    if edge.seal != Seal::Absent {
        if finished.has_exported_cap == Flag::Raised {
            frame.has_exported_cap = Flag::Raised;
        }
        if finished.cardinality == RowCardinality::Unbounded
            || (matches!(edge.seal, Seal::Exists | Seal::MoreThan(_))
                && fans_out
                && finished.has_exported_cap == Flag::Raised)
        {
            frame.cardinality = RowCardinality::Unbounded;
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
    let mut avail = BTreeSet::new();
    let mut seen_log = Vec::new();
    let mut avail_log = Vec::new();
    let mut target_slots = BTreeSet::new();
    let mut streaming_fields: FxHashSet<(usize, FieldCode)> = FxHashSet::default();
    let mut next_frame_id = 0_usize;
    let root_frame = enter_validate_frame(
        shape,
        next_frame_id,
        seen,
        &mut seen_log,
        &mut avail,
        &mut avail_log,
        key_only,
    )?;
    next_frame_id += 1;
    let mut stack = vec![root_frame];
    while let Some(frame) = stack.last_mut() {
        if let Some(edge) = frame.shape.edges.get(frame.edge_idx) {
            validate_edge_key(edge, &avail, &mut target_slots)?;
            frame.child_seen_save = seen_log.len();
            frame.child_avail_save = avail_log.len();
            let child_id = next_frame_id;
            next_frame_id += 1;
            let child_frame = enter_validate_frame(
                &edge.target,
                child_id,
                seen,
                &mut seen_log,
                &mut avail,
                &mut avail_log,
                key_only,
            )?;
            stack.push(child_frame);
        } else if let Some(finished) = stack.pop() {
            if let Some(parent) = stack.last_mut() {
                if let Some(edge) = parent.shape.edges.get(parent.edge_idx) {
                    if classify::bind_seal(edge.seal) == Flag::Lowered {
                        rollback_slot_set(seen, &mut seen_log, parent.child_seen_save);
                        rollback_slot_set(&mut avail, &mut avail_log, parent.child_avail_save);
                    }
                    record_finished_edge(
                        edge,
                        &finished,
                        parent,
                        multi_valued_fields,
                        &mut streaming_fields,
                    )?;
                }
                parent.edge_idx += 1;
            }
        } else {
            break;
        }
    }
    Ok(())
}

/// Collects all keyed-edge owner slots referenced anywhere under `edge`.
fn collect_owners(edge: &CompiledEdge, out: &mut BTreeSet<Count>) {
    let mut stack = vec![edge];
    while let Some(cur) = stack.pop() {
        if let EdgeKey::Equal { owner, .. } = cur.key {
            out.extend([owner]);
        }
        stack.extend(cur.target.edges.iter());
    }
}

/// Removes slots bound within an edge from that edge's external owner-dependency set.
fn remove_bound_owners(owners: &mut BTreeSet<Count>, bound: &BTreeSet<Count>) {
    owners.retain(|owner| !bound.contains(owner));
}

/// Computes bound-slot sets and external owner-slot dependencies for each sibling edge.
fn compute_edge_deps(edges: &[CompiledEdge]) -> (Vec<BTreeSet<Count>>, Vec<BTreeSet<Count>>) {
    let edge_count = edges.len();
    let mut bound = vec![BTreeSet::new(); edge_count];
    let mut owners = vec![BTreeSet::new(); edge_count];
    for (idx, edge) in edges.iter().enumerate() {
        if let (Some(edge_bound), Some(edge_owners)) = (bound.get_mut(idx), owners.get_mut(idx)) {
            if classify::bind_seal(edge.seal) == Flag::Raised {
                bound_slots(&edge.target, edge_bound);
            }
            collect_owners(edge, edge_owners);
            remove_bound_owners(edge_owners, edge_bound);
            if let EdgeKey::Equal { owner, .. } = edge.key {
                edge_owners.extend([owner]);
            }
        }
    }
    (bound, owners)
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

/// Records all slots bound by edge `idx` into the `slot -> producer edges` map.
fn record_slot_producers(
    idx: usize,
    slots: &BTreeSet<Count>,
    producers: &mut FxHashMap<Count, Vec<usize>>,
) {
    for &slot in slots {
        producers.entry(slot).or_default().push(idx);
    }
}

/// Links unique predecessor edges for `idx` into `dependents` and `in_degree`.
fn link_owner_predecessors(
    idx: usize,
    edge_owners: &BTreeSet<Count>,
    producers: &FxHashMap<Count, Vec<usize>>,
    seen_preds: &mut FxHashSet<usize>,
    dependents: &mut [Vec<usize>],
    in_degree: &mut [usize],
) {
    seen_preds.clear();
    for &pred in edge_owners
        .iter()
        .filter_map(|slot| producers.get(slot))
        .flat_map(|list| list.iter())
    {
        if pred != idx && seen_preds.insert(pred) {
            if let Some(list) = dependents.get_mut(pred) {
                list.push(idx);
            }
            if let Some(deg) = in_degree.get_mut(idx) {
                *deg += 1;
            }
        }
    }
}

/// Decrements dependent in-degrees after placing `chosen` and pushes newly ready edges.
fn release_validate_dependents(
    chosen: usize,
    dependents: &[Vec<usize>],
    in_degree: &mut [usize],
    keys: &[ValidateEdgeKey],
    ready: &mut BinaryHeap<Reverse<ValidateEdgeKey>>,
) {
    let Some(list) = dependents.get(chosen) else {
        return;
    };
    for &dep in list {
        if let Some(deg) = in_degree.get_mut(dep) {
            *deg = deg.saturating_sub(1);
            if *deg == 0
                && let Some(&key) = keys.get(dep)
            {
                ready.push(Reverse(key));
            }
        }
    }
}

/// Topologically orders `edges` under policy `P` so keyed-edge owners are bound before dependents.
fn order_edges_with<P>(edges: &mut Vec<CompiledEdge>) -> Result<(), DirectCompileError>
where
    P: ValidateWindowPolicy,
{
    let edge_count = edges.len();
    let mut own = BTreeSet::new();
    for edge in edges.iter() {
        if let EdgeKey::Equal { owner, .. } = edge.key {
            own.clear();
            bound_slots(&edge.target, &mut own);
            if own.contains(&owner) {
                return Err(DirectCompileError::CyclicEdgeKey);
            }
        }
    }
    if edge_count <= 1 {
        return Ok(());
    }
    let keys = if P::preserve_captures(edges) == Flag::Raised {
        build_validate_keys::<PreserveCapValidateKey>(edges)
    } else {
        build_validate_keys::<FreeCapValidateKey>(edges)
    };
    let (bound, owners) = compute_edge_deps(edges);
    let mut producers: FxHashMap<Count, Vec<usize>> = FxHashMap::default();
    for (idx, edge_bound) in bound.iter().enumerate() {
        record_slot_producers(idx, edge_bound, &mut producers);
    }
    let mut dependents = vec![Vec::new(); edge_count];
    let mut in_degree = vec![0_usize; edge_count];
    let mut seen_preds = FxHashSet::default();
    for (idx, edge_owners) in owners.iter().enumerate() {
        link_owner_predecessors(
            idx,
            edge_owners,
            &producers,
            &mut seen_preds,
            &mut dependents,
            &mut in_degree,
        );
    }
    let mut ready: BinaryHeap<Reverse<ValidateEdgeKey>> = BinaryHeap::with_capacity(edge_count);
    for (idx, &deg) in in_degree.iter().enumerate() {
        if deg == 0
            && let Some(&key) = keys.get(idx)
        {
            ready.push(Reverse(key));
        }
    }
    let mut order = Vec::with_capacity(edge_count);
    while let Some(Reverse(key)) = ready.pop() {
        let chosen = key.original.0;
        order.push(chosen);
        release_validate_dependents(chosen, &dependents, &mut in_degree, &keys, &mut ready);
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

/// Topologically orders `edges` while preserving window-sensitive capture order.
pub(super) fn order_edges_with_window(
    edges: &mut Vec<CompiledEdge>,
) -> Result<(), DirectCompileError> {
    order_edges_with::<ValidateWithWindow>(edges)
}

/// Topologically orders `edges` without window-order capture constraints.
pub(super) fn order_edges_without_window(
    edges: &mut Vec<CompiledEdge>,
) -> Result<(), DirectCompileError> {
    order_edges_with::<ValidateWithoutWindow>(edges)
}
