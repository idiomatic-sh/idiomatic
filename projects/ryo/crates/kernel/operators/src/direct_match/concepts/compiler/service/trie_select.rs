//! Trie feature extractors for text, facts, parent chains, and node-only kind checks.

pub(super) mod fields;

use super::super::constants::{
    USED_HAS_SHADOWED, USED_PARENT_ASCEND, USED_QUALIFIED_NAME, WILDCARD_KIND_THRESHOLD,
};
use super::super::types::{Entry, ParentKinds, ParentTarget, TextSet, TrieMask, WordSlice};
use super::trie_splits::drain::{ActiveShapeIr, active_shape_ir};
use super::{classify, gates};
use crate::direct_match::concepts::vm_ir::schema::{CompiledFactConst, OpSpellingFilter};
use crate::direct_match::concepts::vm_ir::trie::ClauseSet;
use crate::direct_match::schema::internal::CompiledShape;
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, SemanticEdge};
use ryo_language::{Count, Flag, SyntaxProperty};
use ryo_plan::pattern_plan::types::{Comparison, EdgePath, MatchElement, Navigation, Seal};
use ryo_relations::description::types::{FieldMultiplicity, MultiValuedFields};
use std::slice;

/// Collects the deduplicated `ClauseSet` of all entries reachable at this trie node.
pub(super) fn live_set(entries: &[Entry<'_>]) -> ClauseSet {
    ClauseSet::from(entries.iter().map(|entry| entry.cid.0).collect::<Vec<_>>())
}

/// Extracts the smallest exact source-text set (`<= 64` words) on `shape`, if any.
pub(super) fn exact_source_set(shape: &CompiledShape) -> TextSet<'_> {
    match shape
        .source_one_of
        .iter()
        .filter(|set| !set.is_empty() && set.len() <= 64)
        .min_by_key(|set| set.len())
        .map(Box::as_ref)
    {
        Some(set) => TextSet::Set(WordSlice(set)),
        None => TextSet::Absent,
    }
}

/// Returns [`Flag::Raised`] if `byte_set` has `1..=64` non-empty byte strings.
fn is_non_empty_byte_set(byte_set: &[Box<[u8]>]) -> Flag {
    if !byte_set.is_empty()
        && byte_set.len() <= 64
        && byte_set.iter().all(|bytes| !bytes.is_empty())
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Extracts the smallest exact byte-equality/set fact constraint for `prop` on `shape`.
fn exact_fact_bytes_set(shape: &CompiledShape, prop: SyntaxProperty) -> TextSet<'_> {
    match shape
        .fact_tests
        .iter()
        .filter(|ft| ft.property == prop)
        .filter_map(|ft| match (ft.operator, &ft.expected) {
            (Comparison::Equal, CompiledFactConst::Bytes(bytes)) if !bytes.is_empty() => {
                Some(slice::from_ref(bytes))
            }
            (Comparison::In, CompiledFactConst::ByteSet(byte_set))
                if is_non_empty_byte_set(byte_set) == Flag::Raised =>
            {
                Some(byte_set.as_ref())
            }
            _ => None,
        })
        .min_by_key(|slice| slice.len())
    {
        Some(slice) => TextSet::Set(WordSlice(slice)),
        None => TextSet::Absent,
    }
}

/// Extracts the smallest exact `StaticName` fact set on `shape`.
pub(super) fn exact_static_name_set(shape: &CompiledShape) -> TextSet<'_> {
    exact_fact_bytes_set(shape, SyntaxProperty::StaticName)
}

/// Extracts the smallest exact `QualifiedName` fact set on `shape`.
pub(super) fn exact_qualified_name_set(shape: &CompiledShape) -> TextSet<'_> {
    exact_fact_bytes_set(shape, SyntaxProperty::QualifiedName)
}

/// Extracts the smallest exact `BindingState` fact set on `shape`.
pub(super) fn exact_binding_state_set(shape: &CompiledShape) -> TextSet<'_> {
    exact_fact_bytes_set(shape, SyntaxProperty::BindingState)
}

/// Extracts the smallest exact `BindingAccess` fact set on `shape`.
pub(super) fn exact_binding_access_set(shape: &CompiledShape) -> TextSet<'_> {
    exact_fact_bytes_set(shape, SyntaxProperty::BindingAccess)
}

/// Extracts the smallest exact `BindingKind` fact set on `shape`.
pub(super) fn exact_binding_kind_set(shape: &CompiledShape) -> TextSet<'_> {
    exact_fact_bytes_set(shape, SyntaxProperty::BindingKind)
}

/// Extracts the smallest exact `BindingTarget` fact set on `shape`.
pub(super) fn exact_binding_target_set(shape: &CompiledShape) -> TextSet<'_> {
    exact_fact_bytes_set(shape, SyntaxProperty::BindingTarget)
}

/// Reports whether `shape` requires a positive semantic edge of kind `edge`.
pub(super) fn has_positive_semantic_edge(shape: &CompiledShape, edge: SemanticEdge) -> Flag {
    let wanted = match edge {
        SemanticEdge::Declaration => Navigation::Declaration,
        SemanticEdge::Shadowed => Navigation::Shadowed,
    };
    if shape
        .edges
        .iter()
        .any(|ed| classify::pos_seal(ed.seal) == Flag::Raised && ed.navigation == wanted)
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Reports whether `shape` exposes an eligible 1- to 4-step parent ascent split.
fn shape_has_parent_ascend(
    shape: &CompiledShape,
    max_kind: Count,
    multi_valued_fields: &MultiValuedFields,
) -> Flag {
    for steps in [4_u8, 3_u8, 2_u8, 1_u8] {
        if matches!(
            parent_chain_target(shape, steps, max_kind),
            ParentTarget::Found { target, .. }
                if steps >= 2
                    || shape_has_parent_discriminator(target, max_kind, multi_valued_fields)
                        == Flag::Raised
        ) {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Reports whether any entry exposes an eligible 1- to 4-step parent ascent split.
pub(super) fn has_parent_ascend_candidate(
    entries: &[Entry<'_>],
    max_kind: Count,
    multi_valued_fields: &MultiValuedFields,
) -> Flag {
    if entries.iter().any(|entry| {
        let shape = match active_shape_ir(entry) {
            ActiveShapeIr::Ir(shape_ir) => &shape_ir.vm_shape,
            ActiveShapeIr::Raw(raw) => raw,
        };
        shape_has_parent_ascend(shape, max_kind, multi_valued_fields) == Flag::Raised
    }) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Reports whether resetting back to root unlocks an unused semantic-edge, qualified-name, or parent-ascent split.
pub(super) fn has_remaining_root_split(
    entries: &[Entry<'_>],
    used: TrieMask,
    max_kind: Count,
    multi_valued_fields: &MultiValuedFields,
) -> Flag {
    let mask = used.0;
    let check = ((mask & USED_HAS_SHADOWED) == 0
        && entries.iter().any(|entry| match active_shape_ir(entry) {
            ActiveShapeIr::Ir(shape_ir) => shape_ir.hints.has_shadowed == Flag::Raised,
            ActiveShapeIr::Raw(raw) => {
                has_positive_semantic_edge(raw, SemanticEdge::Shadowed) == Flag::Raised
            }
        }))
        || ((mask & USED_QUALIFIED_NAME) == 0
            && entries.iter().any(|entry| match active_shape_ir(entry) {
                ActiveShapeIr::Ir(shape_ir) => {
                    entry.atoms_rem != 0
                        && shape_ir.atoms.iter().enumerate().any(|(idx, atom)| {
                            (entry.atoms_rem & (1_u64 << idx)) != 0
                                && matches!(
                                    atom,
                                    super::dag_ir::DagAtom::FactExact {
                                        property: SyntaxProperty::QualifiedName,
                                        ..
                                    }
                                )
                        })
                }
                ActiveShapeIr::Raw(raw) => {
                    matches!(exact_qualified_name_set(raw), TextSet::Set(_))
                }
            }))
        || ((mask & USED_PARENT_ASCEND) == 0
            && has_parent_ascend_candidate(entries, max_kind, multi_valued_fields) == Flag::Raised);
    if check { Flag::Raised } else { Flag::Lowered }
}

/// Reports whether `shape` checks `prop == 0`.
pub(super) fn has_fact_zero(shape: &CompiledShape, prop: SyntaxProperty) -> Flag {
    if shape.fact_tests.iter().any(|ft| {
        ft.property == prop
            && ft.operator == Comparison::Equal
            && matches!(ft.expected, CompiledFactConst::Number(0))
    }) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Extracts an exact operator-spelling set (`<= 8` spellings) from `shape`, if present.
pub(super) fn exact_op_set(shape: &CompiledShape) -> TextSet<'_> {
    match &shape.op_spellings {
        OpSpellingFilter::OneOf(set) if !set.is_empty() && set.len() <= 8 => {
            TextSet::Set(WordSlice(set.as_ref()))
        }
        OpSpellingFilter::Any | OpSpellingFilter::OneOf(_) | OpSpellingFilter::Impossible => {
            TextSet::Absent
        }
    }
}

/// Reports whether `target.kinds` is a non-empty narrow subset of valid syntax kinds.
pub(super) fn is_narrow_kind_set(target: &CompiledShape, max_kind: Count) -> Flag {
    if !target.kinds.is_empty()
        && target.kinds.len() < WILDCARD_KIND_THRESHOLD
        && target
            .kinds
            .iter()
            .all(|kind| usize::from(u16::from(*kind)) < max_kind.0)
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Finds a direct positive `Parent` edge on `shape` with a narrow kind set.
pub(super) fn direct_parent_target(shape: &CompiledShape, max_kind: Count) -> ParentTarget<'_> {
    match shape.edges.iter().find_map(|edge| {
        (classify::pos_seal(edge.seal) == Flag::Raised
            && edge.navigation == Navigation::Parent
            && matches!(edge.through, EdgePath::Direct)
            && matches!(
                edge.target.element,
                MatchElement::Node | MatchElement::Element
            )
            && is_narrow_kind_set(&edge.target, max_kind) == Flag::Raised)
            .then_some((edge.target.kinds.as_ref(), &edge.target))
    }) {
        Some((kinds, target)) => ParentTarget::Found { kinds, target },
        None => ParentTarget::Absent,
    }
}

/// Walks `steps` (1 to 4) direct positive `Parent` hops starting from `shape`.
pub(super) fn parent_chain_target(
    shape: &CompiledShape,
    steps: u8,
    max_kind: Count,
) -> ParentTarget<'_> {
    let first_hop = match steps {
        1..=4 => direct_parent_target(shape, max_kind),
        _ => return ParentTarget::Absent,
    };
    let ParentTarget::Found {
        target: first_target,
        ..
    } = first_hop
    else {
        return ParentTarget::Absent;
    };
    if steps == 1 {
        return first_hop;
    }
    let second_hop = direct_parent_target(first_target, max_kind);
    let ParentTarget::Found {
        target: second_target,
        ..
    } = second_hop
    else {
        return ParentTarget::Absent;
    };
    if steps == 2 {
        return second_hop;
    }
    let third_hop = direct_parent_target(second_target, max_kind);
    let ParentTarget::Found {
        target: third_target,
        ..
    } = third_hop
    else {
        return ParentTarget::Absent;
    };
    if steps == 3 {
        return third_hop;
    }
    direct_parent_target(third_target, max_kind)
}

/// Reports whether a parent target shape exposes a selective O(1) text, fact, op, tag, first-byte, or single-valued field discriminator.
pub(super) fn shape_has_parent_discriminator(
    shape: &CompiledShape,
    max_kind: Count,
    multi_valued_fields: &MultiValuedFields,
) -> Flag {
    if matches!(exact_source_set(shape), TextSet::Set(_))
        || matches!(exact_static_name_set(shape), TextSet::Set(_))
        || matches!(exact_qualified_name_set(shape), TextSet::Set(_))
        || matches!(exact_binding_target_set(shape), TextSet::Set(_))
        || matches!(exact_binding_state_set(shape), TextSet::Set(_))
        || matches!(exact_binding_access_set(shape), TextSet::Set(_))
        || matches!(exact_binding_kind_set(shape), TextSet::Set(_))
        || matches!(exact_op_set(shape), TextSet::Set(_))
        || shape.tags.len() == 1
        || gates::shape_first_byte(shape).0 != [u64::MAX; 2]
    {
        return Flag::Raised;
    }
    if shape.edges.iter().any(|edge| {
        classify::pos_seal(edge.seal) == Flag::Raised
            && matches!(
                edge.navigation,
                Navigation::Field(field)
                    if multi_valued_fields.multiplicity(field) == FieldMultiplicity::Single
            )
            && matches!(edge.through, EdgePath::Direct)
            && matches!(
                edge.target.element,
                MatchElement::Node | MatchElement::Element
            )
            && (is_narrow_kind_set(&edge.target, max_kind) == Flag::Raised
                || matches!(exact_source_set(&edge.target), TextSet::Set(_))
                || matches!(exact_static_name_set(&edge.target), TextSet::Set(_))
                || matches!(exact_qualified_name_set(&edge.target), TextSet::Set(_))
                || matches!(exact_op_set(&edge.target), TextSet::Set(_)))
    }) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Extracts the narrow allowed kind slice, exact edge index, and full-proof eligibility
/// of a direct positive `Parent` edge on `shape`.
pub(super) fn direct_parent_kinds(shape: &CompiledShape, max_kind: Count) -> ParentKinds<'_> {
    match shape.edges.iter().enumerate().find_map(|(idx, edge)| {
        (classify::pos_seal(edge.seal) == Flag::Raised
            && edge.navigation == Navigation::Parent
            && matches!(edge.through, EdgePath::Direct)
            && matches!(
                edge.target.element,
                MatchElement::Node | MatchElement::Element
            )
            && is_narrow_kind_set(&edge.target, max_kind) == Flag::Raised)
            .then(|| {
                let fully_proven = if idx < 64
                    && matches!(edge.seal, Seal::Exists | Seal::First | Seal::Last)
                    && edge.target.has_captures == Flag::Lowered
                    && classify::shape_has_no_local_tests(&edge.target) == Flag::Raised
                    && edge.target.edges.is_empty()
                {
                    Flag::Raised
                } else {
                    Flag::Lowered
                };
                ParentKinds::Edge {
                    kinds: edge.target.kinds.as_ref(),
                    fully_proven,
                }
            })
    }) {
        Some(found) => found,
        None => ParentKinds::Absent,
    }
}

/// Reports whether `target` can only match syntax nodes (never raw tokens).
#[inline]
pub(super) fn is_node_only_target(target: &CompiledShape, node_kinds: KindMask) -> Flag {
    if target.element == MatchElement::Node
        || (target.element == MatchElement::Element
            && !target.kinds.is_empty()
            && target
                .kinds
                .iter()
                .all(|&kind| node_kinds[kind] == Flag::Raised))
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}
