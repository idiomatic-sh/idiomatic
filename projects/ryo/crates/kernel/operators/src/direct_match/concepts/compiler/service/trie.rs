//! Fused recursive per-kind `DispatchTrie` builder using unified `KindLut` and `SplitKey` nodes.

use super::super::constants::{
    ARENA_INIT_CAP, USED_FIRST_BYTE, USED_OP, USED_PARENT, USED_TAG, USED_TEXT,
};
use super::super::types::{
    ActiveFieldEdge, BuildCtx, BuiltTries, ClauseU16, DraftClause, Entry, FieldPick, KindBucket,
    KindCodeKey, ParentKinds, PendingChildSplit, ProvenEdges, ProvenFacts, RarityScore, SplitKind,
    TrieBuildState, TrieChoice, TrieDepth, TrieMask,
};
use super::trie_select;
use crate::direct_match::concepts::vm_ir::schema::{
    KindLut, SplitKey, TRIE_EMPTY, TrieId, TrieNode,
};
use crate::direct_match::schema::ClauseId;
use rustc_hash::FxHashMap;
use ryo_language::{Count, Flag};

pub(super) fn build_all_tries(
    drafts: &[DraftClause],
    emit_by_kind: &[Vec<ClauseId>],
    exclude_by_kind: &[Vec<ClauseId>],
    max_kind: Count,
) -> BuiltTries {
    let n = drafts.len();
    let mut state = TrieBuildState {
        arena: Vec::with_capacity(ARENA_INIT_CAP),
        fully_text_indexed: vec![Flag::Lowered; n],
        non_text_path: vec![Flag::Lowered; n],
        proven_parent: vec![Flag::Lowered; n],
        non_parent_path: vec![Flag::Lowered; n],
        seen_leaf: vec![Flag::Lowered; n],
        proven_facts: vec![ProvenFacts::default(); n],
        proven_edges: vec![ProvenEdges::default(); n],
    };
    let make_entries = |ids: &[ClauseId]| -> Vec<Entry<'_>> {
        ids.iter()
            .map(|id| {
                let root = &drafts[id.0].root;
                Entry {
                    cid: ClauseU16(u16::try_from(id.0).unwrap_or(u16::MAX)),
                    root,
                    shape: root,
                    text_or_op: Flag::Lowered,
                    parent_proven: Flag::Lowered,
                    proven_facts: ProvenFacts::default(),
                    proven_edges: ProvenEdges::default(),
                    active_field: ActiveFieldEdge::None,
                }
            })
            .collect()
    };
    let root_ctx = BuildCtx {
        depth: TrieDepth(0),
        used_mask: TrieMask(0),
        used_fields: &[],
        root_used_fields: &[],
        used_bytes: &[],
        max_kind,
    };
    let kind_tries: Vec<TrieId> = emit_by_kind
        .iter()
        .map(|bucket| state.build_node(&make_entries(bucket), root_ctx))
        .collect();
    let exclude_kind_tries: Vec<TrieId> = exclude_by_kind
        .iter()
        .map(|bucket| state.build_node(&make_entries(bucket), root_ctx))
        .collect();
    let fully_text_indexed = (0..n)
        .map(|i| {
            if state.fully_text_indexed[i] == Flag::Raised
                && state.non_text_path[i] == Flag::Lowered
            {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        })
        .collect();
    let proven_parent = (0..n)
        .map(|i| {
            if state.proven_parent[i] == Flag::Raised && state.non_parent_path[i] == Flag::Lowered {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        })
        .collect();
    BuiltTries {
        arena: state.arena,
        kind_tries: kind_tries.into_boxed_slice(),
        exclude_kind_tries: exclude_kind_tries.into_boxed_slice(),
        fully_text_indexed,
        proven_parent,
        proven_facts: state.proven_facts.into_boxed_slice(),
        proven_edges: state.proven_edges.into_boxed_slice(),
    }
}

impl TrieBuildState {
    pub(super) fn build_node(&mut self, entries: &[Entry<'_>], ctx: BuildCtx<'_>) -> TrieId {
        if entries.is_empty() {
            return TRIE_EMPTY;
        }

        if (ctx.used_mask.0 & USED_TAG) == 0 && entries.iter().any(|e| e.shape.tags.len() == 1) {
            let mut by_tag: FxHashMap<KindCodeKey, Vec<Entry<'_>>> = FxHashMap::default();
            let mut fallback = Vec::new();
            for &e in entries {
                if e.shape.tags.len() == 1 {
                    let mut next = e;
                    if ctx.depth.0 == 1
                        && let ActiveFieldEdge::Pending {
                            edge_idx,
                            split: PendingChildSplit::Tag,
                        } = e.active_field
                    {
                        next.proven_edges.0 |= 1_u64 << edge_idx.0;
                        next.active_field = ActiveFieldEdge::None;
                    }
                    by_tag
                        .entry(KindCodeKey(u16::from(e.shape.tags[0])))
                        .or_default()
                        .push(next);
                } else {
                    fallback.push(e);
                }
            }
            let mut buckets: Vec<KindBucket<'_>> = by_tag
                .into_iter()
                .map(|(key, entries)| KindBucket { key, entries })
                .collect();
            buckets.sort_unstable_by_key(|b| b.key);
            let next_ctx = BuildCtx {
                used_mask: TrieMask(ctx.used_mask.0 | USED_TAG),
                ..ctx
            };
            let lut = self.compile_kind_lut(buckets, next_ctx, &mut fallback);
            let fb = self.build_node(&fallback, next_ctx);
            return if matches!(lut, KindLut::Empty) {
                fb
            } else {
                self.alloc(TrieNode::Split {
                    live: trie_select::live_set(entries),
                    key: SplitKey::Tag(lut),
                    fallback: fb,
                })
            };
        }

        for kind in [SplitKind::Text, SplitKind::Op, SplitKind::StaticName] {
            if let TrieChoice::Built(id) = self.build_text_split(entries, ctx, kind) {
                return id;
            }
        }

        if ctx.depth.0 == 0
            && (ctx.used_mask.0 & USED_PARENT) == 0
            && entries.iter().any(|e| {
                matches!(
                    trie_select::direct_parent_kinds(e.shape, ctx.max_kind),
                    ParentKinds::Kinds(_)
                )
            })
        {
            let mut by_par: Vec<Vec<Entry<'_>>> = vec![Vec::new(); ctx.max_kind.0];
            let mut fallback = Vec::new();
            for &e in entries {
                if let ParentKinds::Kinds(ks) =
                    trie_select::direct_parent_kinds(e.shape, ctx.max_kind)
                {
                    let proven = Entry {
                        parent_proven: Flag::Raised,
                        ..e
                    };
                    for &k in ks {
                        by_par[usize::from(u16::from(k))].push(proven);
                    }
                } else {
                    fallback.push(e);
                }
            }
            let next_ctx = BuildCtx {
                used_mask: TrieMask(ctx.used_mask.0 | USED_PARENT),
                ..ctx
            };
            let buckets: Vec<KindBucket<'_>> = by_par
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
            let lut = self.compile_kind_lut(buckets, next_ctx, &mut fallback);
            let fb = self.build_node(&fallback, next_ctx);
            return if matches!(lut, KindLut::Empty) {
                fb
            } else {
                self.alloc(TrieNode::Split {
                    live: trie_select::live_set(entries),
                    key: SplitKey::ParentKind(lut),
                    fallback: fb,
                })
            };
        }

        if let TrieChoice::Built(id) = self.build_first_byte_split(entries, ctx) {
            return id;
        }

        if let TrieChoice::Built(id) = self.build_field_split(entries, ctx) {
            return id;
        }

        if let TrieChoice::Built(id) = self.build_child_kind_split(entries, ctx) {
            return id;
        }

        for kind in [
            SplitKind::QualifiedName,
            SplitKind::BindingState,
            SplitKind::BindingKind,
            SplitKind::BindingAccess,
        ] {
            if let TrieChoice::Built(id) = self.build_text_split(entries, ctx, kind) {
                return id;
            }
        }

        if let TrieChoice::Built(id) =
            self.build_has_byte_split(entries, ctx, Count(2), RarityScore(1))
        {
            return id;
        }

        if ctx.depth.0 > 0 && ctx.root_used_fields.len() < 3 {
            let reset_entries: Vec<Entry<'_>> = entries
                .iter()
                .map(|&e| Entry {
                    shape: e.root,
                    active_field: ActiveFieldEdge::None,
                    ..e
                })
                .collect();
            if matches!(
                trie_select::pick_best_field(&reset_entries, ctx.root_used_fields, ctx.max_kind),
                FieldPick::Field(_)
            ) {
                let next_ctx = BuildCtx {
                    depth: TrieDepth(0),
                    used_mask: TrieMask(
                        USED_TAG | USED_TEXT | USED_OP | USED_PARENT | USED_FIRST_BYTE,
                    ),
                    used_fields: ctx.root_used_fields,
                    root_used_fields: ctx.root_used_fields,
                    used_bytes: ctx.used_bytes,
                    max_kind: ctx.max_kind,
                };
                let next = self.build_node(&reset_entries, next_ctx);
                return self.alloc(TrieNode::ResetToRoot {
                    live: trie_select::live_set(entries),
                    next,
                });
            }
        }

        self.record_leaf(entries)
    }
}
