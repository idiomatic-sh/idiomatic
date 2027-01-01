//! Pre-indexed per-clause equality-key classification and O(deg) edge-key inference helpers.

use super::super::constants::KEY_SLOT_PREFIX;
use super::super::types::{KeyIndexability, TargetFieldIndexUse};
use super::keys_summary;
use crate::pattern_plan::concepts::lowerer_keys::types::{
    ActiveBindRun, BestKeyCandidate, ConditionKeyIndex, DescendantKeyCtx, EdgeTargetId,
    EqKeyCandidate, InlineJoinFound, InlineOwnerScope, InlineSlotAllocCtx, KeyInferState,
    KeyLookupRef, NestedJoinSearch, NestedJoinWork, PathFanout, PatternTreeSummary,
    PromotedInlineJoin, SeenRef, ShapeId, ShapeSlot, SliceSpan, SlotPresence, TargetExportState,
};
use crate::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, MatchCondition, MatchElement, MatchProperty,
    MatchValue, Navigation, Seal, Series, StructuralEdge, StructuralMatch,
};
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use ryo_relations::description::types::{MultiValuedFields, WordText};
use ryo_relations::table::types::Count;

/// Pre-index all equality key candidates and `FieldIndex`-reading slots ONCE per clause.
pub(super) fn build_condition_key_index(conditions: &[MatchCondition]) -> ConditionKeyIndex {
    let mut field_index_slots = FxHashSet::with_hasher(FxBuildHasher);
    let mut field_index_slots_list = Vec::with_capacity(conditions.len());
    let mut fi_stack: Vec<&MatchValue> = conditions
        .iter()
        .flat_map(|cond| [&cond.left, &cond.right])
        .collect();
    while let Some(cur) = fi_stack.pop() {
        match cur {
            MatchValue::Read(slot, MatchProperty::FieldIndex) => {
                if field_index_slots.insert(*slot) {
                    field_index_slots_list.push(*slot);
                }
            }
            MatchValue::Add(lhs, rhs)
            | MatchValue::Subtract(lhs, rhs)
            | MatchValue::Concat(lhs, rhs) => {
                fi_stack.push(lhs);
                fi_stack.push(rhs);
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
            | MatchValue::DistinctCount(Series::Value(inner)) => fi_stack.push(inner),
            MatchValue::Tuple(items) => fi_stack.extend(items.iter()),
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
    let mut candidates = Vec::with_capacity(conditions.len());
    let mut raw_pairs: Vec<(Count, Count)> = Vec::with_capacity(conditions.len() * 2_usize);
    for (cond_pos, cond) in conditions.iter().enumerate() {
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
            || keys_summary::key_indexability(*left_prop) != KeyIndexability::Indexable
        {
            continue;
        }
        let cand_idx = Count(candidates.len());
        candidates.push(EqKeyCandidate {
            cond_idx: Count(cond_pos),
            left_slot: *left_slot,
            right_slot: *right_slot,
            property: *left_prop,
        });
        raw_pairs.push((*left_slot, cand_idx));
        raw_pairs.push((*right_slot, cand_idx));
    }
    raw_pairs.sort_unstable_by_key(|&(slot, cand_idx)| (slot.0, cand_idx.0));
    let mut slot_cand_ranges: FxHashMap<Count, SliceSpan> = FxHashMap::with_hasher(FxBuildHasher);
    let mut active = ActiveBindRun::Empty;
    for (pos, &(slot, _)) in raw_pairs.iter().enumerate() {
        match active {
            ActiveBindRun::Empty => {
                active = ActiveBindRun::Run {
                    slot,
                    start: Count(pos),
                };
            }
            ActiveBindRun::Run {
                slot: prev_slot,
                start,
            } if prev_slot != slot => {
                slot_cand_ranges.extend([(
                    prev_slot,
                    SliceSpan {
                        start,
                        len: Count(pos.saturating_sub(start.0)),
                    },
                )]);
                active = ActiveBindRun::Run {
                    slot,
                    start: Count(pos),
                };
            }
            ActiveBindRun::Run { .. } => {}
        }
    }
    if let ActiveBindRun::Run { slot, start } = active {
        let len = Count(raw_pairs.len().saturating_sub(start.0));
        slot_cand_ranges.extend([(slot, SliceSpan { start, len })]);
    }
    let slot_cand_indices = raw_pairs
        .into_iter()
        .map(|(_, cand_idx)| cand_idx)
        .collect();
    ConditionKeyIndex {
        candidates,
        slot_cand_ranges,
        slot_cand_indices,
        field_index_slots,
        field_index_slots_list,
    }
}

/// Check in `O(min(|FI|, |target_binds|))` whether any binding in `target_id`'s subtree reads `FieldIndex`.
fn target_reads_field_index(lookup: KeyLookupRef<'_>, target_id: ShapeId) -> TargetFieldIndexUse {
    if lookup.cond_index.field_index_slots.is_empty() {
        return TargetFieldIndexUse::Unused;
    }
    let Some(entry) = lookup.summary.shapes.get(target_id.0) else {
        return TargetFieldIndexUse::Unused;
    };
    let sub_len = entry.bind_end.0.saturating_sub(entry.bind_start.0);
    if lookup.cond_index.field_index_slots_list.len() <= sub_len {
        for &slot in &lookup.cond_index.field_index_slots_list {
            if keys_summary::summary_slot_presence(lookup.summary, target_id, slot)
                == SlotPresence::Bound
            {
                return TargetFieldIndexUse::Reads;
            }
        }
    } else if let Some(slice) = lookup
        .summary
        .preorder_bindings
        .get(entry.bind_start.0..entry.bind_end.0)
    {
        for binding in slice {
            if binding.non_binding_depth == entry.non_binding_depth
                && lookup.cond_index.field_index_slots.contains(&binding.slot)
            {
                return TargetFieldIndexUse::Reads;
            }
        }
    } else {
        // Out-of-range binding slice carries no FieldIndex reads.
    }
    TargetFieldIndexUse::Unused
}

/// Slice of candidate indices incident to `slot` in ascending `cond_idx` order.
fn slot_candidate_slice(cond_index: &ConditionKeyIndex, slot: Count) -> &[Count] {
    let Some(&span) = cond_index.slot_cand_ranges.get(&slot) else {
        return &[];
    };
    let end = span.start.0.saturating_add(span.len.0);
    match cond_index.slot_cand_indices.get(span.start.0..end) {
        Some(slice) => slice,
        None => &[],
    }
}

/// Find the earliest matching equality candidate for `sibling` beating `current_best` (if any).
fn find_best_cand_for_slot(
    sibling: Count,
    target_id: ShapeId,
    lookup: KeyLookupRef<'_>,
    available_owner_set: &FxHashSet<Count>,
    forbid_field_index: SeenRef,
    current_best: BestKeyCandidate,
) -> BestKeyCandidate {
    for &cand_idx in slot_candidate_slice(lookup.cond_index, sibling) {
        let Some(&cand) = lookup.cond_index.candidates.get(cand_idx.0) else {
            continue;
        };
        if let BestKeyCandidate::Found { cond_idx, .. } = current_best
            && cand.cond_idx.0 >= cond_idx.0
        {
            break;
        }
        if forbid_field_index == SeenRef::Yes && cand.property == MatchProperty::FieldIndex {
            continue;
        }
        let owner = if cand.left_slot == sibling {
            cand.right_slot
        } else {
            cand.left_slot
        };
        if available_owner_set.contains(&owner)
            && keys_summary::summary_slot_presence(lookup.summary, target_id, owner)
                == SlotPresence::Absent
        {
            return BestKeyCandidate::Found {
                cond_idx: cand.cond_idx,
                key: EdgeKey::Equal {
                    sibling,
                    owner,
                    property: cand.property,
                },
            };
        }
    }
    current_best
}

/// Search iteratively along `Seal::Exists` edges for a promotable nested inline equality join.
pub(super) fn search_nested_join<'a>(
    summary: &PatternTreeSummary,
    owner_set: &FxHashSet<Count>,
    multi_valued_fields: MultiValuedFields,
    export_state: TargetExportState,
    target_id: ShapeId,
    target: &'a mut StructuralMatch,
) -> NestedJoinSearch<'a> {
    let mut stack: Vec<NestedJoinWork<'a>> = Vec::with_capacity(4_usize);
    let mut visits = Count::ZERO;
    stack.extend(
        target
            .edges
            .iter_mut()
            .enumerate()
            .rev()
            .filter_map(|(edge_idx, child)| {
                if child.seal != Seal::Exists
                    || child.key != EdgeKey::Unkeyed
                    || child.navigation == Navigation::Descendant
                {
                    return None;
                }
                let EdgeTargetId::At(child_id) =
                    keys_summary::edge_target_id(summary, target_id, Count(edge_idx))
                else {
                    return None;
                };
                if keys_summary::summary_has_inline_eq_join(summary, child_id) == SeenRef::No {
                    return None;
                }
                let fanout = keys_summary::path_fanout(child, multi_valued_fields);
                Some(NestedJoinWork {
                    cur_id: child_id,
                    shape: &mut child.target,
                    fanout,
                })
            }),
    );
    while let Some(item) = stack.pop() {
        visits.0 = visits.0.saturating_add(1);
        let local_safe = matches!(
            item.shape.capture,
            CaptureMode::Project | CaptureMode::Operand(_)
        ) || export_state == TargetExportState::ProbeOnly
            || item.fanout == PathFanout::Single;
        if local_safe
            && let InlineJoinFound::Found {
                test_idx,
                owner,
                property,
            } = keys_summary::find_inline_join(item.shape, owner_set)
        {
            return NestedJoinSearch {
                found: PromotedInlineJoin::Found {
                    shape_id: item.cur_id,
                    shape: item.shape,
                    test_idx,
                    owner,
                    property,
                },
                visits,
            };
        }
        stack.extend(item.shape.edges.iter_mut().enumerate().rev().filter_map(
            |(edge_idx, child)| {
                if child.seal != Seal::Exists
                    || child.key != EdgeKey::Unkeyed
                    || child.navigation == Navigation::Descendant
                {
                    return None;
                }
                let EdgeTargetId::At(child_id) =
                    keys_summary::edge_target_id(summary, item.cur_id, Count(edge_idx))
                else {
                    return None;
                };
                if keys_summary::summary_has_inline_eq_join(summary, child_id) == SeenRef::No {
                    return None;
                }
                let next_fanout = if item.fanout == PathFanout::Multiple
                    || keys_summary::path_fanout(child, multi_valued_fields) == PathFanout::Multiple
                {
                    PathFanout::Multiple
                } else {
                    PathFanout::Single
                };
                Some(NestedJoinWork {
                    cur_id: child_id,
                    shape: &mut child.target,
                    fanout: next_fanout,
                })
            },
        ));
    }
    NestedJoinSearch {
        found: PromotedInlineJoin::Absent,
        visits,
    }
}

/// Allocate or reuse a dense capture slot on `ctx.shape`, recording any synthetic slot in `summary`.
pub(super) fn allocate_inline_key_slot(
    ctx: &mut InlineSlotAllocCtx<'_, '_>,
    shape_id: ShapeId,
) -> Count {
    match ctx.shape.capture {
        CaptureMode::Project => Count(0),
        CaptureMode::Operand(index) | CaptureMode::KeyOnly(index) => index,
        CaptureMode::Local => {
            let index = Count::from(ctx.state.names.len());
            let mut label = String::with_capacity(24);
            label.push_str(KEY_SLOT_PREFIX);
            let digits = usize::from(index).to_string();
            label.push_str(&digits);
            ctx.state.names.push(WordText::from(label));
            ctx.shape.capture = CaptureMode::KeyOnly(index);
            keys_summary::record_summary_key_slot(&mut ctx.state.summary, shape_id, index);
            index
        }
    }
}

/// Borrow the owner slot set selected by `scope` without cloning.
fn resolve_inline_owners<'a>(
    state: &'a KeyInferState<'_>,
    scope: InlineOwnerScope<'a>,
) -> &'a FxHashSet<Count> {
    match scope {
        InlineOwnerScope::AllOwners => &state.owner_set,
        InlineOwnerScope::Restricted => &state.restricted_owners,
        InlineOwnerScope::SiblingScratch => &state.sibling_scratch,
        InlineOwnerScope::Borrowed(set) => set,
    }
}

/// Returns [`SeenRef::Yes`] when `target` carries a direct positional `After`/`Before` sibling edge
/// that forces `ChildAxis` (`pos_filter != Any`) in the direct-match VM, making `EdgeKey::Equal` invalid.
fn target_has_sibling_pos_filter(target: &StructuralMatch) -> SeenRef {
    let has_pos = target.edges.iter().any(|child| {
        matches!(child.navigation, Navigation::After | Navigation::Before)
            && child.target.element == MatchElement::Node
            && (matches!(
                child.seal,
                Seal::Exists | Seal::First | Seal::Last | Seal::MoreThan(_)
            ) || matches!(child.seal, Seal::Count(count) if count.0 > 0))
    });
    if has_pos { SeenRef::Yes } else { SeenRef::No }
}

/// Infer an equality key from inline `StructuralTest::Join { comparison: Equal, .. }`
/// on `ctx.edge.target` (or nested along `Seal::Exists` inside `ctx.edge.target`) for
/// `Seal::Exists | Seal::Absent | Seal::First | Seal::Last` sibling (`After`/`Before`)
/// or direct node-only `Field`/`Child` edges.
pub(super) fn infer_inline_join_edge_key(
    ctx: &mut DescendantKeyCtx<'_, '_>,
    target_id: ShapeId,
    scope: InlineOwnerScope<'_>,
) {
    if ctx.edge.key != EdgeKey::Unkeyed
        || !matches!(
            ctx.edge.seal,
            Seal::Exists | Seal::Absent | Seal::First | Seal::Last
        )
    {
        return;
    }
    let is_direct_child_or_field = matches!(
        ctx.edge.navigation,
        Navigation::Field(_) | Navigation::Child
    ) && matches!(ctx.edge.through, EdgePath::Direct)
        && ctx.edge.target.element == MatchElement::Node;
    let eligible_nav = matches!(ctx.edge.navigation, Navigation::After | Navigation::Before)
        || is_direct_child_or_field;
    if !eligible_nav {
        return;
    }
    if resolve_inline_owners(ctx.state, scope).is_empty() {
        return;
    }
    if is_direct_child_or_field
        && (target_reads_field_index(
            KeyLookupRef {
                summary: &ctx.state.summary,
                cond_index: &ctx.state.cond_index,
            },
            target_id,
        ) == TargetFieldIndexUse::Reads
            || target_has_sibling_pos_filter(&ctx.edge.target) == SeenRef::Yes)
    {
        return;
    }
    let root_join = {
        let owners = resolve_inline_owners(ctx.state, scope);
        keys_summary::find_inline_join(&ctx.edge.target, owners)
    };
    if let InlineJoinFound::Found {
        owner, property, ..
    } = root_join
    {
        let mut alloc = InlineSlotAllocCtx {
            state: ctx.state,
            shape: &mut ctx.edge.target,
        };
        let sibling = allocate_inline_key_slot(&mut alloc, target_id);
        ctx.edge.key = EdgeKey::Equal {
            sibling,
            owner,
            property,
        };
        return;
    }
    if keys_summary::summary_has_inline_eq_join(&ctx.state.summary, target_id) == SeenRef::No {
        return;
    }
    let export_state = if ctx.edge.seal == Seal::Absent
        || keys_summary::summary_has_user_bound(&ctx.state.summary, target_id) == SeenRef::No
    {
        TargetExportState::ProbeOnly
    } else {
        TargetExportState::Exporting
    };
    let NestedJoinSearch { found, visits } = {
        let owners = resolve_inline_owners(ctx.state, scope);
        search_nested_join(
            &ctx.state.summary,
            owners,
            ctx.state.multi_valued_fields,
            export_state,
            target_id,
            &mut ctx.edge.target,
        )
    };
    ctx.state.shape_visits.0 = ctx.state.shape_visits.0.saturating_add(visits.0);
    let PromotedInlineJoin::Found {
        shape_id,
        shape: cur,
        test_idx,
        owner,
        property,
    } = found
    else {
        return;
    };
    let mut alloc = InlineSlotAllocCtx {
        state: ctx.state,
        shape: cur,
    };
    let sibling = allocate_inline_key_slot(&mut alloc, shape_id);
    drop(alloc.shape.tests.remove(test_idx.0));
    ctx.edge.key = EdgeKey::Equal {
        sibling,
        owner,
        property,
    };
}

/// Infer an equality key from pre-indexed clause conditions for existential `After`/`Before`,
/// multi-valued `Field`/`Child`, and node-only `Descendant` edges without Θ(N²) rescans.
pub(super) fn infer_edge_key(
    edge: &StructuralEdge,
    target_id: ShapeId,
    lookup: KeyLookupRef<'_>,
    available_owner_set: &FxHashSet<Count>,
) -> EdgeKey {
    if edge.seal != Seal::Exists
        || lookup.cond_index.candidates.is_empty()
        || available_owner_set.is_empty()
    {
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
    let Some(entry) = lookup.summary.shapes.get(target_id.0) else {
        return EdgeKey::Unkeyed;
    };
    if entry.bind_start.0 == entry.bind_end.0 {
        return EdgeKey::Unkeyed;
    }
    if is_direct_child_or_field
        && (target_reads_field_index(lookup, target_id) == TargetFieldIndexUse::Reads
            || target_has_sibling_pos_filter(&edge.target) == SeenRef::Yes)
    {
        return EdgeKey::Unkeyed;
    }
    let forbid_field_index = if is_descendant {
        SeenRef::Yes
    } else {
        SeenRef::No
    };
    if let ShapeSlot::Slot(root_slot) = keys_summary::shape_slot(&edge.target)
        && let BestKeyCandidate::Found { key, .. } = find_best_cand_for_slot(
            root_slot,
            target_id,
            lookup,
            available_owner_set,
            forbid_field_index,
            BestKeyCandidate::None,
        )
    {
        return key;
    }
    let Some(bindings) = lookup
        .summary
        .preorder_bindings
        .get(entry.bind_start.0..entry.bind_end.0)
    else {
        return EdgeKey::Unkeyed;
    };
    let mut best = BestKeyCandidate::None;
    for binding in bindings {
        if binding.non_binding_depth == entry.non_binding_depth {
            best = find_best_cand_for_slot(
                binding.slot,
                target_id,
                lookup,
                available_owner_set,
                forbid_field_index,
                best,
            );
        }
    }
    match best {
        BestKeyCandidate::Found { key, .. } => key,
        BestKeyCandidate::None => EdgeKey::Unkeyed,
    }
}
