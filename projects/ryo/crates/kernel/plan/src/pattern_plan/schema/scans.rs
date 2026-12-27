//! Iterative bottom-up validation of descendant and sibling scan bounds.

use crate::pattern_plan::types::{
    CaptureMode, EdgeKey, EdgePath, EmissionPolicy, MatchClause, MatchExtent, MatchValue,
    Navigation, PatternFault, PolicyRequest, PolicyScope, Seal, Series, SpanBound, StructuralEdge,
    StructuralMatch, StructuralTest, WrapperField,
};
use rustc_hash::FxHashSet;
use ryo_relations::description::types::FieldCode;
use ryo_relations::description::types::{FieldMultiplicity, KindVocabulary, MultiValuedFields};
use ryo_table::table::types::Count;

/// Unified worklist item for collecting capture slots across `MatchValue` and `Series`.
enum SlotWalkItem<'a> {
    /// Scalar expression node.
    Value(&'a MatchValue),
    /// Window series node.
    Series(&'a Series),
}

/// Cohesive collector gathering external capture slots and key-only candidate slots across a clause.
struct ExternalSlotCollector<'a> {
    /// Accumulated externally referenced capture slots.
    external: FxHashSet<Count>,
    /// Candidate sibling slots referenced by `EdgeKey::Equal`.
    key_siblings: FxHashSet<Count>,
    /// Explicit traversal stack over structural shapes.
    shape_stack: Vec<&'a StructuralMatch>,
}

impl<'a> ExternalSlotCollector<'a> {
    /// Record outer slot references and child edges from one `StructuralMatch`.
    fn visit_shape(&mut self, cur: &'a StructuralMatch) {
        for test in &cur.tests {
            if let StructuralTest::Join { other_slot, .. } = test {
                self.external.extend([*other_slot]);
            }
        }
        for edge in &cur.edges {
            if let EdgeKey::Equal { sibling, owner, .. } = edge.key {
                self.key_siblings.extend([sibling]);
                self.external.extend([owner]);
            }
            self.shape_stack.push(&edge.target);
        }
    }

    /// Collect all capture slots read anywhere inside `value` in a single unified worklist pass.
    fn collect_value(&mut self, value: &MatchValue) {
        let mut stack = vec![SlotWalkItem::Value(value)];
        while let Some(item) = stack.pop() {
            match item {
                SlotWalkItem::Value(cur) => match cur {
                    MatchValue::Read(slot, _)
                    | MatchValue::LeadingGap(slot)
                    | MatchValue::TrailingGap(slot)
                    | MatchValue::AncestorCount(slot, _)
                    | MatchValue::ChildCount(slot, _) => {
                        self.external.extend([*slot]);
                    }
                    MatchValue::Between(lhs, rhs) => {
                        self.external.extend([*lhs, *rhs]);
                    }
                    MatchValue::Maximum(series) | MatchValue::DistinctCount(series) => {
                        stack.push(SlotWalkItem::Series(series));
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
                    | MatchValue::CountInFile(inner) => stack.push(SlotWalkItem::Value(inner)),
                    MatchValue::Tuple(items) => {
                        stack.extend(items.iter().map(SlotWalkItem::Value));
                    }
                    MatchValue::Concat(lhs, rhs)
                    | MatchValue::Add(lhs, rhs)
                    | MatchValue::Subtract(lhs, rhs) => {
                        stack.push(SlotWalkItem::Value(lhs));
                        stack.push(SlotWalkItem::Value(rhs));
                    }
                    MatchValue::Path(_)
                    | MatchValue::Bytes(_)
                    | MatchValue::ByteSet(_)
                    | MatchValue::TupleSet(_)
                    | MatchValue::Number(_) => {}
                },
                SlotWalkItem::Series(cur) => match cur {
                    Series::Start(slot) | Series::Column(slot, _) => {
                        self.external.extend([*slot]);
                    }
                    Series::Difference(lhs, rhs) | Series::PriorMax(lhs, rhs) => {
                        stack.push(SlotWalkItem::Series(lhs));
                        stack.push(SlotWalkItem::Series(rhs));
                    }
                    Series::Value(inner) => stack.push(SlotWalkItem::Value(inner)),
                },
            }
        }
    }
}

/// Collect `EdgeKey::Equal.sibling` slots that are never referenced anywhere outside their own key.
fn collect_key_only_slots(clause: &MatchClause) -> FxHashSet<Count> {
    let mut collector = ExternalSlotCollector {
        external: FxHashSet::default(),
        key_siblings: FxHashSet::default(),
        shape_stack: vec![&clause.root],
    };
    collector.external.extend([Count(0)]);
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
        | MatchExtent::Keyed(slot) => collector.external.extend([slot]),
        MatchExtent::Bounds(lhs, rhs) => {
            add_bound(lhs, &mut collector.external);
            add_bound(rhs, &mut collector.external);
        }
        MatchExtent::First | MatchExtent::Single | MatchExtent::Line => {}
    }
    if let EmissionPolicy::Suppress(PolicyRequest {
        owner: PolicyScope::Binding(slot),
        ..
    }) = &clause.suppression
    {
        collector.external.extend([*slot]);
    }
    for cond in clause.conditions.iter().chain(
        clause
            .or_groups
            .iter()
            .flat_map(|group| group.0.iter().flat_map(|branch| branch.iter())),
    ) {
        collector.collect_value(&cond.left);
        collector.collect_value(&cond.right);
    }
    while let Some(cur) = collector.shape_stack.pop() {
        collector.visit_shape(cur);
    }
    collector
        .key_siblings
        .retain(|slot| !collector.external.contains(slot));
    collector.key_siblings
}

/// Upper bound on rows emitted by a lowered structural subtree for one matched owner element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RowCardinality {
    /// Produces at most one binding row per matched element.
    AtMostOne,
    /// May produce multiple binding rows per matched element.
    Unbounded,
}

/// Count descendant and range-sibling scans bottom up after all definitions have been expanded.
pub(crate) struct DescendantScans {
    /// Total descendant scans inside this subtree.
    descendants: Count,
    /// Total `After` / `Before` range-sibling scans inside this subtree.
    range_siblings: Count,
    /// Whether matching this shape can emit multiple capture rows for a single matched element.
    cardinality: RowCardinality,
    /// Whether this shape or any non-`Absent` descendant binds a capture slot.
    has_capture: usize,
}

impl TryFrom<(&StructuralMatch, &KindVocabulary)> for DescendantScans {
    type Error = PatternFault;
    fn try_from(
        (shape, vocabulary): (&StructuralMatch, &KindVocabulary),
    ) -> Result<Self, Self::Error> {
        let empty = FxHashSet::default();
        analyze_descendant_scans(shape, vocabulary, MultiValuedFields::EMPTY, &empty)
    }
}

impl TryFrom<(&StructuralMatch, &KindVocabulary, MultiValuedFields)> for DescendantScans {
    type Error = PatternFault;
    fn try_from(
        (shape, vocabulary, multi_valued_fields): (
            &StructuralMatch,
            &KindVocabulary,
            MultiValuedFields,
        ),
    ) -> Result<Self, Self::Error> {
        let empty = FxHashSet::default();
        analyze_descendant_scans(shape, vocabulary, multi_valued_fields, &empty)
    }
}

impl TryFrom<(&MatchClause, &KindVocabulary, MultiValuedFields)> for DescendantScans {
    type Error = PatternFault;
    fn try_from(
        (clause, vocabulary, multi_valued_fields): (
            &MatchClause,
            &KindVocabulary,
            MultiValuedFields,
        ),
    ) -> Result<Self, Self::Error> {
        let key_only = collect_key_only_slots(clause);
        analyze_descendant_scans(&clause.root, vocabulary, multi_valued_fields, &key_only)
    }
}

/// Presence of a kind word in the vocabulary root set.
#[derive(Clone, Copy, PartialEq, Eq)]
enum RootPresence {
    /// Kind is a grammar root.
    Root,
    /// Kind is not a grammar root.
    NonRoot,
}

/// Perform O(1) lookup of a kind word inside the pre-built grammar root set.
fn lookup_root_set(root_set: &FxHashSet<&str>, key: &str) -> RootPresence {
    if root_set.contains(key) {
        RootPresence::Root
    } else {
        RootPresence::NonRoot
    }
}

/// Validate that an `Ancestor` edge does not nest unbounded descendant or sibling scans.
fn check_ancestor_nesting(
    edge: &StructuralEdge,
    nested: usize,
    nested_sibs: usize,
    vocabulary: &KindVocabulary,
) -> Result<(), PatternFault> {
    if edge.navigation != Navigation::Ancestor || (nested == 0 && nested_sibs == 0) {
        return Ok(());
    }
    if nested > 1 || nested_sibs > 0 {
        return Err(PatternFault::Element);
    }
    if edge.target.kinds.is_empty() && !vocabulary.roots.is_empty() {
        return Err(PatternFault::Element);
    }
    let root_set: FxHashSet<&str> = vocabulary.roots.iter().map(AsRef::as_ref).collect();
    for kind in &edge.target.kinds {
        let word = vocabulary
            .kinds
            .get(usize::from(u16::from(*kind)))
            .ok_or(PatternFault::Element)?;
        if lookup_root_set(&root_set, word.as_ref()) == RootPresence::Root {
            return Err(PatternFault::Element);
        }
    }
    Ok(())
}

/// Whether navigating one structural edge can visit multiple candidates under one owner element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EdgeFanout {
    /// Visits at most one candidate per owner element.
    Single,
    /// May visit multiple candidates per owner element.
    Multiple,
}

/// Classify whether navigating `edge` can visit multiple candidates under one owner element.
fn edge_fanout(edge: &StructuralEdge, multi_valued_fields: MultiValuedFields) -> EdgeFanout {
    let through_fans_out = match &edge.through {
        EdgePath::Direct | EdgePath::Outside(_) => false,
        EdgePath::Through(wrapper) => {
            multi_valued_fields.multiplicity(wrapper.field) == FieldMultiplicity::Multiple
        }
        EdgePath::ThroughAny(branches) => branches.iter().any(|branch| match branch.field {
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
    if matches!(
        edge.navigation,
        Navigation::Descendant
            | Navigation::Child
            | Navigation::After
            | Navigation::Before
            | Navigation::Ancestor
    ) || through_fans_out
        || is_multi_field
    {
        EdgeFanout::Multiple
    } else {
        EdgeFanout::Single
    }
}

/// Explicit stack frame for iterative post-order `DescendantScans` analysis.
struct ScanFrame<'a> {
    /// Current subtree node being analyzed.
    shape: &'a StructuralMatch,
    /// Next outgoing edge index to push or merge.
    next_edge: usize,
    /// Accumulated descendant scan count inside this subtree.
    descendants: usize,
    /// Accumulated `After`/`Before` range-sibling scan count inside this subtree.
    range_siblings: usize,
    /// Direct multi-row sibling edge count under this node.
    direct_multi_row_siblings: usize,
    /// Unbounded exporting axes under this node.
    unbounded_exporting_axes: usize,
    /// Single-valued exporting fields already seen under this node.
    streaming_field_set: FxHashSet<FieldCode>,
    /// Upper bound on rows emitted for one matched element at this node.
    cardinality: RowCardinality,
    /// Capture count bound at or beneath this node.
    has_capture: usize,
}

impl<'a> ScanFrame<'a> {
    /// Initialize an analysis frame for `shape`.
    fn new(shape: &'a StructuralMatch, key_only_slots: &FxHashSet<Count>) -> Self {
        let mut cardinality = RowCardinality::AtMostOne;
        for test in &shape.tests {
            if matches!(test, StructuralTest::Capture(_)) {
                cardinality = RowCardinality::Unbounded;
                break;
            }
        }
        let exported_cap = match shape.capture {
            CaptureMode::Local | CaptureMode::KeyOnly(_) => 0_usize,
            CaptureMode::Project => 1_usize,
            CaptureMode::Operand(slot) => usize::from(!key_only_slots.contains(&slot)),
        };
        Self {
            shape,
            next_edge: 0,
            descendants: 0,
            range_siblings: 0,
            direct_multi_row_siblings: 0,
            unbounded_exporting_axes: 0,
            streaming_field_set: FxHashSet::default(),
            cardinality,
            has_capture: exported_cap,
        }
    }

    /// Finalize this frame into a completed `DescendantScans` summary.
    fn finish(self) -> DescendantScans {
        DescendantScans {
            descendants: self.descendants.into(),
            range_siblings: self.range_siblings.into(),
            cardinality: self.cardinality,
            has_capture: self.has_capture,
        }
    }

    /// Merge one completed child edge summary into this parent frame.
    fn merge_child(
        &mut self,
        edge: &StructuralEdge,
        child: &DescendantScans,
        vocabulary: &KindVocabulary,
        multi_valued_fields: MultiValuedFields,
    ) -> Result<(), PatternFault> {
        let nested = usize::from(child.descendants);
        let nested_sibs = usize::from(child.range_siblings);
        check_ancestor_nesting(edge, nested, nested_sibs, vocabulary)?;
        let fanout = edge_fanout(edge, multi_valued_fields);
        let edge_unbounded = edge.seal != Seal::Absent
            && (child.cardinality == RowCardinality::Unbounded
                || (matches!(edge.seal, Seal::Exists | Seal::MoreThan(_))
                    && fanout == EdgeFanout::Multiple
                    && child.has_capture > 0));
        let is_range_sib = matches!(edge.navigation, Navigation::After | Navigation::Before);
        if is_range_sib && (nested_sibs > 0 || nested > 0) {
            return Err(PatternFault::Element);
        }
        if is_range_sib && (matches!(edge.seal, Seal::Exists | Seal::MoreThan(_)) || edge_unbounded)
        {
            self.direct_multi_row_siblings += 1;
            if self.direct_multi_row_siblings > 1 {
                return Err(PatternFault::Element);
            }
        }
        let unkeyed_export = edge.key == EdgeKey::Unkeyed
            && matches!(edge.seal, Seal::Exists | Seal::MoreThan(_))
            && child.has_capture > 0;
        if unkeyed_export {
            if fanout == EdgeFanout::Multiple || child.cardinality == RowCardinality::Unbounded {
                self.unbounded_exporting_axes += 1;
                if self.unbounded_exporting_axes > 1 {
                    return Err(PatternFault::Element);
                }
            } else if let Navigation::Field(field) = edge.navigation {
                if !self.streaming_field_set.insert(field) {
                    return Err(PatternFault::Element);
                }
            } else {
                // Single-candidate axes do not multiply row cardinality.
            }
        }
        if edge.seal != Seal::Absent {
            self.has_capture += child.has_capture;
            if edge_unbounded {
                self.cardinality = RowCardinality::Unbounded;
            }
        }
        self.descendants += nested + usize::from(edge.navigation == Navigation::Descendant);
        self.range_siblings += nested_sibs + usize::from(is_range_sib);
        Ok(())
    }
}

/// Iteratively validate and roll up descendant and sibling scan bounds across a shape tree.
fn analyze_descendant_scans(
    root: &StructuralMatch,
    vocabulary: &KindVocabulary,
    multi_valued_fields: MultiValuedFields,
    key_only_slots: &FxHashSet<Count>,
) -> Result<DescendantScans, PatternFault> {
    if root.edges.is_empty() {
        return Ok(ScanFrame::new(root, key_only_slots).finish());
    }
    let mut stack = vec![ScanFrame::new(root, key_only_slots)];
    loop {
        let next_child = match stack.last() {
            Some(frame) => frame
                .shape
                .edges
                .get(frame.next_edge)
                .map(|edge| &edge.target),
            None => return Err(PatternFault::Element),
        };
        if let Some(child_shape) = next_child {
            stack.push(ScanFrame::new(child_shape, key_only_slots));
            continue;
        }
        let Some(finished) = stack.pop() else {
            return Err(PatternFault::Element);
        };
        let summary = finished.finish();
        if let Some(parent) = stack.last_mut() {
            let Some(edge) = parent.shape.edges.get(parent.next_edge) else {
                return Err(PatternFault::Element);
            };
            parent.next_edge += 1;
            parent.merge_child(edge, &summary, vocabulary, multi_valued_fields)?;
        } else {
            return Ok(summary);
        }
    }
}
