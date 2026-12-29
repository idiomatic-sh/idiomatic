//! Slot liveness, owner-dependency analysis, inline VM tuple-check extraction, and clause sorting.

use super::super::super::types::{DraftClause, KindCodeKey, PrimarySortKey, PrimaryTier};
use super::super::classify;
use crate::direct_match::concepts::vm_ir::ops::{VmTupleCol, VmTupleSetCheck};
use crate::direct_match::concepts::vm_ir::schema::JoinTarget;
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::internal::{
    ClauseSpatialRef, CompiledPolicy, CompiledShape, CompiledTupleSet, SpatialSetId,
};
use crate::direct_match::schema::{CompiledClause, CompiledCondition, CompiledOrGroup};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::{Flag, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, LineSpatialFilter, MatchElement, MatchExtent, MatchProperty,
    MatchValue, PolicyScope, Series, SpanBound,
};
use ryo_table::table::types::Count;
use std::collections::BTreeSet;
use std::mem;

/// Returns whether any condition or OR-group branch reads a column-dependent fact property.
fn has_column_fact_reads(conditions: &[CompiledCondition], or_groups: &[CompiledOrGroup]) -> Flag {
    let has_col = conditions
        .iter()
        .chain(
            or_groups
                .iter()
                .flat_map(|group| group.0.iter().flat_map(|branch| branch.iter())),
        )
        .flat_map(|cond| cond.reads.iter())
        .any(|read| classify::is_col(read.property) == Flag::Raised);
    if has_col { Flag::Raised } else { Flag::Lowered }
}

/// Reusable parser building inline VM tuple-check column descriptors.
struct TupleColParser {
    /// Reusable column descriptor scratch buffer.
    cols: Vec<VmTupleCol>,
}

impl TupleColParser {
    /// Creates an empty parser.
    fn new() -> Self {
        Self {
            cols: Vec::with_capacity(8),
        }
    }

    /// Parses inline VM tuple-check column descriptors from `items` into `self.cols`.
    fn parse(&mut self, items: &[MatchValue]) -> Flag {
        const RETAIN_CAP: usize = 32;
        self.cols.clear();
        if self.cols.capacity() > RETAIN_CAP {
            self.cols.shrink_to(RETAIN_CAP);
        }
        if items.is_empty() {
            return Flag::Lowered;
        }
        for item in items {
            let (slot, prop, lower) = if let MatchValue::Read(read_slot, read_prop) = item {
                (*read_slot, *read_prop, Flag::Lowered)
            } else if let MatchValue::Lower(inner) = item {
                let MatchValue::Read(read_slot, read_prop) = inner.as_ref() else {
                    return Flag::Lowered;
                };
                (*read_slot, *read_prop, Flag::Raised)
            } else {
                return Flag::Lowered;
            };
            let prop_ok = match prop {
                MatchProperty::Text => true,
                MatchProperty::Fact(fp) => {
                    classify::is_col(fp) == Flag::Lowered
                        && !matches!(fp, SyntaxProperty::FlowPath | SyntaxProperty::ExpressionKey)
                }
                MatchProperty::File
                | MatchProperty::FileLines
                | MatchProperty::FileExecutable
                | MatchProperty::FileModule
                | MatchProperty::FileReadable
                | MatchProperty::Op
                | MatchProperty::FieldIndex
                | MatchProperty::Start
                | MatchProperty::End
                | MatchProperty::Line
                | MatchProperty::EndLine
                | MatchProperty::Column => false,
            };
            if !prop_ok {
                return Flag::Lowered;
            }
            self.cols.push(VmTupleCol {
                slot,
                property: prop,
                lower,
            });
        }
        Flag::Raised
    }
}

/// Extracts eligible indexed tuple-set `In`/`NotIn` conditions from `clause` into inline VM checks.
pub(in super::super) fn extract_vm_tuple_checks(
    clause: &mut CompiledClause,
) -> Vec<VmTupleSetCheck> {
    if classify::has_window(clause.rows) == Flag::Raised
        || has_column_fact_reads(&clause.conditions, &clause.or_groups) == Flag::Raised
    {
        return Vec::new();
    }
    let old = mem::take(&mut clause.conditions);
    let mut kept = Vec::with_capacity(old.len());
    let mut checks = Vec::with_capacity(old.len());
    let mut parser = TupleColParser::new();
    for cond in Vec::from(old) {
        let can_push = matches!(
            cond.condition.comparison,
            Comparison::In | Comparison::NotIn
        ) && matches!(cond.tuple_set, CompiledTupleSet::Indexed(_));
        if can_push
            && let MatchValue::Tuple(items) = &cond.condition.left
            && parser.parse(items) == Flag::Raised
            && let CompiledTupleSet::Indexed(set) = cond.tuple_set
        {
            checks.push(VmTupleSetCheck {
                cols: Box::<[VmTupleCol]>::from(parser.cols.as_slice()),
                negated: if cond.condition.comparison == Comparison::NotIn {
                    Flag::Raised
                } else {
                    Flag::Lowered
                },
                set: *set,
            });
            continue;
        }
        kept.push(cond);
    }
    clause.conditions = kept.into_boxed_slice();
    checks
}

/// Worklist item for iterative slot collection over `MatchValue` and `Series` trees.
enum ValueOrSeries<'a> {
    /// Inspect a `MatchValue` node.
    Value(&'a MatchValue),
    /// Inspect a window `Series` node.
    Series(&'a Series),
}

/// Stateful collector gathering all live exported capture slots for a clause.
struct LiveSlotCollector<'a> {
    /// Reusable DFS stack over `MatchValue`/`Series` trees.
    stack: Vec<ValueOrSeries<'a>>,
    /// Accumulated live capture slot ordinals.
    live: BTreeSet<Count>,
}

impl<'a> LiveSlotCollector<'a> {
    /// Creates a collector seeded with `live`.
    fn new(live: BTreeSet<Count>) -> Self {
        Self {
            stack: Vec::with_capacity(8),
            live,
        }
    }

    /// Iteratively collects every capture slot referenced by `root`.
    fn collect_value(&mut self, root: &'a MatchValue) {
        const RETAIN_CAP: usize = 64;
        self.stack.clear();
        if self.stack.capacity() > RETAIN_CAP {
            self.stack.shrink_to(RETAIN_CAP);
        }
        self.stack.push(ValueOrSeries::Value(root));
        while let Some(item) = self.stack.pop() {
            match item {
                ValueOrSeries::Series(series) => match series {
                    Series::Start(slot) | Series::Column(slot, _) => self.live.extend([*slot]),
                    Series::Difference(lhs, rhs) | Series::PriorMax(lhs, rhs) => {
                        self.stack.push(ValueOrSeries::Series(lhs));
                        self.stack.push(ValueOrSeries::Series(rhs));
                    }
                    Series::Value(inner) => self.stack.push(ValueOrSeries::Value(inner)),
                },
                ValueOrSeries::Value(val) => match val {
                    MatchValue::Read(slot, _)
                    | MatchValue::LeadingGap(slot)
                    | MatchValue::TrailingGap(slot)
                    | MatchValue::AncestorCount(slot, _)
                    | MatchValue::ChildCount(slot, _) => {
                        self.live.extend([*slot]);
                    }
                    MatchValue::Between(lhs, rhs) => {
                        self.live.extend([*lhs, *rhs]);
                    }
                    MatchValue::Maximum(series) | MatchValue::DistinctCount(series) => {
                        self.stack.push(ValueOrSeries::Series(series));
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
                    | MatchValue::CountInFile(inner) => {
                        self.stack.push(ValueOrSeries::Value(inner));
                    }
                    MatchValue::Tuple(items) => {
                        self.stack.extend(items.iter().map(ValueOrSeries::Value));
                    }
                    MatchValue::Concat(lhs, rhs)
                    | MatchValue::Add(lhs, rhs)
                    | MatchValue::Subtract(lhs, rhs) => {
                        self.stack.push(ValueOrSeries::Value(lhs));
                        self.stack.push(ValueOrSeries::Value(rhs));
                    }
                    MatchValue::Path(_)
                    | MatchValue::Bytes(_)
                    | MatchValue::ByteSet(_)
                    | MatchValue::TupleSet(_)
                    | MatchValue::Number(_) => {}
                },
            }
        }
    }

    /// Iteratively collects all user-declared capture slots bound inside `root` (for window row multiplicity).
    fn collect_all_bound(&mut self, root: &CompiledShape) {
        let mut stack = vec![root];
        while let Some(shape) = stack.pop() {
            match shape.capture {
                CaptureMode::Project => self.live.extend([Count(0)]),
                CaptureMode::Operand(slot) => self.live.extend([slot]),
                CaptureMode::Local | CaptureMode::KeyOnly(_) => {}
            }
            stack.extend(shape.edges.iter().map(|edge| &edge.target));
        }
    }

    /// Collects local join-operand and keyed-edge owner slots attached directly to `shape`.
    fn collect_shape_local_refs(&mut self, shape: &CompiledShape) {
        for jt in &shape.join_tests {
            if let JoinTarget::Slot(slot) = jt.other {
                self.live.extend([slot]);
            }
        }
        for edge in &shape.edges {
            if let EdgeKey::Equal { owner, .. } = edge.key {
                self.live.extend([owner]);
            }
        }
    }

    /// Iteratively collects every slot referenced as a cross-edge join operand or keyed edge owner.
    fn collect_shape_external_refs(&mut self, root: &CompiledShape) {
        let mut stack = vec![root];
        while let Some(shape) = stack.pop() {
            self.collect_shape_local_refs(shape);
            stack.extend(shape.edges.iter().map(|edge| &edge.target));
        }
    }
}

/// Computes all capture slots read outside their binding edge so non-exported `Exists` edges
/// lower to short-circuiting `AxisExec::ProbeExists` instead of streaming every witness.
pub(in super::super) fn compute_live_export_slots(
    clause: &CompiledClause,
    root: &CompiledShape,
    extra_exported: &[Count],
) -> BTreeSet<Count> {
    let mut live = BTreeSet::new();
    live.extend([Count(0)]);
    live.extend(extra_exported.iter().copied());
    live.extend(clause.anc_count_queries.iter().map(|query| query.slot));
    let add_bound = |bound: SpanBound, set: &mut BTreeSet<Count>| match bound {
        SpanBound::Start(slot)
        | SpanBound::End(slot)
        | SpanBound::LineStart(slot)
        | SpanBound::NextLine(slot) => set.extend([slot]),
    };
    if let CompiledPolicy::SuppressAttributes {
        owner: PolicyScope::Binding(slot),
        ..
    } = &clause.policy
    {
        live.extend([*slot]);
    }
    match clause.extent {
        MatchExtent::Span(slot)
        | MatchExtent::ExcludeSpan(slot)
        | MatchExtent::Keyed(slot)
        | MatchExtent::Exclude(slot) => live.extend([slot]),
        MatchExtent::Bounds(lo, hi) => {
            add_bound(lo, &mut live);
            add_bound(hi, &mut live);
        }
        MatchExtent::Single | MatchExtent::First | MatchExtent::Line => {}
    }
    let mut collector = LiveSlotCollector::new(live);
    for cond in clause.conditions.iter().chain(
        clause
            .or_groups
            .iter()
            .flat_map(|group| group.0.iter().flat_map(|branch| branch.iter())),
    ) {
        collector
            .live
            .extend(cond.reads.iter().map(|read| read.slot));
        collector.collect_value(&cond.condition.left);
        collector.collect_value(&cond.condition.right);
    }
    collector.collect_shape_external_refs(root);
    if classify::has_window(clause.rows) == Flag::Raised {
        collector.collect_all_bound(root);
    }
    collector.live
}

/// Stateful collector computing the bitmask of slots whose owning node must be retained.
struct OwnerDepCollector<'a> {
    /// Reusable DFS stack over `MatchValue` expression trees.
    stack: Vec<&'a MatchValue>,
    /// Bitmask of owner-dependent slot indices `< 64`.
    mask: u64,
}

impl<'a> OwnerDepCollector<'a> {
    /// Creates a collector seeded with `mask`.
    fn new(mask: u64) -> Self {
        Self {
            stack: Vec::with_capacity(8),
            mask,
        }
    }

    /// Iteratively records capture slots whose owning node must be retained for property evaluation.
    fn collect_value(&mut self, root: &'a MatchValue) {
        const RETAIN_CAP: usize = 64;
        self.stack.clear();
        if self.stack.capacity() > RETAIN_CAP {
            self.stack.shrink_to(RETAIN_CAP);
        }
        self.stack.push(root);
        while let Some(val) = self.stack.pop() {
            match val {
                MatchValue::Read(slot, MatchProperty::Op | MatchProperty::FieldIndex)
                | MatchValue::AncestorCount(slot, _)
                | MatchValue::ChildCount(slot, _) => {
                    if slot.0 < 64 {
                        self.mask |= 1_u64 << slot.0;
                    }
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
                | MatchValue::CountInFile(inner) => self.stack.push(inner),
                MatchValue::Tuple(items) => {
                    self.stack.extend(items.iter());
                }
                MatchValue::Concat(lhs, rhs)
                | MatchValue::Add(lhs, rhs)
                | MatchValue::Subtract(lhs, rhs) => {
                    self.stack.push(lhs);
                    self.stack.push(rhs);
                }
                MatchValue::Path(_)
                | MatchValue::Bytes(_)
                | MatchValue::ByteSet(_)
                | MatchValue::TupleSet(_)
                | MatchValue::Number(_)
                | MatchValue::Read(..)
                | MatchValue::Between(..)
                | MatchValue::LeadingGap(_)
                | MatchValue::TrailingGap(_)
                | MatchValue::Maximum(_)
                | MatchValue::DistinctCount(_) => {}
            }
        }
    }
}

/// Computes the bitmask of capture slots whose owner node is referenced by any condition.
pub(in super::super) fn compute_owner_dep_slots(
    conditions: &[CompiledCondition],
    or_groups: &[CompiledOrGroup],
) -> u64 {
    let mut mask = 0_u64;
    for read in conditions
        .iter()
        .chain(
            or_groups
                .iter()
                .flat_map(|group| group.0.iter().flat_map(|branch| branch.iter())),
        )
        .flat_map(|cond| cond.reads.iter())
    {
        if read.slot.0 < 64 {
            mask |= 1_u64 << read.slot.0;
        }
    }
    let mut collector = OwnerDepCollector::new(mask);
    for cond in conditions.iter().chain(
        or_groups
            .iter()
            .flat_map(|group| group.0.iter().flat_map(|branch| branch.iter())),
    ) {
        collector.collect_value(&cond.condition.left);
        collector.collect_value(&cond.condition.right);
    }
    collector.mask
}

/// Computes the deterministic pack ordering key for a draft clause.
pub(super) fn primary_sort_key(draft: &DraftClause) -> PrimarySortKey {
    if draft.root.element == MatchElement::Node
        && let [only] = draft.root.kinds.as_ref()
    {
        PrimarySortKey {
            tier: PrimaryTier(0),
            kind: KindCodeKey(u16::from(*only)),
            rule: draft.clause.rule,
            clause_in_rule: draft.clause.clause_in_rule,
        }
    } else if draft.root.element == MatchElement::Node
        && let Some(&first) = draft.root.kinds.first()
    {
        PrimarySortKey {
            tier: PrimaryTier(1),
            kind: KindCodeKey(u16::from(first)),
            rule: draft.clause.rule,
            clause_in_rule: draft.clause.clause_in_rule,
        }
    } else if draft.root.element == MatchElement::Node {
        PrimarySortKey {
            tier: PrimaryTier(2),
            kind: KindCodeKey(u16::MAX),
            rule: draft.clause.rule,
            clause_in_rule: draft.clause.clause_in_rule,
        }
    } else {
        PrimarySortKey {
            tier: PrimaryTier(3),
            kind: KindCodeKey(u16::MAX),
            rule: draft.clause.rule,
            clause_in_rule: draft.clause.clause_in_rule,
        }
    }
}

/// Deduplicates line spatial AST kind sets into dense `SpatialSetId`s and patches each clause's `spatial_ref`.
pub(super) fn intern_spatial_sets(
    clauses: &mut [CompiledClause],
) -> Result<Box<[Box<[KindBits]>]>, DirectCompileError> {
    let mut intern: FxHashMap<Box<[KindBits]>, SpatialSetId> =
        FxHashMap::with_hasher(FxBuildHasher);
    let mut sets: Vec<Box<[KindBits]>> = Vec::with_capacity(clauses.len());
    let mut norm_set: BTreeSet<KindBits> = BTreeSet::new();
    let mut norm_buf: Vec<KindBits> = Vec::new();
    for clause in clauses.iter_mut() {
        let (is_outside, raw_kinds) = match &clause.line_spatial {
            LineSpatialFilter::Any => {
                clause.spatial_ref = ClauseSpatialRef::None;
                continue;
            }
            LineSpatialFilter::Outside(kinds) => (Flag::Raised, kinds),
            LineSpatialFilter::Inside(kinds) => (Flag::Lowered, kinds),
        };
        norm_set.clear();
        norm_set.extend(raw_kinds.iter().copied());
        norm_buf.clear();
        norm_buf.extend(norm_set.iter().copied());
        let set_id = if let Some(&existing) = intern.get(norm_buf.as_slice()) {
            existing
        } else {
            let Ok(raw_id) = u16::try_from(sets.len()) else {
                return Err(DirectCompileError::InvalidCapture);
            };
            let id = SpatialSetId(raw_id);
            sets.push(Box::<[KindBits]>::from(norm_buf.as_slice()));
            intern.extend([(Box::<[KindBits]>::from(norm_buf.as_slice()), id)]);
            id
        };
        clause.spatial_ref = if is_outside == Flag::Raised {
            ClauseSpatialRef::Outside(set_id)
        } else {
            ClauseSpatialRef::Inside(set_id)
        };
    }
    Ok(sets.into_boxed_slice())
}
