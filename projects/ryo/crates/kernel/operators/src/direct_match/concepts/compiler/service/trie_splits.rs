//! Individual `DispatchTrie` split-node builders (`Text`/`Op`, `FactZero`, `SemanticEdge`, `FactCmpSpan`, `NotIn`).

pub(super) mod drain;
pub(super) mod field;
pub(super) mod regex_and_child;
pub(super) mod root;
pub(super) mod structural;

use self::drain::{ActiveShapeIr, AtomBitLookup, active_shape_ir, consume_atom, find_atom_bit};
use super::super::constants::{
    USED_BINDING_ACCESS, USED_BINDING_KIND, USED_BINDING_STATE, USED_BINDING_TARGET,
    USED_FACT_CMP_SPAN, USED_NOT_IN_STATIC_NAME, USED_NOT_IN_STRING_DECODED, USED_NOT_IN_TEXT,
    USED_OP, USED_QUALIFIED_NAME, USED_STATIC_NAME, USED_TEXT,
};
use super::super::types::{
    BuildCtx, Entry, FactSpanCmpKey, KindBucket, RootFactSpanCmp, SplitKind, TextSet,
    TrieBuildState, TrieChoice, TrieMask, WordSlice,
};
use super::dag_ir::DagAtom;
use super::trie_select;
use crate::direct_match::concepts::vm_ir::schema::{CompiledFactConst, TRIE_EMPTY, TrieId};
use crate::direct_match::concepts::vm_ir::trie::{
    ClauseSet, KindLut, SplitKey, TextTrie, TrieNode,
};
use crate::direct_match::schema::internal::CompiledShape;
use rustc_hash::FxHashMap;
use ryo_language::walk::concepts::syntax_stream::schema::{
    BindingAccess, BindingState, ParsedEnum,
};
use ryo_language::walk::concepts::syntax_tree::schema::SemanticEdge;
use ryo_language::{Flag, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::Comparison;

/// Parameters specifying a zero-valued fact split node.
#[derive(Clone, Copy)]
pub(super) struct FactZeroSpec {
    /// Syntax property tested for equality with zero.
    pub(super) property: SyntaxProperty,
    /// `used_mask` bit marking this split as consumed.
    pub(super) used_bit: TrieMask,
}

/// Returns the `used_mask` bit for `kind`.
const fn split_used_bit(kind: SplitKind) -> TrieMask {
    match kind {
        SplitKind::Text => TrieMask(USED_TEXT),
        SplitKind::Op => TrieMask(USED_OP),
        SplitKind::StaticName => TrieMask(USED_STATIC_NAME),
        SplitKind::QualifiedName => TrieMask(USED_QUALIFIED_NAME),
        SplitKind::BindingState => TrieMask(USED_BINDING_STATE),
        SplitKind::BindingAccess => TrieMask(USED_BINDING_ACCESS),
        SplitKind::BindingKind => TrieMask(USED_BINDING_KIND),
        SplitKind::BindingTarget => TrieMask(USED_BINDING_TARGET),
    }
}

/// Map a fact-backed `SplitKind` to its `SyntaxProperty` (`StaticName` default for Text/Op).
const fn split_kind_fact_prop(kind: SplitKind) -> SyntaxProperty {
    match kind {
        SplitKind::StaticName | SplitKind::Text | SplitKind::Op => SyntaxProperty::StaticName,
        SplitKind::QualifiedName => SyntaxProperty::QualifiedName,
        SplitKind::BindingState => SyntaxProperty::BindingState,
        SplitKind::BindingAccess => SyntaxProperty::BindingAccess,
        SplitKind::BindingKind => SyntaxProperty::BindingKind,
        SplitKind::BindingTarget => SyntaxProperty::BindingTarget,
    }
}

/// Extracted exact word slice paired with an optional `DagAtom` bit to consume.
enum ExactTextPick<'a> {
    /// Entry has no exact constraint for this split dimension.
    Absent,
    /// Entry matched a `DagAtom` at `bit` (clears bit on descent).
    Atom {
        /// Atom bit ordinal inside `ShapeIr::atoms`.
        bit: usize,
        /// Accepted exact byte words.
        words: WordSlice<'a>,
    },
    /// Passthrough / ascended-parent filter match (no `DagAtom` bit).
    Raw(WordSlice<'a>),
}

/// Extract an exact byte-set constraint for `kind` from `entry` (consuming `DagAtom` on `Ir`).
fn extract_entry_exact_set<'a>(kind: SplitKind, entry: &Entry<'a>) -> ExactTextPick<'a> {
    match active_shape_ir(entry) {
        ActiveShapeIr::Ir(shape_ir) => {
            let match_atom = |atom: &DagAtom| -> Flag {
                let matched = match kind {
                    SplitKind::Text => matches!(atom, DagAtom::SourceExact(_)),
                    SplitKind::Op => matches!(atom, DagAtom::OpExact(_)),
                    SplitKind::StaticName
                    | SplitKind::QualifiedName
                    | SplitKind::BindingState
                    | SplitKind::BindingAccess
                    | SplitKind::BindingKind
                    | SplitKind::BindingTarget => matches!(
                        atom,
                        DagAtom::FactExact { property, .. } if *property == split_kind_fact_prop(kind)
                    ),
                };
                if matched { Flag::Raised } else { Flag::Lowered }
            };
            let AtomBitLookup::Bit(bit) = find_atom_bit(shape_ir, entry.atoms_rem, match_atom)
            else {
                return ExactTextPick::Absent;
            };
            match shape_ir.atoms.get(bit) {
                Some(
                    DagAtom::SourceExact(words)
                    | DagAtom::OpExact(words)
                    | DagAtom::FactExact { words, .. },
                ) => ExactTextPick::Atom {
                    bit,
                    words: WordSlice(words.as_ref()),
                },
                _ => ExactTextPick::Absent,
            }
        }
        ActiveShapeIr::Raw(shape) => {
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
                TextSet::Set(words) => ExactTextPick::Raw(words),
                TextSet::Absent => ExactTextPick::Absent,
            }
        }
    }
}

/// Wraps a compiled `TextTrie` in the `SplitKey` variant for `kind`.
fn wrap_split_key(kind: SplitKind, trie: TextTrie) -> SplitKey {
    match kind {
        SplitKind::Text | SplitKind::BindingState | SplitKind::BindingAccess => {
            SplitKey::Text(trie)
        }
        SplitKind::Op => SplitKey::Op(trie),
        SplitKind::StaticName => SplitKey::StaticName(trie),
        SplitKind::QualifiedName => SplitKey::QualifiedName(trie),
        SplitKind::BindingKind => SplitKey::BindingKind(trie),
        SplitKind::BindingTarget => SplitKey::BindingTarget(trie),
    }
}

/// Lowers `BindingState` text entries into a dense 4-slot dispatch table.
pub(super) fn build_binding_state_key(entries: Vec<(Box<[u8]>, TrieId)>) -> SplitKey {
    let mut table = [TRIE_EMPTY; BindingState::COUNT];
    for (word, id) in entries {
        let ParsedEnum::Matched(state) = BindingState::from_bytes(word.as_ref()) else {
            continue;
        };
        if let Some(slot) = table.get_mut(state.dense_index()) {
            *slot = id;
        }
    }
    SplitKey::BindingState(Box::new(table))
}

/// Lowers `BindingAccess` text entries into a dense 5-slot dispatch table.
pub(super) fn build_binding_access_key(entries: Vec<(Box<[u8]>, TrieId)>) -> SplitKey {
    let mut table = [TRIE_EMPTY; BindingAccess::COUNT];
    for (word, id) in entries {
        let ParsedEnum::Matched(access) = BindingAccess::from_bytes(word.as_ref()) else {
            continue;
        };
        if let Some(slot) = table.get_mut(access.dense_index()) {
            *slot = id;
        }
    }
    SplitKey::BindingAccess(Box::new(table))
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

/// Appends `entry` to every valid bucket in `by_kind` listed in the narrow `kinds` slice.
pub(super) fn push_entry_for_kinds<'a>(
    by_kind: &mut [Vec<Entry<'a>>],
    kinds: &[KindBits],
    entry: Entry<'a>,
) {
    for &kind in kinds {
        if let Some(bucket) = by_kind.get_mut(usize::from(u16::from(kind))) {
            bucket.push(entry);
        }
    }
}

/// Compiled `KindLut` paired with any excess entries spilled beyond `u16::MAX` buckets.
pub(super) struct CompiledKindLut<'a> {
    /// Compiled kind lookup table.
    pub(super) lut: KindLut,
    /// Overflow entries that could not fit in the `u16`-indexed table.
    pub(super) overflow: Vec<Entry<'a>>,
}

/// Compiles up to `u16::MAX` kind buckets into a `KindLut`, returning excess entries as overflow.
pub(super) fn compile_kind_lut<'a>(
    state: &mut TrieBuildState,
    mut buckets: Vec<KindBucket<'a>>,
    sub_ctx: BuildCtx<'_>,
) -> CompiledKindLut<'a> {
    let limit = usize::from(u16::MAX);
    let overflow = if buckets.len() > limit {
        buckets
            .drain(limit..)
            .flat_map(|bucket| bucket.entries)
            .collect()
    } else {
        Vec::new()
    };
    let mut branch_cids = Vec::with_capacity(buckets.len());
    for bucket in &buckets {
        for entry in &bucket.entries {
            branch_cids.push(entry.cid.0);
        }
    }
    let pairs: Vec<(u16, TrieId)> = buckets
        .into_iter()
        .map(|bucket| (bucket.key.0, state.build_node(&bucket.entries, sub_ctx)))
        .collect();
    CompiledKindLut {
        lut: KindLut::from_pairs(pairs, ClauseSet::from(branch_cids)),
        overflow,
    }
}

/// Attempts to build a text, op, or exact-fact `TextTrie` split for `kind`.
pub(super) fn build_text_split<'a>(
    state: &mut TrieBuildState,
    entries: &[Entry<'a>],
    ctx: BuildCtx<'_>,
    kind: SplitKind,
) -> TrieChoice {
    let used_bit = split_used_bit(kind);
    if (ctx.used_mask.0 & used_bit.0) != 0
        || !entries
            .iter()
            .any(|entry| !matches!(extract_entry_exact_set(kind, entry), ExactTextPick::Absent))
    {
        return TrieChoice::Unbuilt;
    }
    let mut by_key: FxHashMap<&'a [u8], Vec<Entry<'a>>> = FxHashMap::default();
    let mut wildcard = Vec::with_capacity(entries.len());
    let mut branch_cids = Vec::with_capacity(entries.len());
    for &entry in entries {
        match extract_entry_exact_set(kind, &entry) {
            ExactTextPick::Atom { bit, words } => {
                branch_cids.push(entry.cid.0);
                let mut next = consume_atom(entry, bit);
                next.text_or_op = Flag::Raised;
                for word in words.0 {
                    by_key.entry(word.as_ref()).or_default().push(next);
                }
            }
            ExactTextPick::Raw(words) => {
                branch_cids.push(entry.cid.0);
                let next = Entry {
                    text_or_op: Flag::Raised,
                    ..entry
                };
                for word in words.0 {
                    by_key.entry(word.as_ref()).or_default().push(next);
                }
            }
            ExactTextPick::Absent => wildcard.push(entry),
        }
    }
    let next_mask = TrieMask(ctx.used_mask.0 | used_bit.0);
    let next_ctx = BuildCtx {
        used_mask: next_mask,
        root_used_mask: if ctx.depth.0 == 0 {
            next_mask
        } else {
            ctx.root_used_mask
        },
        ..ctx
    };
    let entries_vec: Vec<_> = by_key
        .into_iter()
        .map(|(word, sub)| (Box::<[u8]>::from(word), state.build_node(&sub, next_ctx)))
        .collect();
    let wild_id = state.build_node(&wildcard, next_ctx);
    let key = build_text_split_key(kind, ctx.binding_target_source, entries_vec, branch_cids);
    TrieChoice::Built(state.alloc(
        TrieNode::Split {
            key,
            wildcard: wild_id,
        },
        trie_select::live_set(entries),
    ))
}

/// Assemble the typed `SplitKey` for a compiled text/fact split.
fn build_text_split_key(
    kind: SplitKind,
    binding_target_source: ryo_relations::description::types::BindingTargetSource,
    entries_vec: Vec<(Box<[u8]>, TrieId)>,
    branch_cids: Vec<u16>,
) -> SplitKey {
    match kind {
        SplitKind::BindingState => build_binding_state_key(entries_vec),
        SplitKind::BindingAccess => build_binding_access_key(entries_vec),
        SplitKind::BindingTarget => {
            let trie = TextTrie::from_entries(entries_vec, ClauseSet::from(branch_cids));
            match binding_target_source {
                ryo_relations::description::types::BindingTargetSource::Verbatim => {
                    SplitKey::BindingTargetText(trie)
                }
                ryo_relations::description::types::BindingTargetSource::MayBeSynthetic => {
                    SplitKey::BindingTarget(trie)
                }
            }
        }
        SplitKind::Text
        | SplitKind::Op
        | SplitKind::StaticName
        | SplitKind::QualifiedName
        | SplitKind::BindingKind => wrap_split_key(
            kind,
            TextTrie::from_entries(entries_vec, ClauseSet::from(branch_cids)),
        ),
    }
}

/// Outcome of checking whether `entry` carries a `FactZero(property)` test.
enum FactZeroPick {
    /// Entry has no zero-check on this property.
    Absent,
    /// Entry carries `DagAtom::FactZero(property)` at `bit`.
    Atom(usize),
    /// Passthrough / ascended-parent filter match.
    Raw,
}

/// Inspect `entry` for a `FactZero(property)` constraint.
fn extract_entry_fact_zero(entry: &Entry<'_>, property: SyntaxProperty) -> FactZeroPick {
    match active_shape_ir(entry) {
        ActiveShapeIr::Ir(shape_ir) => {
            match find_atom_bit(shape_ir, entry.atoms_rem, |atom| {
                if matches!(atom, DagAtom::FactZero(prop) if *prop == property) {
                    Flag::Raised
                } else {
                    Flag::Lowered
                }
            }) {
                AtomBitLookup::Bit(bit) => FactZeroPick::Atom(bit),
                AtomBitLookup::Absent => FactZeroPick::Absent,
            }
        }
        ActiveShapeIr::Raw(shape) => {
            if trie_select::has_fact_zero(shape, property) == Flag::Raised {
                FactZeroPick::Raw
            } else {
                FactZeroPick::Absent
            }
        }
    }
}

/// Attempts to build a binary `FactZero` split for `spec`.
pub(super) fn build_fact_zero_split(
    state: &mut TrieBuildState,
    entries: &[Entry<'_>],
    ctx: BuildCtx<'_>,
    spec: FactZeroSpec,
) -> TrieChoice {
    if (ctx.used_mask.0 & spec.used_bit.0) != 0
        || !entries.iter().any(|entry| {
            !matches!(
                extract_entry_fact_zero(entry, spec.property),
                FactZeroPick::Absent
            )
        })
    {
        return TrieChoice::Unbuilt;
    }
    let mut matched = Vec::with_capacity(entries.len());
    let mut wildcard = Vec::with_capacity(entries.len());
    for &entry in entries {
        match extract_entry_fact_zero(&entry, spec.property) {
            FactZeroPick::Atom(bit) => matched.push(consume_atom(entry, bit)),
            FactZeroPick::Raw => matched.push(entry),
            FactZeroPick::Absent => wildcard.push(entry),
        }
    }
    let next_mask = TrieMask(ctx.used_mask.0 | spec.used_bit.0);
    let next_ctx = BuildCtx {
        used_mask: next_mask,
        root_used_mask: if ctx.depth.0 == 0 {
            next_mask
        } else {
            ctx.root_used_mask
        },
        ..ctx
    };
    let next = state.build_node(&matched, next_ctx);
    let wild_id = state.build_node(&wildcard, next_ctx);
    TrieChoice::Built(state.alloc(
        TrieNode::Split {
            key: SplitKey::FactZero {
                property: spec.property,
                next,
            },
            wildcard: wild_id,
        },
        trie_select::live_set(entries),
    ))
}

/// Test whether `entry` requires a positive `SemanticEdge::Shadowed`.
fn entry_has_semantic_edge(entry: &Entry<'_>, edge: SemanticEdge) -> Flag {
    match active_shape_ir(entry) {
        ActiveShapeIr::Ir(shape_ir) if edge == SemanticEdge::Shadowed => {
            shape_ir.hints.has_shadowed
        }
        ActiveShapeIr::Ir(shape_ir) => {
            trie_select::has_positive_semantic_edge(&shape_ir.vm_shape, edge)
        }
        ActiveShapeIr::Raw(shape) => trie_select::has_positive_semantic_edge(shape, edge),
    }
}

/// Attempts to build a binary `HasSemanticEdge` split for `edge`.
pub(super) fn build_has_semantic_edge_split(
    state: &mut TrieBuildState,
    entries: &[Entry<'_>],
    ctx: BuildCtx<'_>,
    edge: SemanticEdge,
    used_bit: TrieMask,
) -> TrieChoice {
    if (ctx.used_mask.0 & used_bit.0) != 0
        || !entries
            .iter()
            .any(|entry| entry_has_semantic_edge(entry, edge) == Flag::Raised)
    {
        return TrieChoice::Unbuilt;
    }
    let mut matched = Vec::with_capacity(entries.len());
    let mut wildcard = Vec::with_capacity(entries.len());
    for &entry in entries {
        if entry_has_semantic_edge(&entry, edge) == Flag::Raised {
            matched.push(entry);
        } else {
            wildcard.push(entry);
        }
    }
    let next_mask = TrieMask(ctx.used_mask.0 | used_bit.0);
    let next_ctx = BuildCtx {
        used_mask: next_mask,
        root_used_mask: if ctx.depth.0 == 0 {
            next_mask
        } else {
            ctx.root_used_mask
        },
        ..ctx
    };
    let next = state.build_node(&matched, next_ctx);
    let wild_id = state.build_node(&wildcard, next_ctx);
    TrieChoice::Built(state.alloc(
        TrieNode::Split {
            key: SplitKey::HasSemanticEdge { edge, next },
            wildcard: wild_id,
        },
        trie_select::live_set(entries),
    ))
}

/// Attempts to build a root-depth `FactCmpSpan` split on the most common broadened span key.
pub(super) fn build_fact_cmp_span_split(
    state: &mut TrieBuildState,
    entries: &[Entry<'_>],
    ctx: BuildCtx<'_>,
) -> TrieChoice {
    if ctx.depth.0 != 0 || (ctx.used_mask.0 & USED_FACT_CMP_SPAN) != 0 {
        return TrieChoice::Unbuilt;
    }
    let mut counts: FxHashMap<FactSpanCmpKey, usize> = FxHashMap::default();
    for entry in entries {
        if let RootFactSpanCmp::Found(key) = entry.root_fact_cmp_span {
            *counts.entry(broaden_span_cmp(key)).or_insert(0) += 1;
        }
    }
    let Some((best_key, _)) = counts.into_iter().max_by_key(|&(_, count)| count) else {
        return TrieChoice::Unbuilt;
    };
    let mut matched = Vec::with_capacity(entries.len());
    let mut wildcard = Vec::with_capacity(entries.len());
    for &entry in entries {
        if let RootFactSpanCmp::Found(key) = entry.root_fact_cmp_span
            && broaden_span_cmp(key) == best_key
        {
            matched.push(entry);
        } else {
            wildcard.push(entry);
        }
    }
    let next_mask = TrieMask(ctx.used_mask.0 | USED_FACT_CMP_SPAN);
    let next_ctx = BuildCtx {
        used_mask: next_mask,
        root_used_mask: next_mask,
        ..ctx
    };
    let next = state.build_node(&matched, next_ctx);
    let wild_id = state.build_node(&wildcard, next_ctx);
    TrieChoice::Built(state.alloc(
        TrieNode::Split {
            key: SplitKey::FactCmpSpan {
                property: best_key.property,
                op: best_key.op,
                bound: best_key.bound,
                next,
            },
            wildcard: wild_id,
        },
        trie_select::live_set(entries),
    ))
}

/// Negated-set split dimension supported by `build_not_in_split`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum NotInSplitKind {
    /// Negated exact source-text set (`exclude_source_one_of`).
    Text,
    /// Negated exact `StaticName` fact set (`not in` / `!=`).
    StaticName,
    /// Negated exact `StringDecoded` fact set (`not in` / `!=`).
    StringDecoded,
}

/// Extract the union of all excluded byte words for `prop` (`not in` / `!=`) on a raw shape.
fn extract_not_in_fact_raw(shape: &CompiledShape, prop: SyntaxProperty) -> Vec<&[u8]> {
    let mut words: Vec<&[u8]> = Vec::new();
    for test in &shape.fact_tests {
        if test.property != prop {
            continue;
        }
        match (test.operator, &test.expected) {
            (Comparison::NotIn, CompiledFactConst::ByteSet(set)) if !set.is_empty() => {
                words.extend(set.iter().map(Box::as_ref));
            }
            (Comparison::Unequal, CompiledFactConst::Bytes(word)) => {
                words.push(word.as_ref());
            }
            _ => {}
        }
    }
    words.sort_unstable();
    words.dedup();
    words
}

/// Extract canonical excluded byte words + optional `DagAtom` bit from `entry`.
enum NotInPick<'a> {
    /// Entry has no `NotIn` constraint for `kind`.
    Absent,
    /// Entry matched `DagAtom` at `bit`.
    Atom {
        /// Atom bit ordinal.
        bit: usize,
        /// Sorted excluded byte slices.
        words: Vec<&'a [u8]>,
    },
    /// Passthrough / ascended-parent filter match.
    Raw(Vec<&'a [u8]>),
}

/// Extract `NotInPick` for `kind` from `entry`.
fn extract_entry_not_in<'a>(entry: &Entry<'a>, kind: NotInSplitKind) -> NotInPick<'a> {
    match active_shape_ir(entry) {
        ActiveShapeIr::Ir(shape_ir) => {
            let pred = |atom: &DagAtom| -> Flag {
                let hit = match kind {
                    NotInSplitKind::Text => matches!(atom, DagAtom::SourceNotIn(_)),
                    NotInSplitKind::StaticName => matches!(
                        atom,
                        DagAtom::FactNotIn {
                            property: SyntaxProperty::StaticName,
                            ..
                        }
                    ),
                    NotInSplitKind::StringDecoded => matches!(
                        atom,
                        DagAtom::FactNotIn {
                            property: SyntaxProperty::StringDecoded,
                            ..
                        }
                    ),
                };
                if hit { Flag::Raised } else { Flag::Lowered }
            };
            let AtomBitLookup::Bit(bit) = find_atom_bit(shape_ir, entry.atoms_rem, pred) else {
                return NotInPick::Absent;
            };
            match shape_ir.atoms.get(bit) {
                Some(
                    DagAtom::SourceNotIn(words)
                    | DagAtom::FactNotIn {
                        excluded: words, ..
                    },
                ) => NotInPick::Atom {
                    bit,
                    words: words.iter().map(Box::as_ref).collect(),
                },
                _ => NotInPick::Absent,
            }
        }
        ActiveShapeIr::Raw(shape) => {
            let words = match kind {
                NotInSplitKind::Text => {
                    let mut out: Vec<&[u8]> = shape
                        .exclude_source_one_of
                        .iter()
                        .map(Box::as_ref)
                        .collect();
                    out.sort_unstable();
                    out.dedup();
                    out
                }
                NotInSplitKind::StaticName => {
                    extract_not_in_fact_raw(shape, SyntaxProperty::StaticName)
                }
                NotInSplitKind::StringDecoded => {
                    extract_not_in_fact_raw(shape, SyntaxProperty::StringDecoded)
                }
            };
            if words.is_empty() {
                NotInPick::Absent
            } else {
                NotInPick::Raw(words)
            }
        }
    }
}

/// Build a `TextTrie` used solely for set-membership exclusion checks (values are dummy `TrieId(0)`).
fn build_excluded_text_trie(words: &[&[u8]]) -> TextTrie {
    let entries: Vec<(Box<[u8]>, TrieId)> = words
        .iter()
        .map(|&word| (Box::<[u8]>::from(word), TrieId(0)))
        .collect();
    TextTrie::from_entries(entries, ClauseSet::empty())
}

/// Attempts to build a binary `NotInText`, `NotInStaticName`, or `NotInStringDecoded` split.
pub(super) fn build_not_in_split(
    state: &mut TrieBuildState,
    entries: &[Entry<'_>],
    ctx: BuildCtx<'_>,
    kind: NotInSplitKind,
) -> TrieChoice {
    let used_bit = match kind {
        NotInSplitKind::Text => USED_NOT_IN_TEXT,
        NotInSplitKind::StaticName => USED_NOT_IN_STATIC_NAME,
        NotInSplitKind::StringDecoded => USED_NOT_IN_STRING_DECODED,
    };
    if (ctx.used_mask.0 & used_bit) != 0 {
        return TrieChoice::Unbuilt;
    }
    let mut counts: FxHashMap<Vec<&[u8]>, usize> = FxHashMap::default();
    for entry in entries {
        match extract_entry_not_in(entry, kind) {
            NotInPick::Atom { words, .. } | NotInPick::Raw(words) => {
                *counts.entry(words).or_insert(0) += 1;
            }
            NotInPick::Absent => {}
        }
    }
    let Some((best_words, _)) =
        counts
            .into_iter()
            .max_by(|(lhs_words, lhs_cnt), (rhs_words, rhs_cnt)| {
                lhs_cnt.cmp(rhs_cnt).then_with(|| rhs_words.cmp(lhs_words))
            })
    else {
        return TrieChoice::Unbuilt;
    };
    let mut matched = Vec::with_capacity(entries.len());
    let mut wildcard = Vec::with_capacity(entries.len());
    for &entry in entries {
        match extract_entry_not_in(&entry, kind) {
            NotInPick::Atom { bit, words } if words == best_words => {
                matched.push(consume_atom(entry, bit));
            }
            NotInPick::Raw(words) if words == best_words => matched.push(entry),
            NotInPick::Atom { .. } | NotInPick::Raw(_) | NotInPick::Absent => wildcard.push(entry),
        }
    }
    let next_mask = TrieMask(ctx.used_mask.0 | used_bit);
    let next_ctx = BuildCtx {
        used_mask: next_mask,
        root_used_mask: if ctx.depth.0 == 0 {
            next_mask
        } else {
            ctx.root_used_mask
        },
        ..ctx
    };
    let excluded = build_excluded_text_trie(&best_words);
    let next = state.build_node(&matched, next_ctx);
    let wild_id = state.build_node(&wildcard, next_ctx);
    let key = match kind {
        NotInSplitKind::Text => SplitKey::NotInText { excluded, next },
        NotInSplitKind::StaticName => SplitKey::NotInStaticName { excluded, next },
        NotInSplitKind::StringDecoded => SplitKey::NotInStringDecoded { excluded, next },
    };
    TrieChoice::Built(state.alloc(
        TrieNode::Split {
            key,
            wildcard: wild_id,
        },
        trie_select::live_set(entries),
    ))
}
