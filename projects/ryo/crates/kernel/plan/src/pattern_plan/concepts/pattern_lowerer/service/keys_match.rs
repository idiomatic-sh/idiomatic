//! Pure single-edge equality-key classification and inference helpers for `pattern_lowerer`.

use super::super::types::{KeyIndexability, TargetFieldIndexUse};
use crate::pattern_plan::concepts::lowerer_keys::types::SlotPresence;
use crate::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, MatchCondition, MatchElement, MatchProperty,
    MatchValue, Navigation, Seal, Series, StructuralEdge, StructuralMatch,
};
use rustc_hash::{FxBuildHasher, FxHashSet};
use ryo_relations::description::types::SyntaxProperty;
use ryo_relations::table::types::Count;

/// Collect capture slots bound inside a `StructuralMatch` or its non-`Absent` descendants.
fn collect_bound_shape_slots(shape: &StructuralMatch) -> FxHashSet<Count> {
    let mut bound = FxHashSet::with_hasher(FxBuildHasher);
    let mut stack = vec![shape];
    while let Some(current) = stack.pop() {
        match current.capture {
            CaptureMode::Project => {
                bound.extend([Count(0)]);
            }
            CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => {
                bound.extend([slot]);
            }
            CaptureMode::Local => {}
        }
        stack.extend(
            current
                .edges
                .iter()
                .filter(|edge| !matches!(edge.seal, Seal::Absent | Seal::Count(Count(0))))
                .map(|edge| &edge.target),
        );
    }
    bound
}

/// Check whether a scalar expression reads `MatchProperty::FieldIndex` from a slot in `target_slots`.
fn reads_target_field_index(
    target_slots: &FxHashSet<Count>,
    val: &MatchValue,
) -> TargetFieldIndexUse {
    let mut stack = vec![val];
    while let Some(cur) = stack.pop() {
        match cur {
            MatchValue::Read(slot, MatchProperty::FieldIndex) if target_slots.contains(slot) => {
                return TargetFieldIndexUse::Reads;
            }
            MatchValue::Add(lhs, rhs)
            | MatchValue::Subtract(lhs, rhs)
            | MatchValue::Concat(lhs, rhs) => {
                stack.push(lhs);
                stack.push(rhs);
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
            | MatchValue::DistinctCount(Series::Value(inner)) => stack.push(inner),
            MatchValue::Tuple(items) => stack.extend(items.iter()),
            MatchValue::Path(_)
            | MatchValue::Bytes(_)
            | MatchValue::ByteSet(_)
            | MatchValue::TupleSet(_)
            | MatchValue::Number(_)
            | MatchValue::Read(..)
            | MatchValue::Between(..)
            | MatchValue::LeadingGap(_)
            | MatchValue::TrailingGap(_)
            | MatchValue::AncestorCount(..)
            | MatchValue::ChildCount(..)
            | MatchValue::Maximum(_)
            | MatchValue::DistinctCount(_) => {}
        }
    }
    TargetFieldIndexUse::Unused
}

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

/// Infer an equality key from `where` for existential `After`/`Before`, multi-valued `Field`/`Child`, and node-only `Descendant` edges.
pub(super) fn infer_edge_key(
    edge: &StructuralEdge,
    conditions: &[MatchCondition],
    available_owner_set: &FxHashSet<Count>,
) -> EdgeKey {
    if edge.seal != Seal::Exists {
        return EdgeKey::Unkeyed;
    }
    let is_descendant = edge.navigation == Navigation::Descendant;
    let is_direct_child_or_field =
        matches!(edge.navigation, Navigation::Field(_) | Navigation::Child)
            && matches!(edge.through, EdgePath::Direct)
            && edge.target.element == MatchElement::Node;
    let eligible_nav = matches!(edge.navigation, Navigation::After | Navigation::Before)
        || (is_descendant && edge.target.element == MatchElement::Node)
        || is_direct_child_or_field;
    if !eligible_nav {
        return EdgeKey::Unkeyed;
    }
    let target_slot_set = collect_bound_shape_slots(&edge.target);
    if target_slot_set.is_empty() {
        return EdgeKey::Unkeyed;
    }
    if is_direct_child_or_field
        && conditions.iter().any(|cond| {
            reads_target_field_index(&target_slot_set, &cond.left) == TargetFieldIndexUse::Reads
                || reads_target_field_index(&target_slot_set, &cond.right)
                    == TargetFieldIndexUse::Reads
        })
    {
        return EdgeKey::Unkeyed;
    }
    let mut fallback_nested = EdgeKey::Unkeyed;
    for cond in conditions {
        if cond.comparison != Comparison::Equal {
            continue;
        }
        let (MatchValue::Read(left_slot, left_prop), MatchValue::Read(right_slot, right_prop)) =
            (&cond.left, &cond.right)
        else {
            continue;
        };
        if left_slot == right_slot
            || left_prop != right_prop
            || key_indexability(*left_prop) != KeyIndexability::Indexable
            || (is_descendant && *left_prop == MatchProperty::FieldIndex)
        {
            continue;
        }
        let left_in = if target_slot_set.get(left_slot).is_some() {
            SlotPresence::Bound
        } else {
            SlotPresence::Absent
        };
        let right_in = if target_slot_set.get(right_slot).is_some() {
            SlotPresence::Bound
        } else {
            SlotPresence::Absent
        };
        if left_in != right_in {
            let (sibling, owner) = if left_in == SlotPresence::Bound {
                (*left_slot, *right_slot)
            } else {
                (*right_slot, *left_slot)
            };
            if available_owner_set.get(&owner).is_some() {
                let candidate = EdgeKey::Equal {
                    sibling,
                    owner,
                    property: *left_prop,
                };
                let is_root = match edge.target.capture {
                    CaptureMode::Project => sibling == Count(0),
                    CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => sibling == slot,
                    CaptureMode::Local => false,
                };
                if is_root {
                    return candidate;
                }
                if fallback_nested == EdgeKey::Unkeyed {
                    fallback_nested = candidate;
                }
            }
        }
    }
    fallback_nested
}
