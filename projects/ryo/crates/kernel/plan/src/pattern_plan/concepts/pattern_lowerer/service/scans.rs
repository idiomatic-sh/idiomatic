//! Iterative bottom-up validation of descendant and sibling scan bounds.

use super::super::types::{
    AscentState, AscentWalkItem, EdgeFanout, OwnerPathKind, RootSelectivity, ScanRollup,
    SlotWalkItem, WordKey,
};
use super::invert_selectivity;
use super::scans_frame;
use crate::pattern_plan::concepts::lowerer_invert::types::InvertPresence;
use crate::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, MatchClause, MatchCondition,
    MatchElement, MatchExtent, MatchProperty, MatchValue, Navigation, PatternFault, PolicyRequest,
    PolicyScope, Seal, Series, SpanBound, StructuralEdge, StructuralMatch, StructuralTest,
};
use rustc_hash::{FxBuildHasher, FxHashSet};
use ryo_relations::description::types::{FieldMultiplicity, KindVocabulary, MultiValuedFields};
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
        MatchExtent::Bounds(lhs, rhs) | MatchExtent::ExcludeBounds(lhs, rhs) => {
            add_bound(lhs, &mut external);
            add_bound(rhs, &mut external);
        }
        MatchExtent::First | MatchExtent::Single | MatchExtent::Line | MatchExtent::ExcludeLine => {
        }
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

/// Check whether `root` contains any `EdgeKey::Equal` edge anywhere in its tree.
fn shape_has_equal_key(root: &StructuralMatch) -> InvertPresence {
    if root.edges.is_empty() {
        return InvertPresence::No;
    }
    let mut stack = vec![root.edges.as_slice()];
    while let Some(edges) = stack.pop() {
        let Some((edge, rest)) = edges.split_first() else {
            continue;
        };
        if !rest.is_empty() {
            stack.push(rest);
        }
        if matches!(edge.key, EdgeKey::Equal { .. }) {
            return InvertPresence::Yes;
        }
        if !edge.target.edges.is_empty() {
            stack.push(edge.target.edges.as_slice());
        }
    }
    InvertPresence::No
}

/// Collect `EdgeKey::Equal.sibling` slots never referenced anywhere outside their own key.
fn collect_key_only_slots(clause: &MatchClause) -> FxHashSet<Count> {
    if shape_has_equal_key(&clause.root) == InvertPresence::No {
        return FxHashSet::with_hasher(FxBuildHasher);
    }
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
            unkeyed_descendants: finished.unkeyed_descendants,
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

/// Reject unkeyed `After`/`Before` sibling scans outside O(1) positional bounds or root/single-path `First`/`Last` probes.
fn check_unkeyed_sibling_scans(
    root: &StructuralMatch,
    multi_valued_fields: MultiValuedFields,
) -> Result<(), PatternFault> {
    if root.edges.is_empty() {
        return Ok(());
    }
    let mut stack: Vec<(&[StructuralEdge], OwnerPathKind)> =
        vec![(root.edges.as_slice(), OwnerPathKind::Single)];
    while let Some((edges, owner_path)) = stack.pop() {
        let Some((edge, rest)) = edges.split_first() else {
            continue;
        };
        if !rest.is_empty() {
            stack.push((rest, owner_path));
        }
        if matches!(edge.navigation, Navigation::After | Navigation::Before)
            && edge.key == EdgeKey::Unkeyed
        {
            let pure_positional_boundary = matches!(
                edge.seal,
                Seal::First | Seal::Last | Seal::Absent | Seal::Count(_) | Seal::MoreThan(_)
            ) && edge.target.edges.is_empty()
                && edge.target.tests.is_empty();
            let single_owner_first_last = owner_path == OwnerPathKind::Single
                && matches!(edge.seal, Seal::First | Seal::Last)
                && edge.target.edges.is_empty();
            if !(pure_positional_boundary || single_owner_first_last) {
                return Err(PatternFault::UnkeyedSiblingScanForbidden);
            }
        }
        if !edge.target.edges.is_empty() {
            let next_path = if owner_path == OwnerPathKind::Single
                && scans_frame::edge_fanout(edge, multi_valued_fields) == EdgeFanout::Single
            {
                OwnerPathKind::Single
            } else {
                OwnerPathKind::Multiple
            };
            stack.push((edge.target.edges.as_slice(), next_path));
        }
    }
    Ok(())
}

/// Classify whether a finalized clause root carries positive self-selectivity (or is a lexical/file root).
fn root_has_self_selectivity(
    root: &StructuralMatch,
    conditions: &[MatchCondition],
    multi_valued_fields: MultiValuedFields,
) -> RootSelectivity {
    if matches!(root.element, MatchElement::File | MatchElement::Line) {
        return RootSelectivity::Selective;
    }
    let selective_slots = invert_selectivity::index_selective_condition_slots(conditions);
    if invert_selectivity::shape_condition_selectivity(root, &selective_slots)
        == InvertPresence::Yes
    {
        return RootSelectivity::Selective;
    }
    let mut test_slices: Vec<&[StructuralTest]> = Vec::with_capacity(1_usize + root.edges.len());
    if !root.tests.is_empty() {
        test_slices.push(root.tests.as_slice());
    }
    for edge in &root.edges {
        if let Navigation::Field(field) = edge.navigation
            && multi_valued_fields[field] == FieldMultiplicity::Single
            && edge.through == EdgePath::Direct
            && matches!(edge.seal, Seal::Exists | Seal::First | Seal::Last)
        {
            if invert_selectivity::shape_condition_selectivity(&edge.target, &selective_slots)
                == InvertPresence::Yes
            {
                return RootSelectivity::Selective;
            }
            if !edge.target.tests.is_empty() {
                test_slices.push(edge.target.tests.as_slice());
            }
        }
    }
    while let Some(tests) = test_slices.pop() {
        let Some((test, rest)) = tests.split_first() else {
            continue;
        };
        if invert_selectivity::is_selective_test(test) == InvertPresence::Yes {
            return RootSelectivity::Selective;
        }
        if !rest.is_empty() {
            test_slices.push(rest);
        }
    }
    RootSelectivity::Unselective
}

/// Returns [`InvertPresence::Yes`] when any local test on a single-valued step target is selective.
fn target_has_selective_test(tests: &[StructuralTest]) -> InvertPresence {
    for test in tests {
        if invert_selectivity::is_selective_test(test) == InvertPresence::Yes {
            return InvertPresence::Yes;
        }
    }
    InvertPresence::No
}

/// Collect capture slots bounded to a single positional element by an exact `FieldIndex` equality condition.
fn collect_field_index_eq_slots(clause: &MatchClause) -> FxHashSet<Count> {
    let mut bounded = FxHashSet::with_hasher(FxBuildHasher);
    for cond in &clause.conditions {
        if cond.comparison != Comparison::Equal {
            continue;
        }
        if let MatchValue::Read(slot, MatchProperty::FieldIndex) = cond.left {
            bounded.extend([slot]);
        }
        if let MatchValue::Read(slot, MatchProperty::FieldIndex) = cond.right {
            bounded.extend([slot]);
        }
    }
    bounded
}

/// Returns [`InvertPresence::Yes`] when `edge` selects a single positional element of a field via exact `FieldIndex` equality.
fn is_field_index_bounded(
    edge: &StructuralEdge,
    field_index_eq_slots: &FxHashSet<Count>,
) -> InvertPresence {
    if !matches!(edge.navigation, Navigation::Field(_)) {
        return InvertPresence::No;
    }
    if let CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) = edge.target.capture
        && field_index_eq_slots.contains(&slot)
    {
        return InvertPresence::Yes;
    }
    for test in &edge.target.tests {
        if matches!(
            test,
            StructuralTest::Join {
                comparison: Comparison::Equal,
                self_prop: MatchProperty::FieldIndex,
                ..
            }
        ) {
            return InvertPresence::Yes;
        }
    }
    InvertPresence::No
}

/// Reject finalized clauses where an unselective root (directly or after unselective single-valued steps)
/// walks upward into a descendant or unkeyed multi-valued fan-out.
fn check_up_then_fan_out(
    clause: &MatchClause,
    multi_valued_fields: MultiValuedFields,
) -> Result<(), PatternFault> {
    if root_has_self_selectivity(&clause.root, &clause.conditions, multi_valued_fields)
        == RootSelectivity::Selective
    {
        return Ok(());
    }
    if clause.root.edges.is_empty() {
        return Ok(());
    }
    let field_index_eq_slots = collect_field_index_eq_slots(clause);
    let mut stack: Vec<AscentWalkItem<'_>> = Vec::with_capacity(8_usize);
    stack.push(AscentWalkItem {
        edges: clause.root.edges.as_slice(),
        state: AscentState::BeforeAscent,
    });
    while let Some(item) = stack.pop() {
        let Some((edge, rest)) = item.edges.split_first() else {
            continue;
        };
        if !rest.is_empty() {
            stack.push(AscentWalkItem {
                edges: rest,
                state: item.state,
            });
        }
        match item.state {
            AscentState::BeforeAscent => {
                if matches!(
                    edge.navigation,
                    Navigation::Parent | Navigation::Ancestor | Navigation::Nearest
                ) {
                    if !edge.target.edges.is_empty() {
                        stack.push(AscentWalkItem {
                            edges: edge.target.edges.as_slice(),
                            state: AscentState::AfterAscent,
                        });
                    }
                } else if !edge.target.edges.is_empty()
                    && scans_frame::edge_fanout(edge, multi_valued_fields) == EdgeFanout::Single
                    && target_has_selective_test(edge.target.tests.as_slice()) == InvertPresence::No
                {
                    stack.push(AscentWalkItem {
                        edges: edge.target.edges.as_slice(),
                        state: AscentState::BeforeAscent,
                    });
                }
            }
            AscentState::AfterAscent => {
                if edge.key != EdgeKey::Unkeyed {
                    continue;
                }
                if is_field_index_bounded(edge, &field_index_eq_slots) == InvertPresence::Yes {
                    if !edge.target.edges.is_empty() {
                        stack.push(AscentWalkItem {
                            edges: edge.target.edges.as_slice(),
                            state: AscentState::AfterAscent,
                        });
                    }
                    continue;
                }
                let is_trivial_count = matches!(edge.seal, Seal::Count(_) | Seal::MoreThan(_))
                    && edge.target.kinds.is_empty()
                    && edge.target.tests.is_empty()
                    && edge.target.edges.is_empty();
                if !is_trivial_count
                    && (matches!(
                        edge.navigation,
                        Navigation::Descendant
                            | Navigation::Child
                            | Navigation::After
                            | Navigation::Before
                    ) || scans_frame::edge_multi_field_fanout(edge, multi_valued_fields)
                        == EdgeFanout::Multiple)
                {
                    return Err(PatternFault::UpThenFanOutForbidden);
                }
                if !edge.target.edges.is_empty() {
                    stack.push(AscentWalkItem {
                        edges: edge.target.edges.as_slice(),
                        state: AscentState::AfterAscent,
                    });
                }
            }
        }
    }
    Ok(())
}

/// Validate descendant and sibling scan bounds on a standalone `StructuralMatch`.
pub(super) fn check_descendant_scans(
    root: &StructuralMatch,
    vocabulary: &KindVocabulary,
    multi_valued_fields: MultiValuedFields,
) -> Result<(), PatternFault> {
    let empty = FxHashSet::with_hasher(FxBuildHasher);
    analyze_scans(root, vocabulary, multi_valued_fields, &empty)?;
    check_unkeyed_sibling_scans(root, multi_valued_fields)
}

/// Validate descendant and sibling scan bounds on a complete `MatchClause`.
pub(super) fn check_clause_scans(
    clause: &MatchClause,
    vocabulary: &KindVocabulary,
    multi_valued_fields: MultiValuedFields,
) -> Result<(), PatternFault> {
    let key_only = collect_key_only_slots(clause);
    analyze_scans(&clause.root, vocabulary, multi_valued_fields, &key_only)?;
    check_unkeyed_sibling_scans(&clause.root, multi_valued_fields)?;
    check_up_then_fan_out(clause, multi_valued_fields)
}
