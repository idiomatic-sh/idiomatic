//! Fused recursive per-kind `DispatchTrie` builder using unified `KindLut` and `SplitKey` nodes.

use super::gates::shape_first_byte;
use super::{DraftClause, flag, pos_seal};
use crate::direct_match::schema::{
    ClauseFastGate, ClauseId, ClauseSet, CompiledShape, KindLut, OpSpellingFilter, SplitKey,
    TextTrie, TrieId, TrieNode,
};
use rustc_hash::FxHashMap;
use ryo_language::{Count, FieldCode, Flag, KindBits};
use ryo_plan::pattern_plan::types::{EdgePath, MatchElement, Navigation, Seal};

const USED_TAG: u8 = 1 << 0;
const USED_TEXT: u8 = 1 << 1;
const USED_OP: u8 = 1 << 2;
const USED_PARENT: u8 = 1 << 3;
const USED_FIRST_BYTE: u8 = 1 << 4;
const USED_CHILD_KIND: u8 = 1 << 5;
const MAX_FIELD_DEPTH: u8 = 3;
const WILDCARD_KIND_THRESHOLD: usize = 32;

#[derive(Clone, Copy)]
struct Entry<'a> {
    cid: u16,
    root: &'a CompiledShape,
    shape: &'a CompiledShape,
    text_or_op: bool,
}

#[derive(Clone, Copy)]
struct BuildCtx<'a> {
    depth: u8,
    used_mask: u8,
    used_fields: &'a [FieldCode],
    root_used_fields: &'a [FieldCode],
    max_kind: Count,
}

struct TrieBuildState {
    arena: Vec<TrieNode>,
    fully_text_indexed: Vec<bool>,
    non_text_path: Vec<bool>,
}

impl TrieBuildState {
    fn new(n: usize) -> Self {
        Self {
            arena: Vec::with_capacity(256),
            fully_text_indexed: vec![false; n],
            non_text_path: vec![false; n],
        }
    }

    fn alloc(&mut self, node: TrieNode) -> TrieId {
        let id = u32::try_from(self.arena.len()).unwrap_or(u32::MAX - 1);
        self.arena.push(node);
        TrieId(id)
    }

    fn record_leaf(&mut self, entries: &[Entry<'_>]) -> TrieId {
        if entries.is_empty() {
            return TrieId::EMPTY;
        }
        let mut ids = Vec::with_capacity(entries.len());
        for &e in entries {
            let i = usize::from(e.cid);
            ids.push(e.cid);
            if e.text_or_op {
                self.fully_text_indexed[i] = true;
            } else {
                self.non_text_path[i] = true;
            }
        }
        ids.sort_unstable();
        ids.dedup();
        if let [cid] = ids.as_slice() {
            let word = *cid >> 6;
            let bit = 1_u64 << (*cid & 63);
            return self.alloc(TrieNode::SingleLeaf {
                cid: *cid,
                word,
                bit,
                gate: ClauseFastGate::default(),
            });
        }
        self.alloc(TrieNode::Leaf(ClauseSet::from_ids(ids)))
    }
}

pub(super) struct BuiltTries {
    pub(super) arena: Vec<TrieNode>,
    pub(super) kind_tries: Box<[TrieId]>,
    pub(super) any_kind_trie: TrieId,
    pub(super) fully_text_indexed: Box<[Flag]>,
}

pub(super) fn build_all_tries(
    drafts: &[DraftClause],
    by_kind: &[Vec<ClauseId>],
    any_kind: &[ClauseId],
    max_kind: Count,
) -> BuiltTries {
    let n = drafts.len();
    let mut state = TrieBuildState::new(n);
    let make_entries = |ids: &[ClauseId]| -> Vec<Entry<'_>> {
        ids.iter()
            .map(|id| {
                let root = &drafts[id.0].root;
                Entry {
                    cid: u16::try_from(id.0).unwrap_or(u16::MAX),
                    root,
                    shape: root,
                    text_or_op: false,
                }
            })
            .collect()
    };
    let root_ctx = BuildCtx {
        depth: 0,
        used_mask: 0,
        used_fields: &[],
        root_used_fields: &[],
        max_kind,
    };
    let kind_tries: Vec<TrieId> = by_kind
        .iter()
        .map(|bucket| build_node(&make_entries(bucket), root_ctx, &mut state))
        .collect();
    let any_kind_trie = build_node(&make_entries(any_kind), root_ctx, &mut state);
    let fully_text_indexed = (0..n)
        .map(|i| flag(state.fully_text_indexed[i] && !state.non_text_path[i]))
        .collect();
    BuiltTries {
        arena: state.arena,
        kind_tries: kind_tries.into_boxed_slice(),
        any_kind_trie,
        fully_text_indexed,
    }
}

fn live_set(entries: &[Entry<'_>]) -> ClauseSet {
    ClauseSet::from_ids(entries.iter().map(|e| e.cid).collect())
}

fn exact_source_set(shape: &CompiledShape) -> Option<&[Box<[u8]>]> {
    shape
        .source_one_of
        .iter()
        .filter(|set| !set.is_empty() && set.len() <= 16)
        .min_by_key(|set| set.len())
        .map(Box::as_ref)
}

fn exact_op_set(shape: &CompiledShape) -> Option<&[Box<[u8]>]> {
    match &shape.op_spellings {
        OpSpellingFilter::OneOf(set) if !set.is_empty() && set.len() <= 8 => Some(set.as_ref()),
        OpSpellingFilter::Any | OpSpellingFilter::OneOf(_) | OpSpellingFilter::Impossible => None,
    }
}

fn is_narrow_kind_set(target: &CompiledShape, max_kind: Count) -> bool {
    !target.kinds.is_empty()
        && target.kinds.len() < WILDCARD_KIND_THRESHOLD
        && target
            .kinds
            .iter()
            .all(|k| usize::from(u16::from(*k)) < max_kind.0)
}

fn direct_parent_kinds(shape: &CompiledShape, max_kind: Count) -> Option<&[KindBits]> {
    shape.edges.iter().find_map(|e| {
        (pos_seal(e.seal)
            && e.navigation == Navigation::Parent
            && matches!(e.through, EdgePath::Direct)
            && e.target.element == MatchElement::Node
            && is_narrow_kind_set(&e.target, max_kind))
        .then_some(e.target.kinds.as_ref())
    })
}

fn has_absent_field_guard(shape: &CompiledShape, field: FieldCode) -> bool {
    shape.edges.iter().any(|e| {
        matches!(e.seal, Seal::Absent | Seal::Count(Count(0)))
            && e.navigation == Navigation::Field(field)
            && matches!(e.through, EdgePath::Direct)
            && matches!(
                e.target.element,
                MatchElement::Node | MatchElement::Element
            )
            && e.target.kinds.is_empty()
            && e.target.has_no_local_tests()
            && e.target.edges.is_empty()
    })
}

fn find_field_target(shape: &CompiledShape, field: FieldCode) -> Option<&CompiledShape> {
    shape.edges.iter().find_map(|e| {
        (pos_seal(e.seal)
            && e.navigation == Navigation::Field(field)
            && matches!(e.through, EdgePath::Direct)
            && e.target.element == MatchElement::Node)
            .then_some(&e.target)
    })
}

fn pick_best_field(entries: &[Entry<'_>], used_fields: &[FieldCode]) -> Option<FieldCode> {
    let mut counts: FxHashMap<FieldCode, (bool, bool, bool, usize)> = FxHashMap::default();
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
            if pos_seal(e.seal) && e.target.element == MatchElement::Node {
                let has_text =
                    exact_source_set(&e.target).is_some() || exact_op_set(&e.target).is_some();
                let has_tag_or_fb =
                    e.target.tags.len() == 1 || shape_first_byte(&e.target) != [u64::MAX; 2];
                let has_sub = e.target.edges.iter().any(|se| {
                    pos_seal(se.seal)
                        && matches!(se.navigation, Navigation::Field(_))
                        && matches!(se.through, EdgePath::Direct)
                        && se.target.element == MatchElement::Node
                        && (exact_source_set(&se.target).is_some()
                            || exact_op_set(&se.target).is_some())
                });
                seen.push(f);
                let slot = counts.entry(f).or_insert((false, false, false, 0));
                slot.0 |= has_text;
                slot.1 |= has_tag_or_fb;
                slot.2 |= has_sub;
                slot.3 += 1;
            } else if has_absent_field_guard(entry.shape, f) {
                seen.push(f);
                counts.entry(f).or_insert((false, false, false, 0)).3 += 1;
            }
        }
    }
    counts
        .into_iter()
        .max_by(|(fa, sa), (fb, sb)| sa.cmp(sb).then_with(|| u16::from(*fb).cmp(&u16::from(*fa))))
        .map(|(f, _)| f)
}

/// Shared compiler for `Text` and `Op` exact-spelling `SplitKey` nodes.
fn build_text_split<'a>(
    entries: &[Entry<'a>],
    ctx: BuildCtx<'_>,
    used_bit: u8,
    extract: impl Fn(&'a CompiledShape) -> Option<&'a [Box<[u8]>]>,
    wrap: impl FnOnce(TextTrie) -> SplitKey,
    state: &mut TrieBuildState,
) -> Option<TrieId> {
    if (ctx.used_mask & used_bit) != 0 || !entries.iter().any(|e| extract(e.shape).is_some()) {
        return None;
    }
    let mut by_key: FxHashMap<Box<[u8]>, Vec<Entry<'a>>> = FxHashMap::default();
    let mut fallback = Vec::new();
    for &e in entries {
        if let Some(words) = extract(e.shape) {
            let next = Entry {
                text_or_op: true,
                ..e
            };
            for w in words {
                by_key.entry(w.clone()).or_default().push(next);
            }
        } else {
            fallback.push(e);
        }
    }
    let next_ctx = BuildCtx {
        used_mask: ctx.used_mask | used_bit,
        ..ctx
    };
    let map: FxHashMap<Box<[u8]>, TrieId> = by_key
        .into_iter()
        .map(|(w, sub)| (w, build_node(&sub, next_ctx, state)))
        .collect();
    let fb = build_node(&fallback, next_ctx, state);
    Some(state.alloc(TrieNode::Split {
        live: live_set(entries),
        key: wrap(TextTrie::from_map(map)),
        fallback: fb,
    }))
}

/// Shared `KindLut` bucket builder enforcing the `<= 254` slot cap with overflow into `overflow`.
fn compile_kind_lut<'a>(
    buckets: Vec<(u16, Vec<Entry<'a>>)>,
    sub_ctx: BuildCtx<'_>,
    overflow: &mut Vec<Entry<'a>>,
    state: &mut TrieBuildState,
) -> KindLut {
    let mut pairs = Vec::with_capacity(buckets.len());
    for (k, sub) in buckets {
        if pairs.len() < usize::from(u8::MAX) {
            pairs.push((k, build_node(&sub, sub_ctx, state)));
        } else {
            overflow.extend(sub);
        }
    }
    KindLut::from_pairs(pairs)
}

fn build_first_byte_split(
    entries: &[Entry<'_>],
    ctx: BuildCtx<'_>,
    state: &mut TrieBuildState,
) -> Option<TrieId> {
    if (ctx.used_mask & USED_FIRST_BYTE) != 0 {
        return None;
    }
    let mut restricted = Vec::new();
    let mut fallback = Vec::new();
    for &e in entries {
        let fb = shape_first_byte(e.shape);
        if fb[0].count_ones() + fb[1].count_ones() < 64 {
            restricted.push((e, fb));
        } else {
            fallback.push(e);
        }
    }
    if restricted.is_empty() {
        return None;
    }
    let mut lut = [u8::MAX; 128];
    let mut key_to_slot: FxHashMap<Vec<u16>, u8> = FxHashMap::default();
    let mut bucket_entries: Vec<Vec<Entry<'_>>> = Vec::new();
    for b in 0_u8..128 {
        let mut sub = Vec::new();
        let mut key = Vec::new();
        for &(e, fb) in &restricted {
            if (fb[usize::from(b >> 6)] & (1_u64 << (b & 63))) != 0 {
                sub.push(e);
                key.push(e.cid);
            }
        }
        if sub.is_empty() {
            continue;
        }
        key.sort_unstable();
        key.dedup();
        if let Some(&slot) = key_to_slot.get(&key) {
            lut[usize::from(b)] = slot;
        } else if let Ok(slot) = u8::try_from(bucket_entries.len())
            && slot < u8::MAX
        {
            let _ = key_to_slot.insert(key, slot);
            lut[usize::from(b)] = slot;
            bucket_entries.push(sub);
        }
    }
    let next_ctx = BuildCtx {
        used_mask: ctx.used_mask | USED_FIRST_BYTE,
        ..ctx
    };
    let buckets: Vec<TrieId> = bucket_entries
        .into_iter()
        .map(|sub| build_node(&sub, next_ctx, state))
        .collect();
    let fb = build_node(&fallback, next_ctx, state);
    Some(state.alloc(TrieNode::Split {
        live: live_set(entries),
        key: SplitKey::FirstByte {
            lut: Box::new(lut),
            buckets: buckets.into_boxed_slice(),
            non_ascii: TrieId::EMPTY,
        },
        fallback: fb,
    }))
}

fn build_field_split(
    entries: &[Entry<'_>],
    ctx: BuildCtx<'_>,
    state: &mut TrieBuildState,
) -> Option<TrieId> {
    if ctx.depth >= MAX_FIELD_DEPTH {
        return None;
    }
    let field = pick_best_field(entries, ctx.used_fields)?;
    let mut by_kind: Vec<Vec<Entry<'_>>> = vec![Vec::new(); ctx.max_kind.0];
    let (mut any_kind_entries, mut absent_entries, mut fallback) =
        (Vec::new(), Vec::new(), Vec::new());
    for &e in entries {
        if let Some(target) = find_field_target(e.shape, field) {
            let next = Entry {
                shape: target,
                ..e
            };
            if is_narrow_kind_set(target, ctx.max_kind) {
                for &k in &target.kinds {
                    by_kind[usize::from(u16::from(k))].push(next);
                }
            } else {
                any_kind_entries.push(next);
            }
        } else if has_absent_field_guard(e.shape, field) {
            absent_entries.push(e);
        } else {
            fallback.push(e);
        }
    }
    let mut next_root_used = ctx.root_used_fields.to_vec();
    if ctx.depth == 0 {
        next_root_used.push(field);
    }
    let child_ctx = BuildCtx {
        depth: ctx.depth + 1,
        used_mask: 0,
        used_fields: &[],
        root_used_fields: &next_root_used,
        max_kind: ctx.max_kind,
    };
    let buckets: Vec<(u16, Vec<Entry<'_>>)> = by_kind
        .into_iter()
        .enumerate()
        .filter(|(_, sub)| !sub.is_empty())
        .filter_map(|(k, sub)| u16::try_from(k).ok().map(|ku| (ku, sub)))
        .collect();
    let by_kind_lut = compile_kind_lut(buckets, child_ctx, &mut any_kind_entries, state);
    let any_kind = build_node(&any_kind_entries, child_ctx, state);
    let mut next_used = ctx.used_fields.to_vec();
    next_used.push(field);
    let fb_ctx = BuildCtx {
        used_fields: &next_used,
        root_used_fields: if ctx.depth == 0 {
            &next_root_used
        } else {
            ctx.root_used_fields
        },
        ..ctx
    };
    let absent = build_node(&absent_entries, fb_ctx, state);
    let fb = build_node(&fallback, fb_ctx, state);
    if !by_kind_lut.is_empty() || !any_kind.is_empty() || !absent.is_empty() {
        Some(state.alloc(TrieNode::Field {
            live: live_set(entries),
            field,
            by_kind: by_kind_lut,
            any_kind,
            absent,
            fallback: fb,
        }))
    } else {
        Some(fb)
    }
}

fn build_child_kind_split(
    entries: &[Entry<'_>],
    ctx: BuildCtx<'_>,
    state: &mut TrieBuildState,
) -> Option<TrieId> {
    if (ctx.used_mask & USED_CHILD_KIND) != 0 || entries.len() < 3 {
        return None;
    }
    fn best_child_edge(
        shape: &CompiledShape,
        max_kind: Count,
    ) -> Option<&crate::direct_match::schema::CompiledEdge> {
        shape
            .edges
            .iter()
            .filter(|ed| {
                pos_seal(ed.seal)
                    && ed.navigation == Navigation::Child
                    && matches!(ed.through, EdgePath::Direct)
                    && ed.target.element == MatchElement::Node
                    && is_narrow_kind_set(&ed.target, max_kind)
            })
            .min_by_key(|ed| ed.target.kinds.len())
    }
    let eligible = entries
        .iter()
        .filter(|e| best_child_edge(e.shape, ctx.max_kind).is_some())
        .count();
    if eligible < 3 {
        return None;
    }
    let mut by_kind: Vec<Vec<Entry<'_>>> = vec![Vec::new(); ctx.max_kind.0];
    let mut fallback = Vec::new();
    for &e in entries {
        if let Some(ed) = best_child_edge(e.shape, ctx.max_kind) {
            for &k in &ed.target.kinds {
                by_kind[usize::from(u16::from(k))].push(e);
            }
        } else {
            fallback.push(e);
        }
    }
    let next_ctx = BuildCtx {
        used_mask: ctx.used_mask | USED_CHILD_KIND,
        ..ctx
    };
    let buckets: Vec<(u16, Vec<Entry<'_>>)> = by_kind
        .into_iter()
        .enumerate()
        .filter(|(_, sub)| !sub.is_empty())
        .filter_map(|(k, sub)| u16::try_from(k).ok().map(|ku| (ku, sub)))
        .collect();
    let by_kind_lut = compile_kind_lut(buckets, next_ctx, &mut fallback, state);
    let fb = build_node(&fallback, next_ctx, state);
    if by_kind_lut.is_empty() {
        Some(fb)
    } else {
        Some(state.alloc(TrieNode::ChildKind {
            live: live_set(entries),
            by_kind: by_kind_lut,
            fallback: fb,
        }))
    }
}

fn build_node(entries: &[Entry<'_>], ctx: BuildCtx<'_>, state: &mut TrieBuildState) -> TrieId {
    if entries.is_empty() {
        return TrieId::EMPTY;
    }

    // 1. Tag split (u16 already in NodeFacts register).
    if (ctx.used_mask & USED_TAG) == 0 && entries.iter().any(|e| e.shape.tags.len() == 1) {
        let mut by_tag: FxHashMap<u16, Vec<Entry<'_>>> = FxHashMap::default();
        let mut fallback = Vec::new();
        for &e in entries {
            if e.shape.tags.len() == 1 {
                by_tag
                    .entry(u16::from(e.shape.tags[0]))
                    .or_default()
                    .push(e);
            } else {
                fallback.push(e);
            }
        }
        let mut buckets: Vec<(u16, Vec<Entry<'_>>)> = by_tag.into_iter().collect();
        buckets.sort_unstable_by_key(|(t, _)| *t);
        let next_ctx = BuildCtx {
            used_mask: ctx.used_mask | USED_TAG,
            ..ctx
        };
        let lut = compile_kind_lut(buckets, next_ctx, &mut fallback, state);
        let fb = build_node(&fallback, next_ctx, state);
        return if lut.is_empty() {
            fb
        } else {
            state.alloc(TrieNode::Split {
                live: live_set(entries),
                key: SplitKey::Tag(lut),
                fallback: fb,
            })
        };
    }

    // 2. Exact source text split.
    if let Some(id) = build_text_split(
        entries,
        ctx,
        USED_TEXT,
        exact_source_set,
        SplitKey::Text,
        state,
    ) {
        return id;
    }

    // 3. Exact operator spelling split.
    if let Some(id) = build_text_split(entries, ctx, USED_OP, exact_op_set, SplitKey::Op, state) {
        return id;
    }

    // 4. Parent kind split (root depth only).
    if ctx.depth == 0
        && (ctx.used_mask & USED_PARENT) == 0
        && entries
            .iter()
            .any(|e| direct_parent_kinds(e.shape, ctx.max_kind).is_some())
    {
        let mut by_par: Vec<Vec<Entry<'_>>> = vec![Vec::new(); ctx.max_kind.0];
        let mut fallback = Vec::new();
        for &e in entries {
            if let Some(ks) = direct_parent_kinds(e.shape, ctx.max_kind) {
                for &k in ks {
                    by_par[usize::from(u16::from(k))].push(e);
                }
            } else {
                fallback.push(e);
            }
        }
        let next_ctx = BuildCtx {
            used_mask: ctx.used_mask | USED_PARENT,
            ..ctx
        };
        let buckets: Vec<(u16, Vec<Entry<'_>>)> = by_par
            .into_iter()
            .enumerate()
            .filter(|(_, sub)| !sub.is_empty())
            .filter_map(|(k, sub)| u16::try_from(k).ok().map(|ku| (ku, sub)))
            .collect();
        let lut = compile_kind_lut(buckets, next_ctx, &mut fallback, state);
        let fb = build_node(&fallback, next_ctx, state);
        return if lut.is_empty() {
            fb
        } else {
            state.alloc(TrieNode::Split {
                live: live_set(entries),
                key: SplitKey::ParentKind(lut),
                fallback: fb,
            })
        };
    }

    // 5. First-byte 128-entry LUT split.
    if let Some(id) = build_first_byte_split(entries, ctx, state) {
        return id;
    }

    // 6. Direct field_child(cur, field) split.
    if let Some(id) = build_field_split(entries, ctx, state) {
        return id;
    }

    // 7. Multi-clause child-kind scan split (>= 3 `has <narrow>` clauses).
    if let Some(id) = build_child_kind_split(entries, ctx, state) {
        return id;
    }

    // 8. ResetToRoot to test another selective root field.
    if ctx.depth > 0 && ctx.root_used_fields.len() < 3 {
        let reset_entries: Vec<Entry<'_>> = entries
            .iter()
            .map(|&e| Entry { shape: e.root, ..e })
            .collect();
        if pick_best_field(&reset_entries, ctx.root_used_fields).is_some() {
            let next_ctx = BuildCtx {
                depth: 0,
                used_mask: USED_TAG | USED_TEXT | USED_OP | USED_PARENT | USED_FIRST_BYTE,
                used_fields: ctx.root_used_fields,
                root_used_fields: ctx.root_used_fields,
                max_kind: ctx.max_kind,
            };
            let next = build_node(&reset_entries, next_ctx, state);
            return state.alloc(TrieNode::ResetToRoot {
                live: live_set(entries),
                next,
            });
        }
    }

    state.record_leaf(entries)
}
