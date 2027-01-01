//! Core `DispatchTrie` split planners (`Text`/`Op`, `FactZero`, `SemanticEdge`, `FactCmpSpan`, `NotIn`, `Field`).

use super::super::types::TextTrieEntries;
use super::super::types::TrieBuildState;
use super::ir_builders;
use super::{trie_select, trie_splits_drain, trie_splits_field};
use crate::direct_match::concepts::compiler_dag_ir::schema::DagAtom;
use crate::direct_match::concepts::compiler_shape::types::{
    FactSpanCmpKey, RootFactSpanCmp, WordSlice,
};
use crate::direct_match::concepts::compiler_trie::constants::{
    MAX_TRIE_ARENA_NODES, USED_BINDING_ACCESS, USED_BINDING_KIND, USED_BINDING_STATE,
    USED_BINDING_TARGET, USED_FACT_CMP_SPAN, USED_NOT_IN_STATIC_NAME, USED_NOT_IN_STRING_DECODED,
    USED_NOT_IN_TEXT, USED_OP, USED_QUALIFIED_NAME, USED_STATIC_NAME, USED_TEXT,
};
use crate::direct_match::concepts::compiler_trie::schema::{
    BinarySplitOp, BuildCtx, Entry, EntryShapeView, ExactTextPick, SplitBranch, SplitPlan,
    TextGroupSpan, TextKeyEntry, TextSplitPlan, TriePackInputs,
};
use crate::direct_match::concepts::compiler_trie::types::{
    AtomBitLookup, AtomQuery, EntrySpan, FactZeroPick, FactZeroSpec, FieldPick, KeyByteSlice,
    KeyWordSlice, NotInPick, NotInSplitKind, OwnedBuildCtx, SplitKind, TextSet, TrieAscent,
    TrieMask,
};
use crate::direct_match::concepts::program_ir::constants::MAX_VM_REGS;
use crate::direct_match::concepts::program_ir::schema::CompiledShape;
use crate::direct_match::concepts::vm_ir::schema::{CompiledFactConst, TRIE_EMPTY, TrieId};
use crate::direct_match::concepts::vm_trie::schema::TextTrie;
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::walk::concepts::syntax_tree::schema::SemanticEdge;
use ryo_language::{Count, FieldCode, Flag, SyntaxProperty};
use ryo_plan::pattern_plan::types::Comparison;
use ryo_relations::description::types::FieldMultiplicity;
use std::slice;

/// Returns the `used_mask` bit for `kind`.
const fn split_used_bit(kind: SplitKind) -> TrieMask {
    match kind {
        SplitKind::Text => USED_TEXT,
        SplitKind::Op => USED_OP,
        SplitKind::StaticName => USED_STATIC_NAME,
        SplitKind::QualifiedName => USED_QUALIFIED_NAME,
        SplitKind::BindingState => USED_BINDING_STATE,
        SplitKind::BindingAccess => USED_BINDING_ACCESS,
        SplitKind::BindingKind => USED_BINDING_KIND,
        SplitKind::BindingTarget => USED_BINDING_TARGET,
    }
}

/// Extract an exact byte-set constraint for `kind` from `entry`.
fn extract_entry_exact_set<'a>(kind: SplitKind, entry: &Entry<'a>) -> ExactTextPick<'a> {
    match entry.view {
        EntryShapeView::Node {
            shape: shape_ir, ..
        } => {
            let AtomBitLookup::Bit(bit) = trie_splits_drain::find_atom_bit(
                shape_ir,
                entry.atoms_rem,
                AtomQuery::ExactSplit(kind),
            ) else {
                return ExactTextPick::Absent;
            };
            match shape_ir.atoms.get(usize::from(bit.0)) {
                Some(
                    DagAtom::SourceExact(words)
                    | DagAtom::OpExact(words)
                    | DagAtom::FactExact { words, .. },
                ) => ExactTextPick::Atom {
                    bit,
                    words: WordSlice(words.0.as_ref()),
                },
                _ => ExactTextPick::Absent,
            }
        }
        EntryShapeView::AscendedParent(shape) => {
            let set = match kind {
                SplitKind::Text => trie_select::exact_source_set(shape),
                SplitKind::Op => trie_select::exact_op_set(shape),
                SplitKind::StaticName => trie_select::exact_static_name_set(shape),
                SplitKind::QualifiedName => trie_select::exact_qualified_name_set(shape),
                SplitKind::BindingState => trie_select::exact_binding_state_set(shape),
                SplitKind::BindingAccess => trie_select::exact_binding_access_set(shape),
                SplitKind::BindingKind => trie_select::exact_binding_kind_set(shape),
                SplitKind::BindingTarget => trie_select::exact_binding_target_set(shape),
            };
            match set {
                TextSet::Set(words) => ExactTextPick::AscendedParent(words),
                TextSet::Absent => ExactTextPick::Absent,
            }
        }
    }
}

/// Append one `TextKeyEntry` per word in `words` into flat buffer `out`.
pub(super) fn push_text_key_entries<'a>(
    out: &mut Vec<TextKeyEntry<'a>>,
    words: WordSlice<'a>,
    next: Entry<'a>,
) {
    for word in words.0 {
        out.push(TextKeyEntry {
            word: KeyByteSlice(word.as_ref()),
            entry: next,
        });
    }
}

/// Group a sorted slice of `TextKeyEntry` items into contiguous spans by exact word.
fn group_sorted_text_entries<'a>(flat: &[TextKeyEntry<'a>]) -> Vec<TextGroupSpan<'a>> {
    let mut groups = Vec::with_capacity(flat.len().min(8));
    let mut cur_start = 0_usize;
    let Some(first) = flat.first() else {
        return groups;
    };
    let mut cur_word = first.word;
    for (idx, item) in flat.iter().enumerate() {
        if item.word != cur_word {
            groups.push(TextGroupSpan {
                word: cur_word,
                span: EntrySpan {
                    start: Count(cur_start),
                    len: Count(idx - cur_start),
                },
            });
            cur_word = item.word;
            cur_start = idx;
        }
    }
    groups.push(TextGroupSpan {
        word: cur_word,
        span: EntrySpan {
            start: Count(cur_start),
            len: Count(flat.len() - cur_start),
        },
    });
    groups
}

/// Plans a text, op, or exact-fact `TextTrie` / dense enum split for `kind`.
pub(super) fn plan_text_split<'a>(
    entries: &[Entry<'a>],
    ctx: OwnedBuildCtx,
    kind: SplitKind,
) -> SplitPlan<'a> {
    let used_bit = split_used_bit(kind);
    if (ctx.used_mask.0 & used_bit.0) != 0 {
        return SplitPlan::Leaf;
    }
    let matched_count = entries
        .iter()
        .filter(|entry| !matches!(extract_entry_exact_set(kind, entry), ExactTextPick::Absent))
        .count();
    if matched_count == 0 {
        return SplitPlan::Leaf;
    }
    let mut flat = Vec::with_capacity(matched_count);
    let mut wildcard = Vec::with_capacity(entries.len() - matched_count);
    let mut branch_cids = Vec::with_capacity(matched_count);
    for &entry in entries {
        match extract_entry_exact_set(kind, &entry) {
            ExactTextPick::Atom { bit, words } => {
                branch_cids.push(entry.cid);
                let mut next = trie_splits_drain::consume_atom(entry, bit);
                next.text_or_op = Flag::Raised;
                push_text_key_entries(&mut flat, words, next);
            }
            ExactTextPick::AscendedParent(words) => {
                branch_cids.push(entry.cid);
                let next = Entry {
                    text_or_op: Flag::Raised,
                    ..entry
                };
                push_text_key_entries(&mut flat, words, next);
            }
            ExactTextPick::Absent => wildcard.push(entry),
        }
    }
    if flat.is_empty() {
        return SplitPlan::Leaf;
    }
    flat.sort_unstable_by_key(|item| item.word);
    let groups = group_sorted_text_entries(&flat);
    let entries_flat = flat.iter().map(|item| item.entry).collect();
    let next_mask = TrieMask(ctx.used_mask.0 | used_bit.0);
    let next_ctx = OwnedBuildCtx {
        used_mask: next_mask,
        root_used_mask: if ctx.depth.0 == 0 {
            next_mask
        } else {
            ctx.root_used_mask
        },
        ..ctx
    };
    SplitPlan::Branch(Box::new(SplitBranch::Text(Box::new(TextSplitPlan {
        kind,
        live: trie_select::live_set(entries),
        entries_flat,
        groups,
        branch_cids,
        wildcard,
        next_ctx,
    }))))
}

/// Inspect `entry` for a `FactZero(property)` constraint.
fn extract_entry_fact_zero(entry: &Entry<'_>, property: SyntaxProperty) -> FactZeroPick {
    match entry.view {
        EntryShapeView::Node {
            shape: shape_ir, ..
        } => match trie_splits_drain::find_atom_bit(
            shape_ir,
            entry.atoms_rem,
            AtomQuery::FactZero(property),
        ) {
            AtomBitLookup::Bit(bit) => FactZeroPick::Atom(bit),
            AtomBitLookup::Absent => FactZeroPick::Absent,
        },
        EntryShapeView::AscendedParent(shape) => {
            if trie_select::has_fact_zero(shape, property) == Flag::Raised {
                FactZeroPick::AscendedParent
            } else {
                FactZeroPick::Absent
            }
        }
    }
}

/// Plans a binary `FactZero` split for `spec`.
pub(super) fn plan_fact_zero_split<'a>(
    entries: &[Entry<'a>],
    ctx: OwnedBuildCtx,
    spec: FactZeroSpec,
) -> SplitPlan<'a> {
    if (ctx.used_mask.0 & spec.used_bit.0) != 0 {
        return SplitPlan::Leaf;
    }
    let matched_count = entries
        .iter()
        .filter(|entry| {
            !matches!(
                extract_entry_fact_zero(entry, spec.property),
                FactZeroPick::Absent
            )
        })
        .count();
    if matched_count == 0 {
        return SplitPlan::Leaf;
    }
    let mut matched = Vec::with_capacity(matched_count);
    let mut wildcard = Vec::with_capacity(entries.len() - matched_count);
    for &entry in entries {
        match extract_entry_fact_zero(&entry, spec.property) {
            FactZeroPick::Atom(bit) => matched.push(trie_splits_drain::consume_atom(entry, bit)),
            FactZeroPick::AscendedParent => matched.push(entry),
            FactZeroPick::Absent => wildcard.push(entry),
        }
    }
    if matched.is_empty() {
        return SplitPlan::Leaf;
    }
    let next_mask = TrieMask(ctx.used_mask.0 | spec.used_bit.0);
    let next_ctx = OwnedBuildCtx {
        used_mask: next_mask,
        root_used_mask: if ctx.depth.0 == 0 {
            next_mask
        } else {
            ctx.root_used_mask
        },
        ..ctx
    };
    SplitPlan::Branch(Box::new(SplitBranch::Binary {
        op: BinarySplitOp::FactZero(spec.property),
        live: trie_select::live_set(entries),
        matched,
        wildcard,
        next_ctx,
    }))
}

/// Test whether `entry` requires a positive semantic edge `edge`.
fn entry_has_semantic_edge(entry: &Entry<'_>, edge: SemanticEdge) -> Flag {
    match entry.view {
        EntryShapeView::Node {
            shape: shape_ir, ..
        } if edge == SemanticEdge::Shadowed => shape_ir.hints.has_shadowed,
        EntryShapeView::Node {
            shape: shape_ir, ..
        } => trie_select::has_positive_semantic_edge(&shape_ir.vm_shape, edge),
        EntryShapeView::AscendedParent(shape) => {
            trie_select::has_positive_semantic_edge(shape, edge)
        }
    }
}

/// Plans a binary `HasSemanticEdge` split for `edge`.
pub(super) fn plan_has_semantic_edge_split<'a>(
    entries: &[Entry<'a>],
    ctx: OwnedBuildCtx,
    edge: SemanticEdge,
    used_bit: TrieMask,
) -> SplitPlan<'a> {
    if (ctx.used_mask.0 & used_bit.0) != 0 {
        return SplitPlan::Leaf;
    }
    let matched_count = entries
        .iter()
        .filter(|entry| entry_has_semantic_edge(entry, edge) == Flag::Raised)
        .count();
    if matched_count == 0 {
        return SplitPlan::Leaf;
    }
    let mut matched = Vec::with_capacity(matched_count);
    let mut wildcard = Vec::with_capacity(entries.len() - matched_count);
    for &entry in entries {
        if entry_has_semantic_edge(&entry, edge) == Flag::Raised {
            matched.push(entry);
        } else {
            wildcard.push(entry);
        }
    }
    if matched.is_empty() {
        return SplitPlan::Leaf;
    }
    let next_mask = TrieMask(ctx.used_mask.0 | used_bit.0);
    let next_ctx = OwnedBuildCtx {
        used_mask: next_mask,
        root_used_mask: if ctx.depth.0 == 0 {
            next_mask
        } else {
            ctx.root_used_mask
        },
        ..ctx
    };
    SplitPlan::Branch(Box::new(SplitBranch::Binary {
        op: BinarySplitOp::HasSemanticEdge(edge),
        live: trie_select::live_set(entries),
        matched,
        wildcard,
        next_ctx,
    }))
}

/// Broadens strict span comparisons (`>`/`<`) into inclusive (`>=`/`<=`) for shared trie splits.
const fn broaden_span_cmp(key: FactSpanCmpKey) -> FactSpanCmpKey {
    let op = match key.op {
        Comparison::Greater | Comparison::AtLeast => Comparison::AtLeast,
        Comparison::Less | Comparison::AtMost => Comparison::AtMost,
        Comparison::Equal => Comparison::Equal,
        Comparison::Unequal => Comparison::Unequal,
        Comparison::Matches => Comparison::Matches,
        Comparison::Excludes => Comparison::Excludes,
        Comparison::In => Comparison::In,
        Comparison::NotIn => Comparison::NotIn,
        Comparison::StartsWith => Comparison::StartsWith,
        Comparison::NotStartsWith => Comparison::NotStartsWith,
        Comparison::EndsWith => Comparison::EndsWith,
        Comparison::NotEndsWith => Comparison::NotEndsWith,
        Comparison::Glob => Comparison::Glob,
        Comparison::NotGlob => Comparison::NotGlob,
    };
    FactSpanCmpKey { op, ..key }
}

/// Plans a root-depth `FactCmpSpan` split on the most common broadened span key.
pub(super) fn plan_fact_cmp_span_split<'a>(
    entries: &[Entry<'a>],
    ctx: OwnedBuildCtx,
) -> SplitPlan<'a> {
    if ctx.depth.0 != 0 || (ctx.used_mask.0 & USED_FACT_CMP_SPAN.0) != 0 {
        return SplitPlan::Leaf;
    }
    let mut counts: FxHashMap<FactSpanCmpKey, Count> = FxHashMap::with_hasher(FxBuildHasher);
    for entry in entries {
        if let RootFactSpanCmp::Found(key) = entry.root_fact_cmp_span {
            counts.entry(broaden_span_cmp(key)).or_insert(Count(0)).0 += 1;
        }
    }
    let Some((best_key, best_count)) = counts.into_iter().max_by_key(|&(_, count)| count) else {
        return SplitPlan::Leaf;
    };
    let mut matched = Vec::with_capacity(best_count.0);
    let mut wildcard = Vec::with_capacity(entries.len().saturating_sub(best_count.0));
    for &entry in entries {
        if let RootFactSpanCmp::Found(key) = entry.root_fact_cmp_span
            && broaden_span_cmp(key) == best_key
        {
            matched.push(entry);
        } else {
            wildcard.push(entry);
        }
    }
    let next_mask = TrieMask(ctx.used_mask.0 | USED_FACT_CMP_SPAN.0);
    let next_ctx = OwnedBuildCtx {
        used_mask: next_mask,
        root_used_mask: next_mask,
        ..ctx
    };
    SplitPlan::Branch(Box::new(SplitBranch::Binary {
        op: BinarySplitOp::FactCmpSpan(best_key),
        live: trie_select::live_set(entries),
        matched,
        wildcard,
        next_ctx,
    }))
}

/// Borrow the first excluded byte-word set for `prop` (`not in` / `!=`) on an ascended parent shape.
fn extract_not_in_fact_parent(shape: &CompiledShape, prop: SyntaxProperty) -> NotInPick<'_> {
    for test in &shape.fact_tests {
        if test.property != prop {
            continue;
        }
        match (test.operator, &test.expected) {
            (Comparison::NotIn, CompiledFactConst::ByteSet(set)) if !set.is_empty() => {
                return NotInPick::AscendedParent(KeyWordSlice(set.as_ref()));
            }
            (Comparison::Unequal, CompiledFactConst::Bytes(word)) => {
                return NotInPick::AscendedParent(KeyWordSlice(slice::from_ref(word)));
            }
            _ => {}
        }
    }
    NotInPick::Absent
}

/// Extract zero-copy `NotInPick` for `kind` from `entry`.
fn extract_entry_not_in<'a>(entry: &Entry<'a>, kind: NotInSplitKind) -> NotInPick<'a> {
    match entry.view {
        EntryShapeView::Node {
            shape: shape_ir, ..
        } => {
            let AtomBitLookup::Bit(bit) =
                trie_splits_drain::find_atom_bit(shape_ir, entry.atoms_rem, AtomQuery::NotIn(kind))
            else {
                return NotInPick::Absent;
            };
            match shape_ir.atoms.get(usize::from(bit.0)) {
                Some(
                    DagAtom::SourceNotIn(words)
                    | DagAtom::FactNotIn {
                        excluded: words, ..
                    },
                ) => NotInPick::Atom {
                    bit,
                    words: KeyWordSlice(words.0.as_ref()),
                },
                _ => NotInPick::Absent,
            }
        }
        EntryShapeView::AscendedParent(shape) => match kind {
            NotInSplitKind::Text => {
                if shape.exclude_source_one_of.is_empty() {
                    NotInPick::Absent
                } else {
                    NotInPick::AscendedParent(KeyWordSlice(shape.exclude_source_one_of.as_ref()))
                }
            }
            NotInSplitKind::StaticName => {
                extract_not_in_fact_parent(shape, SyntaxProperty::StaticName)
            }
            NotInSplitKind::StringDecoded => {
                extract_not_in_fact_parent(shape, SyntaxProperty::StringDecoded)
            }
        },
    }
}

/// Build a `TextTrie` used solely for set-membership exclusion checks (values are dummy `TrieId(0)`).
fn build_excluded_text_trie(words: KeyWordSlice<'_>) -> TextTrie {
    let entries: Vec<(Box<[u8]>, TrieId)> = words
        .0
        .iter()
        .map(|word| (Box::<[u8]>::from(word.as_ref()), TrieId(0)))
        .collect();
    ir_builders::build_text_trie(TextTrieEntries(entries), ir_builders::empty_clause_set())
}

/// Plans a binary `NotInText`, `NotInStaticName`, or `NotInStringDecoded` split.
pub(super) fn plan_not_in_split<'a>(
    entries: &[Entry<'a>],
    ctx: OwnedBuildCtx,
    kind: NotInSplitKind,
) -> SplitPlan<'a> {
    let used_bit = match kind {
        NotInSplitKind::Text => USED_NOT_IN_TEXT,
        NotInSplitKind::StaticName => USED_NOT_IN_STATIC_NAME,
        NotInSplitKind::StringDecoded => USED_NOT_IN_STRING_DECODED,
    };
    if (ctx.used_mask.0 & used_bit.0) != 0 {
        return SplitPlan::Leaf;
    }
    let mut counts: FxHashMap<KeyWordSlice<'a>, Count> = FxHashMap::with_hasher(FxBuildHasher);
    for entry in entries {
        match extract_entry_not_in(entry, kind) {
            NotInPick::Atom { words, .. } | NotInPick::AscendedParent(words) => {
                counts.entry(words).or_insert(Count(0)).0 += 1;
            }
            NotInPick::Absent => {}
        }
    }
    let Some((best_words, best_count)) = counts
        .into_iter()
        .max_by(|(lw, lc), (rw, rc)| lc.cmp(rc).then_with(|| rw.cmp(lw)))
    else {
        return SplitPlan::Leaf;
    };
    let mut matched = Vec::with_capacity(best_count.0);
    let mut wildcard = Vec::with_capacity(entries.len().saturating_sub(best_count.0));
    for &entry in entries {
        match extract_entry_not_in(&entry, kind) {
            NotInPick::Atom { bit, words } if words == best_words => {
                matched.push(trie_splits_drain::consume_atom(entry, bit));
            }
            NotInPick::AscendedParent(words) if words == best_words => matched.push(entry),
            NotInPick::Atom { .. } | NotInPick::AscendedParent(_) | NotInPick::Absent => {
                wildcard.push(entry);
            }
        }
    }
    let next_mask = TrieMask(ctx.used_mask.0 | used_bit.0);
    let next_ctx = OwnedBuildCtx {
        used_mask: next_mask,
        root_used_mask: if ctx.depth.0 == 0 {
            next_mask
        } else {
            ctx.root_used_mask
        },
        ..ctx
    };
    SplitPlan::Branch(Box::new(SplitBranch::Binary {
        op: BinarySplitOp::NotIn {
            kind,
            excluded: build_excluded_text_trie(best_words),
        },
        live: trie_select::live_set(entries),
        matched,
        wildcard,
        next_ctx,
    }))
}

/// Reserves a field placeholder and partitions entries for a `TrieNode::Field` split.
pub(super) fn plan_field_split_step<'a>(
    state: &mut TrieBuildState,
    entries: &[Entry<'a>],
    ctx: OwnedBuildCtx,
    inputs: &TriePackInputs<'_>,
    used_fields: &[FieldCode],
) -> SplitPlan<'a> {
    if state.arena.len() >= MAX_TRIE_ARENA_NODES || usize::from(ctx.trail_len.0) >= MAX_VM_REGS {
        return SplitPlan::Leaf;
    }
    let FieldPick::Field(field) = trie_splits_field::pick_best_field_for_entries(
        entries,
        used_fields,
        inputs.max_kind,
        inputs.node_kinds,
        ctx.ascent,
        &inputs.multi_valued_fields,
    ) else {
        return SplitPlan::Leaf;
    };
    if ctx.ascent == TrieAscent::AscendedParent
        && inputs.multi_valued_fields[field] == FieldMultiplicity::Multiple
    {
        return SplitPlan::Leaf;
    }
    let field_node_id = state.alloc_placeholder(trie_select::live_set(entries));
    if field_node_id == TRIE_EMPTY {
        return SplitPlan::Leaf;
    }
    let base_bind = state.next_field_bind_idx();
    let build_ctx = BuildCtx {
        depth: ctx.depth,
        trail_len: ctx.trail_len,
        max_kind: inputs.max_kind,
        node_kinds: inputs.node_kinds,
        multi_valued_fields: &inputs.multi_valued_fields,
        in_multi_field: ctx.in_multi_field,
        after_child_kind: ctx.after_child_kind,
    };
    let plan = trie_splits_field::partition_field_split(
        entries,
        field,
        field_node_id,
        base_bind,
        build_ctx,
    );
    state.append_field_binds(&plan.new_binds);
    SplitPlan::Branch(Box::new(SplitBranch::Field {
        plan: Box::new(plan),
        ctx,
    }))
}
