//! Iterative bottom-up validation of descendant and sibling scan bounds.

use crate::pattern_plan::types::{
    CaptureMode, EdgeKey, EdgePath, EmissionPolicy, MatchClause, MatchExtent, MatchValue,
    Navigation, PatternFault, PolicyRequest, PolicyScope, Seal, Series, SpanBound, StructuralEdge,
    StructuralMatch, StructuralTest, WrapperField,
};
use rustc_hash::FxHashSet;
use ryo_relations::description::types::{FieldMultiplicity, KindVocabulary, MultiValuedFields};
use ryo_table::table::types::Count;
use ryo_tree::tree_read::types::FieldCode;

/// Collect all capture slots read inside a `Series` expression tree.
fn collect_series_slots<'a>(
    series: &'a Series,
    out: &mut FxHashSet<Count>,
    values: &mut Vec<&'a MatchValue>,
) {
    let mut stack = vec![series];
    while let Some(cur) = stack.pop() {
        match cur {
            Series::Start(slot) | Series::Column(slot, _) => {
                out.extend([*slot]);
            }
            Series::Difference(lhs, rhs) | Series::PriorMax(lhs, rhs) => {
                stack.push(lhs);
                stack.push(rhs);
            }
            Series::Value(inner) => values.push(inner),
        }
    }
}

/// Collect all capture slots read inside a `MatchValue` expression tree.
fn collect_value_slots(value: &MatchValue, out: &mut FxHashSet<Count>) {
    let mut stack = vec![value];
    while let Some(cur) = stack.pop() {
        match cur {
            MatchValue::Read(slot, _)
            | MatchValue::LeadingGap(slot)
            | MatchValue::TrailingGap(slot)
            | MatchValue::AncestorCount(slot, _)
            | MatchValue::ChildCount(slot, _) => {
                out.extend([*slot]);
            }
            MatchValue::Between(lhs, rhs) => {
                out.extend([*lhs, *rhs]);
            }
            MatchValue::Maximum(series) | MatchValue::DistinctCount(series) => {
                collect_series_slots(series, out, &mut stack);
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
            | MatchValue::CountInFile(inner) => stack.push(inner),
            MatchValue::Tuple(items) => stack.extend(items.iter()),
            MatchValue::Concat(lhs, rhs)
            | MatchValue::Add(lhs, rhs)
            | MatchValue::Subtract(lhs, rhs) => {
                stack.push(lhs);
                stack.push(rhs);
            }
            MatchValue::Path(_)
            | MatchValue::Bytes(_)
            | MatchValue::ByteSet(_)
            | MatchValue::TupleSet(_)
            | MatchValue::Number(_) => {}
        }
    }
}

/// Record outer slot references from inline join tests on one shape.
fn record_inline_join_slots(tests: &[StructuralTest], external: &mut FxHashSet<Count>) {
    for test in tests {
        if let StructuralTest::Join { other_slot, .. } = test {
            external.extend([*other_slot]);
        }
    }
}

/// Record key sibling/owner slots from `edges` and push their targets onto `stack`.
fn push_key_edges<'a>(
    edges: &'a [StructuralEdge],
    key_siblings: &mut FxHashSet<Count>,
    external: &mut FxHashSet<Count>,
    stack: &mut Vec<&'a StructuralMatch>,
) {
    for edge in edges {
        if let EdgeKey::Equal { sibling, owner, .. } = edge.key {
            key_siblings.extend([sibling]);
            external.extend([owner]);
        }
        stack.push(&edge.target);
    }
}

/// Collect `EdgeKey::Equal.sibling` slots that are never referenced anywhere outside their own key.
fn collect_key_only_slots(clause: &MatchClause) -> FxHashSet<Count> {
    let mut key_siblings = FxHashSet::default();
    let mut external = FxHashSet::default();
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
    for cond in clause.conditions.iter().chain(
        clause
            .or_groups
            .iter()
            .flat_map(|group| group.0.iter().flat_map(|branch| branch.iter())),
    ) {
        collect_value_slots(&cond.left, &mut external);
        collect_value_slots(&cond.right, &mut external);
    }
    let mut stack = vec![&clause.root];
    while let Some(cur) = stack.pop() {
        record_inline_join_slots(&cur.tests, &mut external);
        push_key_edges(&cur.edges, &mut key_siblings, &mut external, &mut stack);
    }
    key_siblings.retain(|slot| !external.contains(slot));
    key_siblings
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
        let has_regex_capture = shape
            .tests
            .iter()
            .any(|test| matches!(test, StructuralTest::Capture(_)));
        let cardinality = if has_regex_capture {
            RowCardinality::Unbounded
        } else {
            RowCardinality::AtMostOne
        };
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
