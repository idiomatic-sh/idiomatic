//! Individual `DispatchTrie` split-node builders (`Text`/`Op`, `FirstByte`, `Field`, `ChildKind`).

use super::super::constants::{
    ASCII_LIMIT, MAX_FIELD_DEPTH, PROVEN_BINDING_ACCESS, PROVEN_BINDING_KIND, PROVEN_BINDING_STATE,
    PROVEN_QUALIFIED_NAME, PROVEN_STATIC_NAME, USED_BINDING_ACCESS, USED_BINDING_KIND,
    USED_BINDING_STATE, USED_CHILD_KIND, USED_FIRST_BYTE, USED_OP, USED_QUALIFIED_NAME,
    USED_STATIC_NAME, USED_TEXT, WORD_MASK, WORD_SHIFT,
};
use super::super::types::{
    AbsentFieldEdge, ActiveFieldEdge, BuildCtx, ByteBox, ChildSingleTest, ClauseIdSet,
    CompilerByte, EdgeRef, Entry, FieldPick, FieldTargetEdge, KindBucket, KindCodeKey,
    PendingChildSplit, ProvenEdges, ProvenFacts, RarityScore, SplitKind, TextSet, TrieBuildState,
    TrieChoice, TrieDepth, TrieMask,
};
use super::{classify, gates, trie_select};
use crate::direct_match::concepts::vm_ir::schema::{
    KindLut, RequiredNeedle, SplitKey, TRIE_EMPTY, TextTrie, TrieId, TrieNode,
};
use crate::direct_match::schema::CompiledShape;
use rustc_hash::FxHashMap;
use ryo_language::{Count, Flag};
use ryo_plan::pattern_plan::types::{EdgePath, MatchElement, Navigation, Seal};

const fn split_proven_fact_bit(kind: SplitKind) -> ProvenFacts {
    match kind {
        SplitKind::StaticName => ProvenFacts(PROVEN_STATIC_NAME),
        SplitKind::QualifiedName => ProvenFacts(PROVEN_QUALIFIED_NAME),
        SplitKind::BindingState => ProvenFacts(PROVEN_BINDING_STATE),
        SplitKind::BindingAccess => ProvenFacts(PROVEN_BINDING_ACCESS),
        SplitKind::BindingKind => ProvenFacts(PROVEN_BINDING_KIND),
        SplitKind::Text | SplitKind::Op => ProvenFacts(0),
    }
}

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
    );
    if matched { Flag::Raised } else { Flag::Lowered }
}

const fn split_used_bit(kind: SplitKind) -> TrieMask {
    match kind {
        SplitKind::Text => TrieMask(USED_TEXT),
        SplitKind::Op => TrieMask(USED_OP),
        SplitKind::StaticName => TrieMask(USED_STATIC_NAME),
        SplitKind::QualifiedName => TrieMask(USED_QUALIFIED_NAME),
        SplitKind::BindingState => TrieMask(USED_BINDING_STATE),
        SplitKind::BindingAccess => TrieMask(USED_BINDING_ACCESS),
        SplitKind::BindingKind => TrieMask(USED_BINDING_KIND),
    }
}

fn extract_split_set(kind: SplitKind, shape: &CompiledShape) -> TextSet<'_> {
    match kind {
        SplitKind::Text => trie_select::exact_source_set(shape),
        SplitKind::Op => trie_select::exact_op_set(shape),
        SplitKind::StaticName => trie_select::exact_static_name_set(shape),
        SplitKind::QualifiedName => trie_select::exact_qualified_name_set(shape),
        SplitKind::BindingState => trie_select::exact_binding_state_set(shape),
        SplitKind::BindingAccess => trie_select::exact_binding_access_set(shape),
        SplitKind::BindingKind => trie_select::exact_binding_kind_set(shape),
    }
}

fn wrap_split_key(kind: SplitKind, trie: TextTrie) -> SplitKey {
    match kind {
        SplitKind::Text => SplitKey::Text(trie),
        SplitKind::Op => SplitKey::Op(trie),
        SplitKind::StaticName => SplitKey::StaticName(trie),
        SplitKind::QualifiedName => SplitKey::QualifiedName(trie),
        SplitKind::BindingState => SplitKey::BindingState(trie),
        SplitKind::BindingAccess => SplitKey::BindingAccess(trie),
        SplitKind::BindingKind => SplitKey::BindingKind(trie),
    }
}

fn shape_requires_byte(shape: &CompiledShape, byte: CompilerByte) -> Flag {
    for RequiredNeedle::AnyOf(ps) in &shape.required_needles {
        if !ps.is_empty()
            && ps
                .iter()
                .all(|p| !p.as_ref().is_empty() && p.as_ref().contains(&byte.0))
        {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

fn best_child_edge(shape: &CompiledShape, max_kind: Count) -> EdgeRef<'_> {
    match shape
        .edges
        .iter()
        .filter(|ed| {
            classify::pos_seal(ed.seal) == Flag::Raised
                && ed.navigation == Navigation::Child
                && matches!(ed.through, EdgePath::Direct)
                && ed.target.element == MatchElement::Node
                && trie_select::is_narrow_kind_set(&ed.target, max_kind) == Flag::Raised
        })
        .min_by_key(|ed| ed.target.kinds.len())
    {
        Some(ed) => EdgeRef::Found(ed),
        None => EdgeRef::Absent,
    }
}

impl TrieBuildState {
    pub(super) fn build_text_split<'a>(
        &mut self,
        entries: &[Entry<'a>],
        ctx: BuildCtx<'_>,
        kind: SplitKind,
    ) -> TrieChoice {
        let used_bit = split_used_bit(kind);
        if (ctx.used_mask.0 & used_bit.0) != 0
            || !entries
                .iter()
                .any(|e| matches!(extract_split_set(kind, e.shape), TextSet::Set(_)))
        {
            return TrieChoice::Unbuilt;
        }
        let mut by_key: FxHashMap<ByteBox, Vec<Entry<'a>>> = FxHashMap::default();
        let mut fallback = Vec::new();
        let fact_bit = split_proven_fact_bit(kind);
        for &e in entries {
            if let TextSet::Set(words) = extract_split_set(kind, e.shape) {
                let mut proven_facts = e.proven_facts;
                let mut proven_edges = e.proven_edges;
                let mut active_field = e.active_field;
                if ctx.depth.0 == 0 {
                    proven_facts.0 |= fact_bit.0;
                } else if ctx.depth.0 == 1
                    && let ActiveFieldEdge::Pending { edge_idx, split } = e.active_field
                    && split_matches_pending(kind, split) == Flag::Raised
                {
                    proven_edges.0 |= 1_u64 << edge_idx.0;
                    active_field = ActiveFieldEdge::None;
                }
                let next = Entry {
                    text_or_op: Flag::Raised,
                    proven_facts,
                    proven_edges,
                    active_field,
                    ..e
                };
                for w in words.0 {
                    by_key.entry(ByteBox(w.clone())).or_default().push(next);
                }
            } else {
                fallback.push(e);
            }
        }
        let next_ctx = BuildCtx {
            used_mask: TrieMask(ctx.used_mask.0 | used_bit.0),
            ..ctx
        };
        let entries_vec: Vec<_> = by_key
            .into_iter()
            .map(|(w, sub)| (w.0, self.build_node(&sub, next_ctx)))
            .collect();
        let fb = self.build_node(&fallback, next_ctx);
        TrieChoice::Built(self.alloc(TrieNode::Split {
            live: trie_select::live_set(entries),
            key: wrap_split_key(kind, TextTrie::from(entries_vec)),
            fallback: fb,
        }))
    }

    pub(super) fn compile_kind_lut<'a>(
        &mut self,
        buckets: Vec<KindBucket<'a>>,
        sub_ctx: BuildCtx<'_>,
        overflow: &mut Vec<Entry<'a>>,
    ) -> KindLut {
        let mut pairs = Vec::with_capacity(buckets.len());
        for bucket in buckets {
            if pairs.len() < usize::from(u8::MAX) {
                pairs.push((bucket.key.0, self.build_node(&bucket.entries, sub_ctx)));
            } else {
                overflow.extend(bucket.entries);
            }
        }
        KindLut::from(pairs)
    }

    pub(super) fn build_first_byte_split(
        &mut self,
        entries: &[Entry<'_>],
        ctx: BuildCtx<'_>,
    ) -> TrieChoice {
        if (ctx.used_mask.0 & USED_FIRST_BYTE) != 0 {
            return TrieChoice::Unbuilt;
        }
        let mut restricted = Vec::new();
        let mut fallback = Vec::new();
        for &e in entries {
            let fb = gates::shape_first_byte(e.shape);
            if fb.0[0].count_ones() + fb.0[1].count_ones() < 64 {
                restricted.push((e, fb));
            } else {
                fallback.push(e);
            }
        }
        if restricted.is_empty() {
            return TrieChoice::Unbuilt;
        }
        let mut lut = [u8::MAX; 128];
        let mut key_to_slot: FxHashMap<ClauseIdSet, u8> = FxHashMap::default();
        let mut bucket_entries: Vec<Vec<Entry<'_>>> = Vec::new();
        for b in 0_u8..ASCII_LIMIT {
            let mut sub = Vec::new();
            let mut key = Vec::new();
            for &(e, fb) in &restricted {
                if (fb.0[usize::from(b >> WORD_SHIFT)] & (1_u64 << (b & WORD_MASK))) != 0 {
                    sub.push(e);
                    key.push(e.cid.0);
                }
            }
            if sub.is_empty() {
                continue;
            }
            key.sort_unstable();
            key.dedup();
            let id_set = ClauseIdSet(key);
            if let Some(&slot) = key_to_slot.get(&id_set) {
                lut[usize::from(b)] = slot;
            } else if let Ok(slot) = u8::try_from(bucket_entries.len())
                && slot < u8::MAX
            {
                key_to_slot.extend([(id_set, slot)]);
                lut[usize::from(b)] = slot;
                bucket_entries.push(sub);
            }
        }
        let next_ctx = BuildCtx {
            used_mask: TrieMask(ctx.used_mask.0 | USED_FIRST_BYTE),
            ..ctx
        };
        let buckets: Vec<TrieId> = bucket_entries
            .into_iter()
            .map(|sub| self.build_node(&sub, next_ctx))
            .collect();
        let fb = self.build_node(&fallback, next_ctx);
        TrieChoice::Built(self.alloc(TrieNode::Split {
            live: trie_select::live_set(entries),
            key: SplitKey::FirstByte {
                lut: Box::new(lut),
                buckets: buckets.into_boxed_slice(),
                non_ascii: TRIE_EMPTY,
            },
            fallback: fb,
        }))
    }

    pub(super) fn build_has_byte_split(
        &mut self,
        entries: &[Entry<'_>],
        ctx: BuildCtx<'_>,
        min_group: Count,
        min_rarity: RarityScore,
    ) -> TrieChoice {
        if ctx.depth.0 != 0 || entries.len() < min_group.0 || ctx.used_bytes.len() >= 3 {
            return TrieChoice::Unbuilt;
        }
        let mut counts = [0_u16; 256];
        for e in entries {
            let mut seen = [0_u64; 4];
            for RequiredNeedle::AnyOf(ps) in &e.shape.required_needles {
                if ps.is_empty() || ps.iter().any(|p| p.as_ref().is_empty()) {
                    continue;
                }
                for &b in ps[0].as_ref() {
                    if b == 0
                        || ctx.used_bytes.contains(&CompilerByte(b))
                        || classify::byte_rarity(CompilerByte(b)) < min_rarity
                        || (seen[usize::from(b >> WORD_SHIFT)] & (1_u64 << (b & WORD_MASK))) != 0
                    {
                        continue;
                    }
                    if ps[1..].iter().all(|p| p.as_ref().contains(&b)) {
                        seen[usize::from(b >> WORD_SHIFT)] |= 1_u64 << (b & WORD_MASK);
                        counts[usize::from(b)] = counts[usize::from(b)].saturating_add(1);
                    }
                }
            }
        }
        let mut best_byte = 0_u8;
        let mut best_score = (0_u16, 0_u8);
        for (idx, &cnt) in counts.iter().enumerate() {
            if usize::from(cnt) < min_group.0 {
                continue;
            }
            let Ok(b) = u8::try_from(idx) else {
                continue;
            };
            let sc = (cnt, classify::byte_rarity(CompilerByte(b)).0);
            if sc > best_score {
                best_score = sc;
                best_byte = b;
            }
        }
        if best_byte == 0 {
            return TrieChoice::Unbuilt;
        }
        let mut with_byte = Vec::new();
        let mut fallback = Vec::new();
        for &e in entries {
            if shape_requires_byte(e.shape, CompilerByte(best_byte)) == Flag::Raised {
                with_byte.push(e);
            } else {
                fallback.push(e);
            }
        }
        let mut next_bytes = ctx.used_bytes.to_vec();
        next_bytes.push(CompilerByte(best_byte));
        let next_ctx = BuildCtx {
            used_bytes: &next_bytes,
            ..ctx
        };
        let next = self.build_node(&with_byte, next_ctx);
        let fb = self.build_node(&fallback, next_ctx);
        TrieChoice::Built(self.alloc(TrieNode::Split {
            live: trie_select::live_set(entries),
            key: SplitKey::HasByte {
                byte: best_byte,
                next,
            },
            fallback: fb,
        }))
    }

    pub(super) fn build_field_split(
        &mut self,
        entries: &[Entry<'_>],
        ctx: BuildCtx<'_>,
    ) -> TrieChoice {
        if ctx.depth.0 >= MAX_FIELD_DEPTH {
            return TrieChoice::Unbuilt;
        }
        let FieldPick::Field(field) =
            trie_select::pick_best_field(entries, ctx.used_fields, ctx.max_kind)
        else {
            return TrieChoice::Unbuilt;
        };
        let mut by_kind: Vec<Vec<Entry<'_>>> = vec![Vec::new(); ctx.max_kind.0];
        let (mut any_kind_entries, mut absent_entries, mut fallback) =
            (Vec::new(), Vec::new(), Vec::new());
        for &e in entries {
            if let FieldTargetEdge::Found { edge_idx, target } =
                trie_select::find_field_target_edge(e.shape, field, ctx.max_kind)
            {
                let narrow = trie_select::is_narrow_kind_set(target, ctx.max_kind);
                let mut proven_edges = e.proven_edges;
                let mut active_field = ActiveFieldEdge::None;
                if ctx.depth.0 == 0
                    && edge_idx.0 < 64
                    && let Some(ed) = e.root.edges.get(edge_idx.0)
                    && matches!(ed.seal, Seal::Exists | Seal::First | Seal::Last)
                    && ed.target.element == MatchElement::Node
                    && matches!(ed.through, EdgePath::Direct)
                    && ed.target.has_captures == Flag::Lowered
                    && ed.target.edges.is_empty()
                    && ed.target.requires_after == Flag::Lowered
                    && ed.target.requires_before == Flag::Lowered
                    && ed.target.field_index_tests.is_empty()
                    && (narrow == Flag::Raised || ed.target.kinds.is_empty())
                {
                    match trie_select::classify_child_single_test(&ed.target) {
                        ChildSingleTest::None => {
                            proven_edges = ProvenEdges(proven_edges.0 | (1_u64 << edge_idx.0));
                        }
                        ChildSingleTest::One(split) => {
                            if edge_idx.0 < 64 {
                                active_field = ActiveFieldEdge::Pending {
                                    edge_idx,
                                    split,
                                };
                            }
                        }
                        ChildSingleTest::Other => {}
                    }
                }
                let next = Entry {
                    shape: target,
                    proven_edges,
                    active_field,
                    ..e
                };
                if narrow == Flag::Raised {
                    for &k in &target.kinds {
                        by_kind[usize::from(u16::from(k))].push(next);
                    }
                } else {
                    any_kind_entries.push(next);
                }
            } else if trie_select::has_absent_field_guard(e.shape, field) == Flag::Raised {
                let mut proven_edges = e.proven_edges;
                if ctx.depth.0 == 0
                    && let AbsentFieldEdge::Found(edge_idx) =
                        trie_select::find_absent_field_edge(e.root, field)
                    && edge_idx.0 < 64
                {
                    proven_edges = ProvenEdges(proven_edges.0 | (1_u64 << edge_idx.0));
                }
                absent_entries.push(Entry { proven_edges, ..e });
            } else {
                fallback.push(e);
            }
        }
        let mut next_root_used = ctx.root_used_fields.to_vec();
        if ctx.depth.0 == 0 {
            next_root_used.push(field);
        }
        let child_ctx = BuildCtx {
            depth: TrieDepth(ctx.depth.0 + 1),
            used_mask: TrieMask(0),
            used_fields: &[],
            root_used_fields: &next_root_used,
            used_bytes: &[],
            max_kind: ctx.max_kind,
        };
        let buckets: Vec<KindBucket<'_>> = by_kind
            .into_iter()
            .enumerate()
            .filter(|(_, sub)| !sub.is_empty())
            .filter_map(|(k, sub)| match u16::try_from(k) {
                Ok(ku) => Some(KindBucket {
                    key: KindCodeKey(ku),
                    entries: sub,
                }),
                Err(_) => None,
            })
            .collect();
        let by_kind_lut = self.compile_kind_lut(buckets, child_ctx, &mut any_kind_entries);
        let any_kind = self.build_node(&any_kind_entries, child_ctx);
        let mut next_used = ctx.used_fields.to_vec();
        next_used.push(field);
        let fb_ctx = BuildCtx {
            used_fields: &next_used,
            root_used_fields: if ctx.depth.0 == 0 {
                &next_root_used
            } else {
                ctx.root_used_fields
            },
            ..ctx
        };
        let absent = self.build_node(&absent_entries, fb_ctx);
        let fb = self.build_node(&fallback, fb_ctx);
        if !matches!(by_kind_lut, KindLut::Empty) || any_kind != TRIE_EMPTY || absent != TRIE_EMPTY {
            TrieChoice::Built(self.alloc(TrieNode::Field {
                live: trie_select::live_set(entries),
                field,
                by_kind: by_kind_lut,
                any_kind,
                absent,
                fallback: fb,
            }))
        } else {
            TrieChoice::Built(fb)
        }
    }

    pub(super) fn build_child_kind_split(
        &mut self,
        entries: &[Entry<'_>],
        ctx: BuildCtx<'_>,
    ) -> TrieChoice {
        if (ctx.used_mask.0 & USED_CHILD_KIND) != 0 || entries.len() < 3 {
            return TrieChoice::Unbuilt;
        }
        let eligible = entries
            .iter()
            .filter(|e| matches!(best_child_edge(e.shape, ctx.max_kind), EdgeRef::Found(_)))
            .count();
        if eligible < 3 {
            return TrieChoice::Unbuilt;
        }
        let mut by_kind: Vec<Vec<Entry<'_>>> = vec![Vec::new(); ctx.max_kind.0];
        let mut fallback = Vec::new();
        for &e in entries {
            if let EdgeRef::Found(ed) = best_child_edge(e.shape, ctx.max_kind) {
                for &k in &ed.target.kinds {
                    by_kind[usize::from(u16::from(k))].push(e);
                }
            } else {
                fallback.push(e);
            }
        }
        let next_ctx = BuildCtx {
            used_mask: TrieMask(ctx.used_mask.0 | USED_CHILD_KIND),
            ..ctx
        };
        let buckets: Vec<KindBucket<'_>> = by_kind
            .into_iter()
            .enumerate()
            .filter(|(_, sub)| !sub.is_empty())
            .filter_map(|(k, sub)| match u16::try_from(k) {
                Ok(ku) => Some(KindBucket {
                    key: KindCodeKey(ku),
                    entries: sub,
                }),
                Err(_) => None,
            })
            .collect();
        let by_kind_lut = self.compile_kind_lut(buckets, next_ctx, &mut fallback);
        let fb = self.build_node(&fallback, next_ctx);
        if matches!(by_kind_lut, KindLut::Empty) {
            TrieChoice::Built(fb)
        } else {
            TrieChoice::Built(self.alloc(TrieNode::ChildKind {
                live: trie_select::live_set(entries),
                by_kind: by_kind_lut,
                fallback: fb,
            }))
        }
    }
}
