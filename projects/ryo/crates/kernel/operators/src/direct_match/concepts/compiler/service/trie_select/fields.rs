//! Field-edge target selection, multi-field detection, and field-split scoring for trie building.

use super::super::super::constants::WILDCARD_KIND_THRESHOLD;
use super::super::super::types::{
    AbsentFieldEdge, ChildSingleTest, CostBucket, Entry, FieldPick, FieldScore, FieldTargetEdge,
    PendingChildSplit, TextSet, TrieAscent,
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
use std::collections::BTreeMap;
use std::mem;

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

/// Computes the selection rank of a direct positive field target edge.
fn field_edge_rank(target: &CompiledShape, max_kind: Count) -> FieldEdgeRank {
    let mut has_sub = Flag::Lowered;
    for sub_edge in &target.edges {
        if classify::pos_seal(sub_edge.seal) == Flag::Raised
            && matches!(sub_edge.navigation, Navigation::Field(_))
            && matches!(sub_edge.through, EdgePath::Direct)
            && matches!(
                sub_edge.target.element,
                MatchElement::Node | MatchElement::Element
            )
            && target_has_exact_split(&sub_edge.target) == Flag::Raised
        {
            has_sub = Flag::Raised;
            break;
        }
    }
    FieldEdgeRank {
        has_exact: CostBucket(u8::from(target_has_exact_split(target) == Flag::Raised)),
        has_tag_or_fb: CostBucket(u8::from(
            target.tags.len() == 1 || gates::shape_first_byte(target).0 != [u64::MAX; 2],
        )),
        has_sub: CostBucket(u8::from(has_sub == Flag::Raised)),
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
    match shape
        .edges
        .iter()
        .enumerate()
        .filter(|(_, edge)| {
            classify::pos_seal(edge.seal) == Flag::Raised
                && edge.navigation == Navigation::Field(field)
                && matches!(edge.through, EdgePath::Direct)
                && is_node_only_target(&edge.target, node_kinds) == Flag::Raised
        })
        .map(|(idx, edge)| (idx, &edge.target, field_edge_rank(&edge.target, max_kind)))
        .max_by(|(idx_a, _, rank_a), (idx_b, _, rank_b)| {
            rank_a.cmp(rank_b).then_with(|| idx_b.cmp(idx_a))
        }) {
        Some((idx, target, _)) => FieldTargetEdge::Found {
            edge_idx: Count(idx),
            target,
        },
        None => FieldTargetEdge::Absent,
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

/// Best field-edge signal observed for a single field within the current clause entry.
#[derive(Clone, Copy)]
enum EntryFieldBest {
    /// Through-wrapped positive edge or bare absent-field guard without a direct positive edge.
    PresentOnly,
    /// Direct positive node-only field edge with its highest observed selectivity rank.
    Direct(FieldEdgeRank),
}

/// Single-pass field scorer aggregating candidate field split scores across all entries.
struct FieldPicker<'a> {
    /// Fields already split on this trie path.
    used_field_set: FxHashSet<FieldCode>,
    /// Aggregate field scores across completed entries.
    counts: FxHashMap<FieldCode, FieldScore>,
    /// Deterministic per-entry field map flushed whenever `current_entry` changes.
    entry_fields: BTreeMap<FieldCode, EntryFieldBest>,
    /// Entry ordinal currently accumulated in `entry_fields`.
    current_entry: Option<usize>,
    /// Shared static scoring context.
    ctx: FieldPickCtx<'a>,
}

impl FieldPicker<'_> {
    /// Commits accumulated field signals for the completed entry into `self.counts`.
    fn flush_entry(&mut self) {
        for (field, best) in mem::take(&mut self.entry_fields) {
            let slot = self.counts.entry(field).or_insert(FieldScore {
                has_text: CostBucket(0),
                has_tag_or_fb: CostBucket(0),
                has_sub: CostBucket(0),
                count: Count(0),
            });
            if let EntryFieldBest::Direct(rank) = best {
                slot.has_text.0 |= rank.has_exact.0;
                slot.has_tag_or_fb.0 |= rank.has_tag_or_fb.0;
                slot.has_sub.0 |= rank.has_sub.0;
            }
            slot.count.0 += 1;
        }
    }

    /// Inspects one field edge belonging to `entry_idx` in O(edge) time without re-scanning sibling edges.
    fn record_edge(&mut self, entry_idx: usize, edge: &CompiledEdge) {
        if self.current_entry != Some(entry_idx) {
            self.flush_entry();
            self.current_entry = Some(entry_idx);
        }
        let Navigation::Field(field) = edge.navigation else {
            return;
        };
        if self.used_field_set.contains(&field)
            || (self.ctx.ascent == TrieAscent::AscendedParent
                && self.ctx.multi_valued_fields.multiplicity(field) == FieldMultiplicity::Multiple)
        {
            return;
        }
        if !matches!(edge.through, EdgePath::Direct) {
            if classify::pos_seal(edge.seal) == Flag::Raised
                && is_node_only_target(&edge.target, self.ctx.node_kinds) == Flag::Raised
                && !self.entry_fields.contains_key(&field)
            {
                self.entry_fields
                    .extend([(field, EntryFieldBest::PresentOnly)]);
            }
            return;
        }
        if classify::pos_seal(edge.seal) == Flag::Raised
            && is_node_only_target(&edge.target, self.ctx.node_kinds) == Flag::Raised
        {
            let target = &edge.target;
            let mut has_sub = Flag::Lowered;
            for sub_edge in &target.edges {
                if classify::pos_seal(sub_edge.seal) == Flag::Raised
                    && matches!(sub_edge.navigation, Navigation::Field(_))
                    && matches!(sub_edge.through, EdgePath::Direct)
                    && matches!(
                        sub_edge.target.element,
                        MatchElement::Node | MatchElement::Element
                    )
                    && target_has_exact_split(&sub_edge.target) == Flag::Raised
                {
                    has_sub = Flag::Raised;
                    break;
                }
            }
            let rank = FieldEdgeRank {
                has_exact: CostBucket(u8::from(target_has_exact_split(target) == Flag::Raised)),
                has_tag_or_fb: CostBucket(u8::from(
                    target.tags.len() == 1 || gates::shape_first_byte(target).0 != [u64::MAX; 2],
                )),
                has_sub: CostBucket(u8::from(has_sub == Flag::Raised)),
                is_narrow: CostBucket(u8::from(
                    is_narrow_kind_set(target, self.ctx.max_kind) == Flag::Raised,
                )),
            };
            match self.entry_fields.get_mut(&field) {
                Some(EntryFieldBest::Direct(prev)) => {
                    if rank > *prev {
                        *prev = rank;
                    }
                }
                Some(slot @ EntryFieldBest::PresentOnly) => {
                    *slot = EntryFieldBest::Direct(rank);
                }
                None => {
                    self.entry_fields
                        .extend([(field, EntryFieldBest::Direct(rank))]);
                }
            }
        } else if matches!(edge.seal, Seal::Absent | Seal::Count(Count(0)))
            && edge.target.element == MatchElement::Node
            && edge.target.kinds.is_empty()
            && classify::shape_has_no_local_tests(&edge.target) == Flag::Raised
            && edge.target.edges.is_empty()
        {
            if !self.entry_fields.contains_key(&field) {
                self.entry_fields
                    .extend([(field, EntryFieldBest::PresentOnly)]);
            }
        } else {
            // Direct edge on this field is neither node-only nor a bare absent-field guard.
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
    let mut picker = FieldPicker {
        used_field_set: used_fields.iter().copied().collect(),
        counts: FxHashMap::default(),
        entry_fields: BTreeMap::new(),
        current_entry: None,
        ctx: FieldPickCtx {
            max_kind,
            node_kinds,
            ascent,
            multi_valued_fields,
        },
    };
    for (entry_idx, edge) in entries
        .iter()
        .enumerate()
        .flat_map(|(entry_idx, entry)| entry.shape.edges.iter().map(move |edge| (entry_idx, edge)))
    {
        picker.record_edge(entry_idx, edge);
    }
    picker.flush_entry();
    match picker
        .counts
        .into_iter()
        .max_by(|(fa, sa), (fb, sb)| sa.cmp(sb).then_with(|| u16::from(*fb).cmp(&u16::from(*fa))))
    {
        Some((field, _)) => FieldPick::Field(field),
        None => FieldPick::Absent,
    }
}
