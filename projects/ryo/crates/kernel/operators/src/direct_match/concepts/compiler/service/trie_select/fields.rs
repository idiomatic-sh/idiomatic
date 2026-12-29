//! Field-edge pre-strip hint extractors (`through_fields`, `multi_fields`, `absent_field`).

use super::super::super::constants::WILDCARD_KIND_THRESHOLD;
use super::super::classify;
use super::{is_narrow_kind_set, is_node_only_target};
use crate::direct_match::concepts::vm_ir::schema::{JoinTarget, KeyOrderGuard};
use crate::direct_match::schema::internal::CompiledShape;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{Count, FieldCode, Flag, KindBits};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, MatchElement, MatchProperty, Navigation, Seal,
};

/// Classification of allowed syntax kinds for a through-wrapped field edge.
#[derive(Clone, Debug)]
pub(in super::super) enum ThroughFieldKinds {
    /// No positive through-wrapped node-only edge exists for this field.
    Absent,
    /// A positive through-wrapped edge exists, but its allowed kind set is wide.
    Any,
    /// A positive through-wrapped edge restricts the immediate field child to these kinds.
    Narrow(Vec<KindBits>),
}

/// Reports whether `shape` has a bare absent-field guard for `field`.
pub(in super::super) fn has_absent_field_guard(shape: &CompiledShape, field: FieldCode) -> Flag {
    if shape.edges.iter().any(|edge| {
        matches!(edge.seal, Seal::Absent | Seal::Count(Count(0)))
            && edge.navigation == Navigation::Field(field)
            && matches!(edge.through, EdgePath::Direct)
            && edge.target.element == MatchElement::Node
            && edge.target.kinds.is_empty()
            && classify::shape_has_no_local_tests(&edge.target) == Flag::Raised
            && edge.target.edges.is_empty()
    }) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Reusable scratch builder collecting allowed immediate child kinds for a through-wrapped field edge.
struct ThroughKindBuilder {
    /// Distinct allowed immediate child kinds collected for the current edge.
    allowed: Vec<KindBits>,
    /// Deduplication set for `allowed`.
    seen_set: FxHashSet<KindBits>,
}

impl ThroughKindBuilder {
    /// Populates `self.allowed` from `base_kinds` and `through`, returning `Flag::Raised` if narrow and valid.
    fn collect(&mut self, base_kinds: &[KindBits], through: &EdgePath, max_kind: Count) -> Flag {
        self.allowed.clear();
        if self.allowed.capacity() > WILDCARD_KIND_THRESHOLD {
            self.allowed.shrink_to(WILDCARD_KIND_THRESHOLD);
        }
        self.seen_set.clear();
        if self.seen_set.capacity() > WILDCARD_KIND_THRESHOLD {
            self.seen_set.shrink_to(WILDCARD_KIND_THRESHOLD);
        }
        self.allowed.extend_from_slice(base_kinds);
        self.seen_set.extend(base_kinds.iter().copied());
        match through {
            EdgePath::Direct | EdgePath::Outside(_) => return Flag::Lowered,
            EdgePath::Through(wrapper) => {
                if usize::from(u16::from(wrapper.kind)) >= max_kind.0 {
                    return Flag::Lowered;
                }
                if self.seen_set.insert(wrapper.kind) {
                    self.allowed.push(wrapper.kind);
                }
            }
            EdgePath::ThroughAny(branches) => {
                for branch in branches {
                    if usize::from(u16::from(branch.kind)) >= max_kind.0 {
                        return Flag::Lowered;
                    }
                    if self.seen_set.insert(branch.kind) {
                        self.allowed.push(branch.kind);
                    }
                }
            }
        }
        if !self.allowed.is_empty() && self.allowed.len() < WILDCARD_KIND_THRESHOLD {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
}

/// Extracts the allowed immediate child kinds for a through-wrapped positive field edge.
pub(in super::super) fn through_field_allowed_kinds(
    shape: &CompiledShape,
    field: FieldCode,
    max_kind: Count,
    node_kinds: KindMask,
) -> ThroughFieldKinds {
    let mut saw_any = Flag::Lowered;
    let mut builder = ThroughKindBuilder {
        allowed: Vec::with_capacity(WILDCARD_KIND_THRESHOLD),
        seen_set: FxHashSet::default(),
    };
    for edge in &shape.edges {
        if classify::pos_seal(edge.seal) != Flag::Raised
            || edge.navigation != Navigation::Field(field)
            || matches!(edge.through, EdgePath::Direct)
            || is_node_only_target(&edge.target, node_kinds) == Flag::Lowered
        {
            continue;
        }
        saw_any = Flag::Raised;
        if is_narrow_kind_set(&edge.target, max_kind) == Flag::Lowered {
            continue;
        }
        if builder.collect(&edge.target.kinds, &edge.through, max_kind) == Flag::Raised {
            return ThroughFieldKinds::Narrow(builder.allowed);
        }
    }
    if saw_any == Flag::Raised {
        ThroughFieldKinds::Any
    } else {
        ThroughFieldKinds::Absent
    }
}

/// Returns the concrete capture slot bound directly by `shape`, or `Count(usize::MAX)` if local.
const fn shape_capture_slot(shape: &CompiledShape) -> Count {
    match shape.capture {
        CaptureMode::Project => Count(0),
        CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => slot,
        CaptureMode::Local => Count(usize::MAX),
    }
}

/// Tracks which direct field edges bind a given capture slot.
#[derive(Clone, Copy)]
enum EdgeSlotOwner {
    /// Bound by a single direct edge at this index.
    Single(usize),
    /// Bound by two or more distinct direct edges.
    Multiple,
}

/// Reports whether two `KindMask` bitsets share no raised bits in O(1) time.
fn kind_masks_disjoint(lhs: KindMask, rhs: KindMask) -> Flag {
    let lhs_words = lhs.as_ref();
    let rhs_words = rhs.as_ref();
    let overlap = (lhs_words[0] & rhs_words[0])
        | (lhs_words[1] & rhs_words[1])
        | (lhs_words[2] & rhs_words[2])
        | (lhs_words[3] & rhs_words[3])
        | (lhs_words[4] & rhs_words[4])
        | (lhs_words[5] & rhs_words[5])
        | (lhs_words[6] & rhs_words[6])
        | (lhs_words[7] & rhs_words[7])
        | (lhs_words[8] & rhs_words[8])
        | (lhs_words[9] & rhs_words[9])
        | (lhs_words[10] & rhs_words[10])
        | (lhs_words[11] & rhs_words[11])
        | (lhs_words[12] & rhs_words[12])
        | (lhs_words[13] & rhs_words[13])
        | (lhs_words[14] & rhs_words[14])
        | (lhs_words[15] & rhs_words[15]);
    if overlap == 0 {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Reports whether `lhs` is bitwise disjoint from any mask in `others`.
fn has_disjoint_mask_with(lhs: KindMask, others: &[KindMask]) -> Flag {
    for &rhs in others {
        if kind_masks_disjoint(lhs, rhs) == Flag::Raised {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Reports whether `shape` requires at least two distinct children in `field`.
pub(in super::super) fn requires_multi_field(
    shape: &CompiledShape,
    field: FieldCode,
    node_kinds: KindMask,
) -> Flag {
    let mut direct_edges = Vec::with_capacity(shape.edges.len());
    for edge in &shape.edges {
        if classify::pos_seal(edge.seal) != Flag::Raised
            || edge.navigation != Navigation::Field(field)
        {
            continue;
        }
        if matches!(edge.through, EdgePath::Direct)
            && is_node_only_target(&edge.target, node_kinds) == Flag::Raised
        {
            let root_keyed_order = edge.order_guard == KeyOrderGuard::AfterOwnerStart
                && matches!(
                    edge.key,
                    EdgeKey::Equal { sibling, .. }
                        if match edge.target.capture {
                            CaptureMode::Project => sibling == Count(0),
                            CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => {
                                sibling == slot
                            }
                            CaptureMode::Local => false,
                        }
                );
            if matches!(edge.seal, Seal::Count(Count(count)) if count >= 2)
                || matches!(edge.seal, Seal::MoreThan(Count(count)) if count >= 1)
                || root_keyed_order
            {
                return Flag::Raised;
            }
            direct_edges.push(edge);
        }
    }
    if direct_edges
        .iter()
        .flat_map(|edge| edge.target.field_index_tests.iter())
        .any(|ft| {
            matches!(
                (ft.operator, ft.expected.0),
                (Comparison::Equal | Comparison::AtLeast, idx) if idx >= 1
            ) || matches!(ft.operator, Comparison::Greater)
        })
    {
        return Flag::Raised;
    }
    if direct_edges.len() >= 2 {
        let mut slot_owner: FxHashMap<Count, EdgeSlotOwner> = FxHashMap::default();
        for (idx, edge) in direct_edges.iter().enumerate() {
            let slot = shape_capture_slot(&edge.target);
            if slot.0 != usize::MAX {
                if let Some(owner) = slot_owner.get_mut(&slot) {
                    *owner = EdgeSlotOwner::Multiple;
                } else {
                    slot_owner.extend([(slot, EdgeSlotOwner::Single(idx))]);
                }
            }
        }
        let kind_masks: Vec<KindMask> = direct_edges
            .iter()
            .filter(|edge| !edge.target.kinds.is_empty())
            .map(|edge| edge.target.kinds.iter().copied().collect())
            .collect();
        for (idx, &lhs) in kind_masks.iter().enumerate() {
            if let Some(rest) = kind_masks.get(idx + 1..)
                && has_disjoint_mask_with(lhs, rest) == Flag::Raised
            {
                return Flag::Raised;
            }
        }
        let ordered_apart = direct_edges
            .iter()
            .enumerate()
            .flat_map(|(edge_idx, edge)| {
                edge.target.join_tests.iter().map(move |jt| (edge_idx, jt))
            })
            .any(|(edge_idx, jt)| {
                if jt.other_prop != MatchProperty::Start
                    || jt.self_prop != MatchProperty::Start
                    || !matches!(
                        jt.operator,
                        Comparison::Less | Comparison::Greater | Comparison::Unequal
                    )
                {
                    return false;
                }
                let JoinTarget::Slot(slot) = jt.other else {
                    return false;
                };
                match slot_owner.get(&slot) {
                    Some(EdgeSlotOwner::Multiple) => true,
                    Some(EdgeSlotOwner::Single(owner_idx)) => *owner_idx != edge_idx,
                    None => false,
                }
            });
        if ordered_apart {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}
