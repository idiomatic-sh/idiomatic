//! Field-edge target selection, multi-field detection, and field-split scoring for trie building.

use super::super::super::constants::WILDCARD_KIND_THRESHOLD;
use super::super::super::types::{
    AbsentFieldEdge, ChildSingleTest, CostBucket, Entry, FieldPick, FieldScore, FieldTargetEdge,
    PendingChildSplit, ShapeRef, TextSet, TrieAscent,
};
use super::super::{classify, gates};
use super::{
    exact_binding_access_set, exact_binding_kind_set, exact_binding_state_set,
    exact_binding_target_set, exact_op_set, exact_qualified_name_set, exact_source_set,
    exact_static_name_set, has_fact_zero, is_narrow_kind_set, is_node_only_target,
};
use crate::direct_match::concepts::vm_ir::schema::{
    CompiledFactConst, JoinTarget, KeyOrderGuard, LineExact, OpSpellingFilter,
};
use crate::direct_match::schema::internal::{CompiledEdge, CompiledShape};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{Count, FieldCode, Flag, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, MatchElement, MatchProperty, Navigation, Seal,
};
use ryo_relations::description::types::{FieldMultiplicity, MultiValuedFields};

/// Classification of allowed syntax kinds for a through-wrapped field edge.
pub(in super::super) enum ThroughFieldKinds {
    /// No positive through-wrapped node-only edge exists for this field.
    Absent,
    /// A positive through-wrapped edge exists, but its allowed kind set is wide.
    Any,
    /// A positive through-wrapped edge restricts the immediate field child to these kinds.
    Narrow(Vec<KindBits>),
}

/// Finds the edge index of a bare absent-field guard (`not field(...)`) on `shape`.
pub(in super::super) fn find_absent_field_edge(
    shape: &CompiledShape,
    field: FieldCode,
) -> AbsentFieldEdge {
    match shape.edges.iter().position(|edge| {
        matches!(edge.seal, Seal::Absent | Seal::Count(Count(0)))
            && edge.navigation == Navigation::Field(field)
            && matches!(edge.through, EdgePath::Direct)
            && edge.target.element == MatchElement::Node
            && edge.target.kinds.is_empty()
            && classify::shape_has_no_local_tests(&edge.target) == Flag::Raised
            && edge.target.edges.is_empty()
    }) {
        Some(idx) => AbsentFieldEdge::Found(Count(idx)),
        None => AbsentFieldEdge::Absent,
    }
}

/// Reports whether `shape` has a bare absent-field guard for `field`.
pub(in super::super) fn has_absent_field_guard(shape: &CompiledShape, field: FieldCode) -> Flag {
    if matches!(
        find_absent_field_edge(shape, field),
        AbsentFieldEdge::Found(_)
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Result of collecting allowed immediate child kinds for one through-wrapped field edge.
enum ThroughKindCollect {
    /// Allowed immediate kind set is narrow (`< WILDCARD_KIND_THRESHOLD`) and valid.
    Narrow(Vec<KindBits>),
    /// Allowed kind set is wide, empty, or contains an out-of-range kind.
    Wide,
}

/// Collects the distinct allowed immediate child kinds for a through-wrapped field edge.
fn collect_through_kinds(
    base_kinds: &[KindBits],
    through: &EdgePath,
    max_kind: Count,
) -> ThroughKindCollect {
    let mut allowed: Vec<KindBits> = base_kinds.to_vec();
    let mut seen_set: FxHashSet<KindBits> = base_kinds.iter().copied().collect();
    match through {
        EdgePath::Direct | EdgePath::Outside(_) => return ThroughKindCollect::Wide,
        EdgePath::Through(wrapper) => {
            if usize::from(u16::from(wrapper.kind)) >= max_kind.0 {
                return ThroughKindCollect::Wide;
            }
            if seen_set.insert(wrapper.kind) {
                allowed.push(wrapper.kind);
            }
        }
        EdgePath::ThroughAny(branches) => {
            for branch in branches {
                if usize::from(u16::from(branch.kind)) >= max_kind.0 {
                    return ThroughKindCollect::Wide;
                }
                if seen_set.insert(branch.kind) {
                    allowed.push(branch.kind);
                }
            }
        }
    }
    if !allowed.is_empty() && allowed.len() < WILDCARD_KIND_THRESHOLD {
        ThroughKindCollect::Narrow(allowed)
    } else {
        ThroughKindCollect::Wide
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
        if let ThroughKindCollect::Narrow(allowed) =
            collect_through_kinds(&edge.target.kinds, &edge.through, max_kind)
        {
            return ThroughFieldKinds::Narrow(allowed);
        }
    }
    if saw_any == Flag::Raised {
        ThroughFieldKinds::Any
    } else {
        ThroughFieldKinds::Absent
    }
}

/// Reports whether `shape` has any positive through-wrapped node-only edge on `field`.
fn has_present_through_field_edge(
    shape: &CompiledShape,
    field: FieldCode,
    node_kinds: KindMask,
) -> Flag {
    if shape.edges.iter().any(|edge| {
        classify::pos_seal(edge.seal) == Flag::Raised
            && edge.navigation == Navigation::Field(field)
            && !matches!(edge.through, EdgePath::Direct)
            && is_node_only_target(&edge.target, node_kinds) == Flag::Raised
    }) {
        Flag::Raised
    } else {
        Flag::Lowered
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

/// Reports whether `shape` requires a non-zero field index (`>= 1` or `> _`).
fn has_nonzero_field_index_test(shape: &CompiledShape) -> Flag {
    if shape.field_index_tests.iter().any(|ft| {
        matches!(
            (ft.operator, ft.expected.0),
            (Comparison::Equal | Comparison::AtLeast, idx) if idx >= 1
        ) || matches!(ft.operator, Comparison::Greater)
    }) {
        Flag::Raised
    } else {
        Flag::Lowered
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

/// Reports whether `rhs_kinds` shares no elements with `lhs_set`.
fn kinds_disjoint_from_set(lhs_set: &FxHashSet<KindBits>, rhs_kinds: &[KindBits]) -> Flag {
    if rhs_kinds.iter().all(|kind| !lhs_set.contains(kind)) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Reports whether `lhs_kinds` is disjoint from the non-empty kind list of any edge in `others`.
fn has_disjoint_kind_pair_with(lhs_kinds: &[KindBits], others: &[&CompiledEdge]) -> Flag {
    if lhs_kinds.is_empty() {
        return Flag::Lowered;
    }
    let lhs_set: FxHashSet<KindBits> = lhs_kinds.iter().copied().collect();
    for rhs in others {
        if !rhs.target.kinds.is_empty()
            && kinds_disjoint_from_set(&lhs_set, &rhs.target.kinds) == Flag::Raised
        {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Reports whether `edge` at `edge_idx` has a strict start-ordering join against another edge's slot.
fn edge_ordered_apart_from_other(
    edge_idx: usize,
    edge: &CompiledEdge,
    slot_owner: &FxHashMap<Count, EdgeSlotOwner>,
) -> Flag {
    if edge.target.join_tests.iter().any(|jt| {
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
    }) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Reports whether `shape` requires at least two distinct children in `field`.
pub(in super::super) fn requires_multi_field(
    shape: &CompiledShape,
    field: FieldCode,
    node_kinds: KindMask,
) -> Flag {
    let mut direct_edges = Vec::new();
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
                || has_nonzero_field_index_test(&edge.target) == Flag::Raised
            {
                return Flag::Raised;
            }
            direct_edges.push(edge);
        }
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
        for (idx, lhs) in direct_edges.iter().enumerate() {
            if let Some(rest) = direct_edges.get(idx + 1..)
                && has_disjoint_kind_pair_with(&lhs.target.kinds, rest) == Flag::Raised
            {
                return Flag::Raised;
            }
            if edge_ordered_apart_from_other(idx, lhs, &slot_owner) == Flag::Raised {
                return Flag::Raised;
            }
        }
    }
    Flag::Lowered
}

/// Priority rank of a direct positive field target edge for trie descent selection.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct FieldEdgeRank {
    /// Target carries an exact text, op, fact, or zero-fact trie split.
    has_exact: CostBucket,
    /// Target carries an exact tag or restricted first-byte mask.
    has_tag_or_fb: CostBucket,
    /// Target carries a nested positive field edge with an exact split.
    has_sub: CostBucket,
    /// Target restricts the child to a narrow kind set.
    is_narrow: CostBucket,
}

/// Reports whether `target` exposes an exact text, op, fact, or zero-fact trie split.
fn target_has_exact_split(target: &CompiledShape) -> Flag {
    if matches!(exact_source_set(target), TextSet::Set(_))
        || matches!(exact_static_name_set(target), TextSet::Set(_))
        || matches!(exact_qualified_name_set(target), TextSet::Set(_))
        || matches!(exact_binding_target_set(target), TextSet::Set(_))
        || matches!(exact_binding_state_set(target), TextSet::Set(_))
        || matches!(exact_binding_access_set(target), TextSet::Set(_))
        || matches!(exact_binding_kind_set(target), TextSet::Set(_))
        || matches!(exact_op_set(target), TextSet::Set(_))
        || has_fact_zero(target, SyntaxProperty::BindingReads) == Flag::Raised
        || has_fact_zero(target, SyntaxProperty::BindingValueReads) == Flag::Raised
        || has_fact_zero(target, SyntaxProperty::NumericExact) == Flag::Raised
        || has_fact_zero(target, SyntaxProperty::StringEscaped) == Flag::Raised
        || has_fact_zero(target, SyntaxProperty::ExpressionPure) == Flag::Raised
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Reports whether `target` exposes a nested direct field edge with an exact split.
fn target_has_sub_split(target: &CompiledShape) -> Flag {
    if target.edges.iter().any(|sub_edge| {
        classify::pos_seal(sub_edge.seal) == Flag::Raised
            && matches!(sub_edge.navigation, Navigation::Field(_))
            && matches!(sub_edge.through, EdgePath::Direct)
            && matches!(
                sub_edge.target.element,
                MatchElement::Node | MatchElement::Element
            )
            && target_has_exact_split(&sub_edge.target) == Flag::Raised
    }) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Computes the selection rank of a direct positive field target edge.
fn field_edge_rank(target: &CompiledShape, max_kind: Count) -> FieldEdgeRank {
    FieldEdgeRank {
        has_exact: CostBucket(u8::from(target_has_exact_split(target) == Flag::Raised)),
        has_tag_or_fb: CostBucket(u8::from(
            target.tags.len() == 1 || gates::shape_first_byte(target).0 != [u64::MAX; 2],
        )),
        has_sub: CostBucket(u8::from(target_has_sub_split(target) == Flag::Raised)),
        is_narrow: CostBucket(u8::from(
            is_narrow_kind_set(target, max_kind) == Flag::Raised,
        )),
    }
}

/// Finds the highest-selectivity direct positive node-only edge on `field`.
pub(in super::super) fn find_field_target_edge(
    shape: &CompiledShape,
    field: FieldCode,
    max_kind: Count,
    node_kinds: KindMask,
) -> FieldTargetEdge<'_> {
    let mut best = FieldTargetEdge::Absent;
    let mut best_rank = FieldEdgeRank {
        has_exact: CostBucket(0),
        has_tag_or_fb: CostBucket(0),
        has_sub: CostBucket(0),
        is_narrow: CostBucket(0),
    };
    for (idx, edge) in shape.edges.iter().enumerate() {
        if classify::pos_seal(edge.seal) == Flag::Raised
            && edge.navigation == Navigation::Field(field)
            && matches!(edge.through, EdgePath::Direct)
            && is_node_only_target(&edge.target, node_kinds) == Flag::Raised
        {
            let rank = field_edge_rank(&edge.target, max_kind);
            if matches!(best, FieldTargetEdge::Absent) || rank > best_rank {
                best = FieldTargetEdge::Found {
                    edge_idx: Count(idx),
                    target: &edge.target,
                };
                best_rank = rank;
            }
        }
    }
    best
}

/// Returns the target shape of the best direct positive node-only edge on `field`.
fn find_field_target(
    shape: &CompiledShape,
    field: FieldCode,
    max_kind: Count,
    node_kinds: KindMask,
) -> ShapeRef<'_> {
    match find_field_target_edge(shape, field, max_kind, node_kinds) {
        FieldTargetEdge::Found { target, .. } => ShapeRef::Found(target),
        FieldTargetEdge::Absent => ShapeRef::Absent,
    }
}

/// Maps a zero-checked syntax property to its corresponding pending child split, if tracked.
const fn pending_fact_zero_split(prop: SyntaxProperty) -> ChildSingleTest {
    match prop {
        SyntaxProperty::BindingReads => ChildSingleTest::One(PendingChildSplit::BindingReadsZero),
        SyntaxProperty::BindingValueReads => {
            ChildSingleTest::One(PendingChildSplit::BindingValueReadsZero)
        }
        SyntaxProperty::NumericExact => ChildSingleTest::One(PendingChildSplit::NumericExactZero),
        SyntaxProperty::StringEscaped => ChildSingleTest::One(PendingChildSplit::StringEscapedZero),
        SyntaxProperty::ExpressionPure => {
            ChildSingleTest::One(PendingChildSplit::ExpressionPureZero)
        }
        SyntaxProperty::FlowReachable => ChildSingleTest::One(PendingChildSplit::FlowReachableZero),
        SyntaxProperty::FlowImplicitReturn => {
            ChildSingleTest::One(PendingChildSplit::FlowImplicitReturnZero)
        }
        SyntaxProperty::StaticName
        | SyntaxProperty::QualifiedName
        | SyntaxProperty::BindingState
        | SyntaxProperty::BindingAccess
        | SyntaxProperty::BindingKind
        | SyntaxProperty::BindingTarget
        | SyntaxProperty::ExpressionKey
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericValue
        | SyntaxProperty::NumericDigits
        | SyntaxProperty::NumericSuffix
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::RangeStart
        | SyntaxProperty::NumericOrder
        | SyntaxProperty::ConstantKey
        | SyntaxProperty::RangeEnd
        | SyntaxProperty::StringDecoded
        | SyntaxProperty::StringRaw
        | SyntaxProperty::DecorationTarget
        | SyntaxProperty::DecorationArguments
        | SyntaxProperty::DecorationItem
        | SyntaxProperty::BindingId
        | SyntaxProperty::BindingWrites
        | SyntaxProperty::ScopeId
        | SyntaxProperty::PatternStatus
        | SyntaxProperty::PatternFlags
        | SyntaxProperty::PatternCharacter
        | SyntaxProperty::PatternClass
        | SyntaxProperty::BindingDepth
        | SyntaxProperty::BindingDeclaration
        | SyntaxProperty::FlowPath
        | SyntaxProperty::PatternSequence
        | SyntaxProperty::PatternIssue
        | SyntaxProperty::PatternReference => ChildSingleTest::Other,
    }
}

/// Maps an exact-bytes syntax property to its corresponding pending child split, if tracked.
const fn pending_fact_exact_split(prop: SyntaxProperty) -> ChildSingleTest {
    match prop {
        SyntaxProperty::StaticName => ChildSingleTest::One(PendingChildSplit::StaticName),
        SyntaxProperty::QualifiedName => ChildSingleTest::One(PendingChildSplit::QualifiedName),
        SyntaxProperty::BindingState => ChildSingleTest::One(PendingChildSplit::BindingState),
        SyntaxProperty::BindingAccess => ChildSingleTest::One(PendingChildSplit::BindingAccess),
        SyntaxProperty::BindingKind => ChildSingleTest::One(PendingChildSplit::BindingKind),
        SyntaxProperty::BindingTarget => ChildSingleTest::One(PendingChildSplit::BindingTarget),
        SyntaxProperty::BindingReads
        | SyntaxProperty::BindingValueReads
        | SyntaxProperty::ExpressionKey
        | SyntaxProperty::ExpressionPure
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericValue
        | SyntaxProperty::NumericDigits
        | SyntaxProperty::NumericSuffix
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::RangeStart
        | SyntaxProperty::NumericOrder
        | SyntaxProperty::ConstantKey
        | SyntaxProperty::RangeEnd
        | SyntaxProperty::NumericExact
        | SyntaxProperty::StringDecoded
        | SyntaxProperty::StringRaw
        | SyntaxProperty::StringEscaped
        | SyntaxProperty::DecorationTarget
        | SyntaxProperty::DecorationArguments
        | SyntaxProperty::DecorationItem
        | SyntaxProperty::BindingId
        | SyntaxProperty::BindingWrites
        | SyntaxProperty::ScopeId
        | SyntaxProperty::FlowReachable
        | SyntaxProperty::FlowImplicitReturn
        | SyntaxProperty::PatternStatus
        | SyntaxProperty::PatternFlags
        | SyntaxProperty::PatternCharacter
        | SyntaxProperty::PatternClass
        | SyntaxProperty::BindingDepth
        | SyntaxProperty::BindingDeclaration
        | SyntaxProperty::FlowPath
        | SyntaxProperty::PatternSequence
        | SyntaxProperty::PatternIssue
        | SyntaxProperty::PatternReference => ChildSingleTest::Other,
    }
}

/// Classifies whether a child shape has zero local tests or a single trie-provable local test.
pub(in super::super) fn classify_child_single_test(shape: &CompiledShape) -> ChildSingleTest {
    if classify::shape_has_no_local_tests(shape) == Flag::Raised {
        return ChildSingleTest::None;
    }
    if !shape.field_index_tests.is_empty()
        || !shape.exclude_op_spellings.is_empty()
        || !shape.exclude_source_one_of.is_empty()
        || shape.line_head == Flag::Raised
        || !matches!(shape.line_exact, LineExact::Any)
        || !shape.matches.is_empty()
        || !shape.excludes.is_empty()
        || !shape.fact_or_tests.is_empty()
        || !shape.join_tests.is_empty()
    {
        return ChildSingleTest::Other;
    }
    let has_tag = !shape.tags.is_empty();
    let has_op = !matches!(shape.op_spellings, OpSpellingFilter::Any);
    let has_src = !shape.source_one_of.is_empty();
    let has_fact = !shape.fact_tests.is_empty();
    let active_count =
        usize::from(has_tag) + usize::from(has_op) + usize::from(has_src) + usize::from(has_fact);
    if active_count != 1 {
        return ChildSingleTest::Other;
    }
    if has_tag && shape.tags.len() == 1 {
        return ChildSingleTest::One(PendingChildSplit::Tag);
    }
    if has_op && matches!(exact_op_set(shape), TextSet::Set(_)) {
        return ChildSingleTest::One(PendingChildSplit::Op);
    }
    if has_src
        && shape.source_one_of.len() == 1
        && matches!(exact_source_set(shape), TextSet::Set(_))
    {
        return ChildSingleTest::One(PendingChildSplit::Text);
    }
    if has_fact && let [ft] = shape.fact_tests.as_ref() {
        if ft.operator == Comparison::Equal && matches!(ft.expected, CompiledFactConst::Number(0)) {
            return pending_fact_zero_split(ft.property);
        }
        let exact = match (ft.operator, &ft.expected) {
            (Comparison::Equal, CompiledFactConst::Bytes(bytes)) => !bytes.is_empty(),
            (Comparison::In, CompiledFactConst::ByteSet(byte_set)) => {
                !byte_set.is_empty()
                    && byte_set.len() <= 64
                    && byte_set.iter().all(|bytes| !bytes.is_empty())
            }
            _ => false,
        };
        if exact {
            return pending_fact_exact_split(ft.property);
        }
    }
    ChildSingleTest::Other
}

/// Shared context for scoring candidate field splits across entries.
#[derive(Clone, Copy)]
struct FieldPickCtx<'a> {
    /// Upper bound on valid syntax kind codes.
    max_kind: Count,
    /// Node-only kind mask for the target language.
    node_kinds: KindMask,
    /// Whether traversal has already ascended through a parent split.
    ascent: TrieAscent,
    /// Multi-valued field metadata for the language.
    multi_valued_fields: &'a MultiValuedFields,
}

/// Scores every eligible unused field edge on `entry` into `counts`, deduplicating via `seen_set`.
fn score_entry_fields(
    entry: &Entry<'_>,
    used_field_set: &FxHashSet<FieldCode>,
    seen_set: &mut FxHashSet<FieldCode>,
    counts: &mut FxHashMap<FieldCode, FieldScore>,
    ctx: FieldPickCtx<'_>,
) {
    for edge in &entry.shape.edges {
        let Navigation::Field(field) = edge.navigation else {
            continue;
        };
        if used_field_set.contains(&field)
            || seen_set.contains(&field)
            || (ctx.ascent == TrieAscent::AscendedParent
                && ctx.multi_valued_fields.multiplicity(field) == FieldMultiplicity::Multiple)
        {
            continue;
        }
        if !matches!(edge.through, EdgePath::Direct) {
            if has_present_through_field_edge(entry.shape, field, ctx.node_kinds) == Flag::Raised {
                seen_set.extend([field]);
                let slot = counts.entry(field).or_insert(FieldScore {
                    has_text: CostBucket(0),
                    has_tag_or_fb: CostBucket(0),
                    has_sub: CostBucket(0),
                    count: Count(0),
                });
                slot.count.0 += 1;
            }
            continue;
        }
        if let ShapeRef::Found(target) =
            find_field_target(entry.shape, field, ctx.max_kind, ctx.node_kinds)
        {
            let rank = field_edge_rank(target, ctx.max_kind);
            seen_set.extend([field]);
            let slot = counts.entry(field).or_insert(FieldScore {
                has_text: CostBucket(0),
                has_tag_or_fb: CostBucket(0),
                has_sub: CostBucket(0),
                count: Count(0),
            });
            slot.has_text.0 |= rank.has_exact.0;
            slot.has_tag_or_fb.0 |= rank.has_tag_or_fb.0;
            slot.has_sub.0 |= rank.has_sub.0;
            slot.count.0 += 1;
        } else if has_absent_field_guard(entry.shape, field) == Flag::Raised {
            seen_set.extend([field]);
            let slot = counts.entry(field).or_insert(FieldScore {
                has_text: CostBucket(0),
                has_tag_or_fb: CostBucket(0),
                has_sub: CostBucket(0),
                count: Count(0),
            });
            slot.count.0 += 1;
        } else {
            // Direct edge on this field is neither node-only nor an absent-field guard.
        }
    }
}

/// Scores candidate unused fields across `entries` and returns the highest-value field to split.
///
/// When `ascent == TrieAscent::AscendedParent`, multi-valued fields are structurally excluded to
/// prevent `O(K^2)` parent-to-children scans.
pub(in super::super) fn pick_best_field(
    entries: &[Entry<'_>],
    used_fields: &[FieldCode],
    max_kind: Count,
    node_kinds: KindMask,
    ascent: TrieAscent,
    multi_valued_fields: &MultiValuedFields,
) -> FieldPick {
    let used_field_set: FxHashSet<FieldCode> = used_fields.iter().copied().collect();
    let mut counts: FxHashMap<FieldCode, FieldScore> = FxHashMap::default();
    let mut seen_set: FxHashSet<FieldCode> = FxHashSet::default();
    let ctx = FieldPickCtx {
        max_kind,
        node_kinds,
        ascent,
        multi_valued_fields,
    };
    for entry in entries {
        seen_set.clear();
        score_entry_fields(entry, &used_field_set, &mut seen_set, &mut counts, ctx);
    }
    match counts
        .into_iter()
        .max_by(|(fa, sa), (fb, sb)| sa.cmp(sb).then_with(|| u16::from(*fb).cmp(&u16::from(*fa))))
    {
        Some((field, _)) => FieldPick::Field(field),
        None => FieldPick::Absent,
    }
}
