//! Individual `DispatchTrie` split-node builders (`Text`/`Op`, `FactZero`, `SemanticEdge`, `FactCmpSpan`).

pub(super) mod field;
pub(super) mod root;
pub(super) mod structural;

use super::super::constants::{
    PROVEN_BINDING_ACCESS, PROVEN_BINDING_KIND, PROVEN_BINDING_STATE, PROVEN_BINDING_TARGET,
    PROVEN_QUALIFIED_NAME, PROVEN_STATIC_NAME, USED_BINDING_ACCESS, USED_BINDING_KIND,
    USED_BINDING_STATE, USED_BINDING_TARGET, USED_FACT_CMP_SPAN, USED_NOT_IN_STATIC_NAME,
    USED_NOT_IN_STRING_DECODED, USED_NOT_IN_TEXT, USED_OP, USED_QUALIFIED_NAME, USED_STATIC_NAME,
    USED_TEXT,
};
use super::super::types::local::DagStepKind;
use super::super::types::{
    ActiveFieldEdge, BuildCtx, DagPathNode, Entry, FactSpanCmpKey, KindBucket, PendingChildSplit,
    ProvenFacts, RootFactSpanCmp, SplitKind, TextSet, TrieBuildState, TrieChoice, TrieMask,
};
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
    /// `proven_facts` bit set when split at root depth.
    pub(super) proven_bit: ProvenFacts,
    /// Pending child split kind discharged when split at depth 1.
    pub(super) pending: PendingChildSplit,
}

/// Returns the `proven_facts` bit associated with a text/fact split kind.
const fn split_proven_fact_bit(kind: SplitKind) -> ProvenFacts {
    match kind {
        SplitKind::StaticName => ProvenFacts(PROVEN_STATIC_NAME),
        SplitKind::QualifiedName => ProvenFacts(PROVEN_QUALIFIED_NAME),
        SplitKind::BindingState => ProvenFacts(PROVEN_BINDING_STATE),
        SplitKind::BindingAccess => ProvenFacts(PROVEN_BINDING_ACCESS),
        SplitKind::BindingKind => ProvenFacts(PROVEN_BINDING_KIND),
        SplitKind::BindingTarget => ProvenFacts(PROVEN_BINDING_TARGET),
        SplitKind::Text | SplitKind::Op => ProvenFacts(0),
    }
}

/// Maps a `SplitKind` to its corresponding `PendingChildSplit` provenance tag.
const fn split_kind_to_pending(kind: SplitKind) -> PendingChildSplit {
    match kind {
        SplitKind::Text => PendingChildSplit::Text,
        SplitKind::Op => PendingChildSplit::Op,
        SplitKind::StaticName => PendingChildSplit::StaticName,
        SplitKind::QualifiedName => PendingChildSplit::QualifiedName,
        SplitKind::BindingState => PendingChildSplit::BindingState,
        SplitKind::BindingAccess => PendingChildSplit::BindingAccess,
        SplitKind::BindingKind => PendingChildSplit::BindingKind,
        SplitKind::BindingTarget => PendingChildSplit::BindingTarget,
    }
}

/// Reports whether `kind` discharges the pending child single-test `pending`.
const fn split_matches_pending(kind: SplitKind, pending: PendingChildSplit) -> Flag {
    let matched = matches!(
        (kind, pending),
        (SplitKind::Text, PendingChildSplit::Text)
            | (SplitKind::Op, PendingChildSplit::Op)
            | (SplitKind::StaticName, PendingChildSplit::StaticName)
            | (SplitKind::QualifiedName, PendingChildSplit::QualifiedName)
            | (SplitKind::BindingState, PendingChildSplit::BindingState)
            | (SplitKind::BindingAccess, PendingChildSplit::BindingAccess)
            | (SplitKind::BindingKind, PendingChildSplit::BindingKind)
            | (SplitKind::BindingTarget, PendingChildSplit::BindingTarget)
    );
    if matched { Flag::Raised } else { Flag::Lowered }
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

/// Extracts the exact byte-set constraint corresponding to `kind` from `shape`.
fn extract_split_set(kind: SplitKind, shape: &CompiledShape) -> TextSet<'_> {
    match kind {
        SplitKind::Text => trie_select::exact_source_set(shape),
        SplitKind::Op => trie_select::exact_op_set(shape),
        SplitKind::StaticName => trie_select::exact_static_name_set(shape),
        SplitKind::QualifiedName => trie_select::exact_qualified_name_set(shape),
        SplitKind::BindingState => trie_select::exact_binding_state_set(shape),
        SplitKind::BindingAccess => trie_select::exact_binding_access_set(shape),
        SplitKind::BindingKind => trie_select::exact_binding_kind_set(shape),
        SplitKind::BindingTarget => trie_select::exact_binding_target_set(shape),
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
fn build_binding_state_key(entries: Vec<(Box<[u8]>, TrieId)>) -> SplitKey {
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
fn build_binding_access_key(entries: Vec<(Box<[u8]>, TrieId)>) -> SplitKey {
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
            .any(|entry| matches!(extract_split_set(kind, entry.shape), TextSet::Set(_)))
    {
        return TrieChoice::Unbuilt;
    }
    let mut by_key: FxHashMap<&'a [u8], Vec<Entry<'a>>> = FxHashMap::default();
    let mut wildcard = Vec::with_capacity(entries.len());
    let mut branch_cids = Vec::with_capacity(entries.len());
    let fact_bit = split_proven_fact_bit(kind);
    for &entry in entries {
        if let TextSet::Set(words) = extract_split_set(kind, entry.shape) {
            branch_cids.push(entry.cid.0);
            let mut proven_facts = entry.proven_facts;
            let mut proven_edges = entry.proven_edges;
            let mut active_field = entry.active_field;
            let node_only_root =
                trie_select::is_node_only_target(entry.root, ctx.node_kinds) == Flag::Raised;
            if ctx.depth.0 == 0 && node_only_root {
                proven_facts.0 |= fact_bit.0;
            } else if ctx.depth.0 == 1
                && node_only_root
                && let ActiveFieldEdge::Pending { edge_idx, split } = entry.active_field
                && split_matches_pending(kind, split) == Flag::Raised
            {
                proven_edges.0 |= 1_u64 << edge_idx.0;
                active_field = ActiveFieldEdge::None;
            } else {
                // Nested splits beyond depth 1, mixed-domain roots, or non-matching pending splits leave provenance intact.
            }
            let path_head = state.push_path(DagPathNode {
                parent: entry.path_head,
                trail_idx: entry.cur_trail_idx,
                src_trail_idx: entry.cur_trail_idx,
                kind: DagStepKind::LocalSplit {
                    shape_edge_id: entry.cur_edge_id,
                    split: split_kind_to_pending(kind),
                },
            });
            let next = Entry {
                text_or_op: Flag::Raised,
                proven_facts,
                proven_edges,
                active_field,
                path_head,
                ..entry
            };
            words
                .0
                .iter()
                .for_each(|word| by_key.entry(word.as_ref()).or_default().push(next));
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

/// Attempts to build a binary `FactZero` split for `spec`.
pub(super) fn build_fact_zero_split(
    state: &mut TrieBuildState,
    entries: &[Entry<'_>],
    ctx: BuildCtx<'_>,
    spec: FactZeroSpec,
) -> TrieChoice {
    if (ctx.used_mask.0 & spec.used_bit.0) != 0
        || !entries
            .iter()
            .any(|entry| trie_select::has_fact_zero(entry.shape, spec.property) == Flag::Raised)
    {
        return TrieChoice::Unbuilt;
    }
    let mut matched = Vec::with_capacity(entries.len());
    let mut wildcard = Vec::with_capacity(entries.len());
    for &entry in entries {
        if trie_select::has_fact_zero(entry.shape, spec.property) == Flag::Raised {
            let mut proven_facts = entry.proven_facts;
            let mut proven_edges = entry.proven_edges;
            let mut active_field = entry.active_field;
            let node_only_root =
                trie_select::is_node_only_target(entry.root, ctx.node_kinds) == Flag::Raised;
            if ctx.depth.0 == 0 && node_only_root {
                proven_facts.0 |= spec.proven_bit.0;
            } else if ctx.depth.0 == 1
                && node_only_root
                && let ActiveFieldEdge::Pending {
                    edge_idx,
                    split: pend,
                } = entry.active_field
                && pend == spec.pending
            {
                proven_edges.0 |= 1_u64 << edge_idx.0;
                active_field = ActiveFieldEdge::None;
            } else {
                // Depth > 1, mixed-domain roots, or non-matching pending split does not discharge provenance.
            }
            let path_head = state.push_path(DagPathNode {
                parent: entry.path_head,
                trail_idx: entry.cur_trail_idx,
                src_trail_idx: entry.cur_trail_idx,
                kind: DagStepKind::LocalSplit {
                    shape_edge_id: entry.cur_edge_id,
                    split: spec.pending,
                },
            });
            matched.push(Entry {
                proven_facts,
                proven_edges,
                active_field,
                path_head,
                ..entry
            });
        } else {
            wildcard.push(entry);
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
            .any(|entry| trie_select::has_positive_semantic_edge(entry.shape, edge) == Flag::Raised)
    {
        return TrieChoice::Unbuilt;
    }
    let mut matched = Vec::with_capacity(entries.len());
    let mut wildcard = Vec::with_capacity(entries.len());
    for &entry in entries {
        if trie_select::has_positive_semantic_edge(entry.shape, edge) == Flag::Raised {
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

/// Extract the union of all excluded byte words for `prop` (`not in` / `!=`) on `shape`.
fn extract_not_in_fact(shape: &CompiledShape, prop: SyntaxProperty) -> Vec<&[u8]> {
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

/// Extract a canonical sorted excluded byte-word slice for source `Text` (`not in` / `!=`).
fn extract_not_in_text(shape: &CompiledShape) -> Vec<&[u8]> {
    if shape.exclude_source_one_of.is_empty() {
        return Vec::new();
    }
    let mut words: Vec<&[u8]> = shape
        .exclude_source_one_of
        .iter()
        .map(Box::as_ref)
        .collect();
    words.sort_unstable();
    words.dedup();
    words
}

/// Build a `TextTrie` used solely for set-membership exclusion checks (values are dummy `TrieId(0)`).
fn build_excluded_text_trie(words: &[&[u8]]) -> TextTrie {
    let entries: Vec<(Box<[u8]>, TrieId)> = words
        .iter()
        .map(|&word| (Box::<[u8]>::from(word), TrieId(0)))
        .collect();
    TextTrie::from_entries(entries, ClauseSet::empty())
}

/// Dispatch helper extracting canonical excluded byte slices for `kind`.
fn extract_not_in_words(shape: &CompiledShape, kind: NotInSplitKind) -> Vec<&[u8]> {
    match kind {
        NotInSplitKind::Text => extract_not_in_text(shape),
        NotInSplitKind::StaticName => extract_not_in_fact(shape, SyntaxProperty::StaticName),
        NotInSplitKind::StringDecoded => extract_not_in_fact(shape, SyntaxProperty::StringDecoded),
    }
}

/// Attempts to build a binary `NotInText`, `NotInStaticName`, or `NotInStringDecoded` split.
pub(super) fn build_not_in_split(
    state: &mut TrieBuildState,
    entries: &[Entry<'_>],
    ctx: BuildCtx<'_>,
    kind: NotInSplitKind,
) -> TrieChoice {
    let (used_bit, pending_split) = match kind {
        NotInSplitKind::Text => (USED_NOT_IN_TEXT, PendingChildSplit::NotInText),
        NotInSplitKind::StaticName => (USED_NOT_IN_STATIC_NAME, PendingChildSplit::NotInStaticName),
        NotInSplitKind::StringDecoded => (
            USED_NOT_IN_STRING_DECODED,
            PendingChildSplit::NotInStringDecoded,
        ),
    };
    if (ctx.used_mask.0 & used_bit) != 0 {
        return TrieChoice::Unbuilt;
    }
    let mut counts: FxHashMap<Vec<&[u8]>, usize> = FxHashMap::default();
    for entry in entries {
        let words = extract_not_in_words(entry.shape, kind);
        if !words.is_empty() {
            *counts.entry(words).or_insert(0) += 1;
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
        if extract_not_in_words(entry.shape, kind) == best_words {
            let path_head = state.push_path(DagPathNode {
                parent: entry.path_head,
                trail_idx: entry.cur_trail_idx,
                src_trail_idx: entry.cur_trail_idx,
                kind: DagStepKind::LocalSplit {
                    shape_edge_id: entry.cur_edge_id,
                    split: pending_split,
                },
            });
            matched.push(Entry { path_head, ..entry });
        } else {
            wildcard.push(entry);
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
