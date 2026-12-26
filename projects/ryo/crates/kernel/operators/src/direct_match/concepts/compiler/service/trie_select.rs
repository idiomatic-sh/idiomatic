//! Trie builder state methods, feature extractors, and field-split scoring.

use super::super::constants::{WILDCARD_KIND_THRESHOLD, WORD_MASK, WORD_SHIFT};
use super::super::types::{
    AbsentFieldEdge, ChildSingleTest, CostBucket, Entry, FieldPick, FieldScore, FieldTargetEdge,
    ParentKinds, PendingChildSplit, ShapeRef, TextSet, TrieBuildState, WordSlice,
};
use super::{classify, gates};
use crate::direct_match::concepts::vm_ir::schema::{
    ClauseFastGate, ClauseSet, CompiledFactConst, LineExact, OpSpellingFilter, TRIE_EMPTY, TrieId,
    TrieNode,
};
use crate::direct_match::schema::CompiledShape;
use rustc_hash::FxHashMap;
use ryo_language::{Count, FieldCode, Flag, SyntaxProperty};
use ryo_plan::pattern_plan::types::{Comparison, EdgePath, MatchElement, Navigation, Seal};
use std::slice;

impl TrieBuildState {
    pub(super) fn alloc(&mut self, node: TrieNode) -> TrieId {
        let id = u32::try_from(self.arena.len()).unwrap_or(u32::MAX - 1);
        self.arena.push(node);
        TrieId(id)
    }

    pub(super) fn record_leaf(&mut self, entries: &[Entry<'_>]) -> TrieId {
        if entries.is_empty() {
            return TRIE_EMPTY;
        }
        let mut ids = Vec::with_capacity(entries.len());
        for &e in entries {
            let i = usize::from(e.cid.0);
            ids.push(e.cid.0);
            if e.text_or_op == Flag::Raised {
                self.fully_text_indexed[i] = Flag::Raised;
            } else {
                self.non_text_path[i] = Flag::Raised;
            }
            if e.parent_proven == Flag::Raised {
                self.proven_parent[i] = Flag::Raised;
            } else {
                self.non_parent_path[i] = Flag::Raised;
            }
            if self.seen_leaf[i] == Flag::Lowered {
                self.seen_leaf[i] = Flag::Raised;
                self.proven_facts[i] = e.proven_facts;
                self.proven_edges[i] = e.proven_edges;
            } else {
                self.proven_facts[i].0 &= e.proven_facts.0;
                self.proven_edges[i].0 &= e.proven_edges.0;
            }
        }
        ids.sort_unstable();
        ids.dedup();
        if let [cid] = ids.as_slice() {
            let word = *cid >> WORD_SHIFT;
            let bit = 1_u64 << (*cid & u16::from(WORD_MASK));
            return self.alloc(TrieNode::SingleLeaf {
                cid: *cid,
                word,
                bit,
                gate: ClauseFastGate::default(),
            });
        }
        self.alloc(TrieNode::Leaf(ClauseSet::from(ids)))
    }
}

pub(super) fn live_set(entries: &[Entry<'_>]) -> ClauseSet {
    ClauseSet::from(entries.iter().map(|e| e.cid.0).collect::<Vec<_>>())
}

pub(super) fn exact_source_set(shape: &CompiledShape) -> TextSet<'_> {
    match shape
        .source_one_of
        .iter()
        .filter(|set| !set.is_empty() && set.len() <= 16)
        .min_by_key(|set| set.len())
        .map(Box::as_ref)
    {
        Some(set) => TextSet::Set(WordSlice(set)),
        None => TextSet::Absent,
    }
}

fn exact_fact_bytes_set(shape: &CompiledShape, prop: SyntaxProperty) -> TextSet<'_> {
    let mut best = TextSet::Absent;
    for ft in &shape.fact_tests {
        if ft.property != prop {
            continue;
        }
        let slice = match (ft.operator, &ft.expected) {
            (Comparison::Equal, CompiledFactConst::Bytes(b)) if !b.is_empty() => slice::from_ref(b),
            (Comparison::In, CompiledFactConst::ByteSet(bs))
                if !bs.is_empty() && bs.len() <= 16 && bs.iter().all(|b| !b.is_empty()) =>
            {
                bs.as_ref()
            }
            _ => continue,
        };
        let better = match best {
            TextSet::Absent => true,
            TextSet::Set(prev) => slice.len() < prev.0.len(),
        };
        if better {
            best = TextSet::Set(WordSlice(slice));
        }
    }
    best
}

pub(super) fn exact_static_name_set(shape: &CompiledShape) -> TextSet<'_> {
    exact_fact_bytes_set(shape, SyntaxProperty::StaticName)
}

pub(super) fn exact_qualified_name_set(shape: &CompiledShape) -> TextSet<'_> {
    exact_fact_bytes_set(shape, SyntaxProperty::QualifiedName)
}

pub(super) fn exact_binding_state_set(shape: &CompiledShape) -> TextSet<'_> {
    exact_fact_bytes_set(shape, SyntaxProperty::BindingState)
}

pub(super) fn exact_binding_access_set(shape: &CompiledShape) -> TextSet<'_> {
    exact_fact_bytes_set(shape, SyntaxProperty::BindingAccess)
}

pub(super) fn exact_binding_kind_set(shape: &CompiledShape) -> TextSet<'_> {
    exact_fact_bytes_set(shape, SyntaxProperty::BindingKind)
}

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

pub(super) fn is_narrow_kind_set(target: &CompiledShape, max_kind: Count) -> Flag {
    if !target.kinds.is_empty()
        && target.kinds.len() < WILDCARD_KIND_THRESHOLD
        && target
            .kinds
            .iter()
            .all(|k| usize::from(u16::from(*k)) < max_kind.0)
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

pub(super) fn direct_parent_kinds(shape: &CompiledShape, max_kind: Count) -> ParentKinds<'_> {
    match shape.edges.iter().find_map(|e| {
        (classify::pos_seal(e.seal) == Flag::Raised
            && e.navigation == Navigation::Parent
            && matches!(e.through, EdgePath::Direct)
            && matches!(e.target.element, MatchElement::Node | MatchElement::Element)
            && is_narrow_kind_set(&e.target, max_kind) == Flag::Raised)
        .then_some(e.target.kinds.as_ref())
    }) {
        Some(ks) => ParentKinds::Kinds(ks),
        None => ParentKinds::Absent,
    }
}

pub(super) fn find_absent_field_edge(shape: &CompiledShape, field: FieldCode) -> AbsentFieldEdge {
    match shape.edges.iter().position(|e| {
        matches!(e.seal, Seal::Absent | Seal::Count(Count(0)))
            && e.navigation == Navigation::Field(field)
            && matches!(e.through, EdgePath::Direct)
            && e.target.element == MatchElement::Node
            && e.target.kinds.is_empty()
            && classify::shape_has_no_local_tests(&e.target) == Flag::Raised
            && e.target.edges.is_empty()
    }) {
        Some(idx) => AbsentFieldEdge::Found(Count(idx)),
        None => AbsentFieldEdge::Absent,
    }
}

pub(super) fn has_absent_field_guard(shape: &CompiledShape, field: FieldCode) -> Flag {
    if shape.edges.iter().any(|e| {
        matches!(e.seal, Seal::Absent | Seal::Count(Count(0)))
            && e.navigation == Navigation::Field(field)
            && matches!(e.through, EdgePath::Direct)
            && e.target.element == MatchElement::Node
            && e.target.kinds.is_empty()
            && classify::shape_has_no_local_tests(&e.target) == Flag::Raised
            && e.target.edges.is_empty()
    }) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

pub(super) fn find_field_target_edge(
    shape: &CompiledShape,
    field: FieldCode,
    max_kind: Count,
) -> FieldTargetEdge<'_> {
    let mut fallback = FieldTargetEdge::Absent;
    for (idx, e) in shape.edges.iter().enumerate() {
        if classify::pos_seal(e.seal) == Flag::Raised
            && e.navigation == Navigation::Field(field)
            && matches!(e.through, EdgePath::Direct)
            && e.target.element == MatchElement::Node
        {
            if is_narrow_kind_set(&e.target, max_kind) == Flag::Raised {
                return FieldTargetEdge::Found {
                    edge_idx: Count(idx),
                    target: &e.target,
                };
            }
            if matches!(fallback, FieldTargetEdge::Absent) {
                fallback = FieldTargetEdge::Found {
                    edge_idx: Count(idx),
                    target: &e.target,
                };
            }
        }
    }
    fallback
}

pub(super) fn find_field_target(
    shape: &CompiledShape,
    field: FieldCode,
    max_kind: Count,
) -> ShapeRef<'_> {
    match find_field_target_edge(shape, field, max_kind) {
        FieldTargetEdge::Found { target, .. } => ShapeRef::Found(target),
        FieldTargetEdge::Absent => ShapeRef::Absent,
    }
}

pub(super) fn classify_child_single_test(shape: &CompiledShape) -> ChildSingleTest {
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
    let active_count = usize::from(has_tag)
        + usize::from(has_op)
        + usize::from(has_src)
        + usize::from(has_fact);
    if active_count != 1 {
        return ChildSingleTest::Other;
    }
    if has_tag && shape.tags.len() == 1 {
        return ChildSingleTest::One(PendingChildSplit::Tag);
    }
    if has_op && matches!(exact_op_set(shape), TextSet::Set(_)) {
        return ChildSingleTest::One(PendingChildSplit::Op);
    }
    if has_src && shape.source_one_of.len() == 1 && matches!(exact_source_set(shape), TextSet::Set(_))
    {
        return ChildSingleTest::One(PendingChildSplit::Text);
    }
    if has_fact && shape.fact_tests.len() == 1 {
        let ft = &shape.fact_tests[0];
        let exact = match (ft.operator, &ft.expected) {
            (Comparison::Equal, CompiledFactConst::Bytes(b)) => !b.is_empty(),
            (Comparison::In, CompiledFactConst::ByteSet(bs)) => {
                !bs.is_empty() && bs.len() <= 16 && bs.iter().all(|b| !b.is_empty())
            }
            _ => false,
        };
        if exact {
            return match ft.property {
                SyntaxProperty::StaticName => ChildSingleTest::One(PendingChildSplit::StaticName),
                SyntaxProperty::QualifiedName => {
                    ChildSingleTest::One(PendingChildSplit::QualifiedName)
                }
                SyntaxProperty::BindingState => {
                    ChildSingleTest::One(PendingChildSplit::BindingState)
                }
                SyntaxProperty::BindingAccess => {
                    ChildSingleTest::One(PendingChildSplit::BindingAccess)
                }
                SyntaxProperty::BindingKind => {
                    ChildSingleTest::One(PendingChildSplit::BindingKind)
                }
                _ => ChildSingleTest::Other,
            };
        }
    }
    ChildSingleTest::Other
}

pub(super) fn pick_best_field(
    entries: &[Entry<'_>],
    used_fields: &[FieldCode],
    max_kind: Count,
) -> FieldPick {
    let mut counts: FxHashMap<FieldCode, FieldScore> = FxHashMap::default();
    let mut seen: Vec<FieldCode> = Vec::new();
    for entry in entries {
        seen.clear();
        for e in &entry.shape.edges {
            let Navigation::Field(f) = e.navigation else {
                continue;
            };
            if used_fields.contains(&f)
                || !matches!(e.through, EdgePath::Direct)
                || seen.contains(&f)
            {
                continue;
            }
            if let ShapeRef::Found(target) = find_field_target(entry.shape, f, max_kind) {
                let has_text = u8::from(
                    matches!(exact_source_set(target), TextSet::Set(_))
                        || matches!(exact_static_name_set(target), TextSet::Set(_))
                        || matches!(exact_qualified_name_set(target), TextSet::Set(_))
                        || matches!(exact_op_set(target), TextSet::Set(_)),
                );
                let has_tag_or_fb = u8::from(
                    target.tags.len() == 1 || gates::shape_first_byte(target).0 != [u64::MAX; 2],
                );
                let has_sub = u8::from(target.edges.iter().any(|se| {
                    classify::pos_seal(se.seal) == Flag::Raised
                        && matches!(se.navigation, Navigation::Field(_))
                        && matches!(se.through, EdgePath::Direct)
                        && matches!(se.target.element, MatchElement::Node | MatchElement::Element)
                        && (matches!(exact_source_set(&se.target), TextSet::Set(_))
                            || matches!(exact_static_name_set(&se.target), TextSet::Set(_))
                            || matches!(exact_qualified_name_set(&se.target), TextSet::Set(_))
                            || matches!(exact_op_set(&se.target), TextSet::Set(_)))
                }));
                seen.push(f);
                let slot = counts.entry(f).or_insert(FieldScore {
                    has_text: CostBucket(0),
                    has_tag_or_fb: CostBucket(0),
                    has_sub: CostBucket(0),
                    count: Count(0),
                });
                slot.has_text.0 |= has_text;
                slot.has_tag_or_fb.0 |= has_tag_or_fb;
                slot.has_sub.0 |= has_sub;
                slot.count.0 += 1;
            } else if has_absent_field_guard(entry.shape, f) == Flag::Raised {
                seen.push(f);
                let slot = counts.entry(f).or_insert(FieldScore {
                    has_text: CostBucket(0),
                    has_tag_or_fb: CostBucket(0),
                    has_sub: CostBucket(0),
                    count: Count(0),
                });
                slot.count.0 += 1;
            }
        }
    }
    match counts
        .into_iter()
        .max_by(|(fa, sa), (fb, sb)| sa.cmp(sb).then_with(|| u16::from(*fb).cmp(&u16::from(*fa))))
    {
        Some((f, _)) => FieldPick::Field(f),
        None => FieldPick::Absent,
    }
}
