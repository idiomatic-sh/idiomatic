//! Iterative bottom-up validation of descendant and sibling scan bounds.

use super::super::types::{ScanRollup, SlotWalkItem, WordKey};
use super::invert_selectivity;
use super::scans_frame;
use crate::pattern_plan::types::{
    EdgeKey, EmissionPolicy, MatchClause, MatchExtent, MatchValue, PatternFault, PolicyRequest,
    PolicyScope, Series, SpanBound, StructuralMatch,
};
use rustc_hash::{FxBuildHasher, FxHashSet};
use ryo_relations::description::types::{KindVocabulary, MultiValuedFields};
use ryo_relations::table::types::Count;

/// Seed external capture slots referenced by a clause's extent and suppression policy.
fn seed_clause_external_slots(clause: &MatchClause) -> FxHashSet<Count> {
    let mut external = FxHashSet::with_hasher(FxBuildHasher);
    external.extend([Count(0)]);
    let add_bound = |bound: SpanBound, set: &mut FxHashSet<Count>| match bound {
        SpanBound::Start(slot)
        | SpanBound::End(slot)
        | SpanBound::LineStart(slot)
        | SpanBound::NextLine(slot) => set.extend([slot]),
    };
    match clause.extent {
        MatchExtent::Span(slot)
        | MatchExtent::Exclude(slot)
        | MatchExtent::ExcludeSpan(slot)
        | MatchExtent::Keyed(slot) => external.extend([slot]),
        MatchExtent::Bounds(lhs, rhs) => {
            add_bound(lhs, &mut external);
            add_bound(rhs, &mut external);
        }
        MatchExtent::First | MatchExtent::Single | MatchExtent::Line => {}
    }
    if let EmissionPolicy::Suppress(PolicyRequest {
        owner: PolicyScope::Binding(slot),
        ..
    }) = &clause.suppression
    {
        external.extend([*slot]);
    }
    external
}

/// Collect `EdgeKey::Equal.sibling` slots never referenced anywhere outside their own key.
fn collect_key_only_slots(clause: &MatchClause) -> FxHashSet<Count> {
    let mut external = seed_clause_external_slots(clause);
    let mut key_siblings = FxHashSet::with_hasher(FxBuildHasher);
    let mut shape_stack = vec![&clause.root];
    let mut val_stack: Vec<SlotWalkItem<'_>> = clause
        .conditions
        .iter()
        .chain(
            clause
                .or_groups
                .iter()
                .flat_map(|group| group.0.iter().flat_map(|branch| branch.iter())),
        )
        .flat_map(|cond| {
            [
                SlotWalkItem::Value(&cond.left),
                SlotWalkItem::Value(&cond.right),
            ]
        })
        .collect();
    while let Some(item) = val_stack.pop() {
        match item {
            SlotWalkItem::Value(cur) => match cur {
                MatchValue::Read(slot, _)
                | MatchValue::LeadingGap(slot)
                | MatchValue::TrailingGap(slot)
                | MatchValue::AncestorCount(slot, _)
                | MatchValue::ChildCount(slot, _) => external.extend([*slot]),
                MatchValue::Between(lhs, rhs) => external.extend([*lhs, *rhs]),
                MatchValue::Maximum(series) | MatchValue::DistinctCount(series) => {
                    val_stack.push(SlotWalkItem::Series(series));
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
                | MatchValue::CountInFile(inner) => val_stack.push(SlotWalkItem::Value(inner)),
                MatchValue::Tuple(items) => val_stack.extend(items.iter().map(SlotWalkItem::Value)),
                MatchValue::Concat(lhs, rhs)
                | MatchValue::Add(lhs, rhs)
                | MatchValue::Subtract(lhs, rhs) => {
                    val_stack.push(SlotWalkItem::Value(lhs));
                    val_stack.push(SlotWalkItem::Value(rhs));
                }
                MatchValue::Path(_)
                | MatchValue::Bytes(_)
                | MatchValue::ByteSet(_)
                | MatchValue::TupleSet(_)
                | MatchValue::Number(_) => {}
            },
            SlotWalkItem::Series(cur) => match cur {
                Series::Start(slot) | Series::Column(slot, _) => external.extend([*slot]),
                Series::Difference(lhs, rhs) | Series::PriorMax(lhs, rhs) => {
                    val_stack.push(SlotWalkItem::Series(lhs));
                    val_stack.push(SlotWalkItem::Series(rhs));
                }
                Series::Value(inner) => val_stack.push(SlotWalkItem::Value(inner)),
            },
        }
    }
    while let Some(cur) = shape_stack.pop() {
        external.extend(
            cur.tests
                .iter()
                .filter_map(|test| invert_selectivity::join_test_slot(test).break_value()),
        );
        key_siblings.extend(cur.edges.iter().filter_map(|edge| match edge.key {
            EdgeKey::Equal { sibling, .. } => Some(sibling),
            EdgeKey::Unkeyed => None,
        }));
        external.extend(cur.edges.iter().filter_map(|edge| match edge.key {
            EdgeKey::Equal { owner, .. } => Some(owner),
            EdgeKey::Unkeyed => None,
        }));
        shape_stack.extend(cur.edges.iter().map(|edge| &edge.target));
    }
    let mut kept = FxHashSet::with_hasher(FxBuildHasher);
    for slot in key_siblings {
        if matches!(external.get(&slot), None) {
            kept.extend([slot]);
        }
    }
    kept
}

/// Run iterative post-order descendant and sibling scan validation over `root`.
fn analyze_scans(
    root: &StructuralMatch,
    vocabulary: &KindVocabulary,
    multi_valued_fields: MultiValuedFields,
    key_only_slots: &FxHashSet<Count>,
) -> Result<(), PatternFault> {
    let initial = scans_frame::init_scan_frame(root, key_only_slots);
    if root.edges.is_empty() {
        return Ok(());
    }
    let root_set: FxHashSet<WordKey<'_>> = vocabulary
        .roots
        .iter()
        .map(|word| WordKey(word.as_ref()))
        .collect();
    let mut stack = vec![initial];
    loop {
        let next_child = match stack.last() {
            Some(frame) => frame
                .shape
                .edges
                .get(frame.next_edge.0)
                .map(|edge| &edge.target),
            None => return Err(PatternFault::Element),
        };
        if let Some(child_shape) = next_child {
            stack.push(scans_frame::init_scan_frame(child_shape, key_only_slots));
            continue;
        }
        let Some(finished) = stack.pop() else {
            return Err(PatternFault::Element);
        };
        let summary = ScanRollup {
            descendants: finished.descendants,
            range_siblings: finished.range_siblings,
            cardinality: finished.cardinality,
            has_capture: finished.has_capture,
        };
        if let Some(parent) = stack.last_mut() {
            let Some(edge) = parent.shape.edges.get(parent.next_edge.0) else {
                return Err(PatternFault::Element);
            };
            parent.next_edge.0 += 1;
            scans_frame::merge_scan_child(
                parent,
                edge,
                &summary,
                vocabulary,
                &root_set,
                multi_valued_fields,
            )?;
        } else {
            return Ok(());
        }
    }
}

/// Validate descendant and sibling scan bounds on a standalone `StructuralMatch`.
pub(super) fn check_descendant_scans(
    root: &StructuralMatch,
    vocabulary: &KindVocabulary,
    multi_valued_fields: MultiValuedFields,
) -> Result<(), PatternFault> {
    let empty = FxHashSet::with_hasher(FxBuildHasher);
    analyze_scans(root, vocabulary, multi_valued_fields, &empty)
}

/// Validate descendant and sibling scan bounds on a complete `MatchClause`.
pub(super) fn check_clause_scans(
    clause: &MatchClause,
    vocabulary: &KindVocabulary,
    multi_valued_fields: MultiValuedFields,
) -> Result<(), PatternFault> {
    let key_only = collect_key_only_slots(clause);
    analyze_scans(&clause.root, vocabulary, multi_valued_fields, &key_only)
}
