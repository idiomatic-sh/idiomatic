//! Root-level `DispatchTrie` split builders (`Tag`, `ParentKind`, and `ResetToRoot`).

use super::super::super::constants::{
    USED_FIRST_BYTE, USED_NOT_IN_STATIC_NAME, USED_NOT_IN_STRING_DECODED, USED_NOT_IN_TEXT,
    USED_OP, USED_PARENT, USED_TAG, USED_TEXT,
};
use super::super::super::types::local::DagStepKind;
use super::super::super::types::{
    ActiveFieldEdge, BuildCtx, DagPathNode, Entry, FieldPick, KindBucket, KindCodeKey, ParentKinds,
    PendingChildSplit, ProvenEdges, TrieAscent, TrieBuildState, TrieChoice, TrieDepth, TrieMask,
};
use super::super::trie_select;
use super::{compile_kind_lut, push_entry_for_kinds};
use crate::direct_match::concepts::vm_ir::schema::EdgeId;
use crate::direct_match::concepts::vm_ir::trie::{KindLut, SplitKey, TrieNode};
use rustc_hash::FxHashMap;
use ryo_language::Flag;

/// Attempts to build a tag lookup split when any entry requires a single exact tag.
pub(in super::super) fn build_tag_split(
    state: &mut TrieBuildState,
    entries: &[Entry<'_>],
    ctx: BuildCtx<'_>,
) -> TrieChoice {
    if (ctx.used_mask.0 & USED_TAG) != 0 || !entries.iter().any(|entry| entry.shape.tags.len() == 1)
    {
        return TrieChoice::Unbuilt;
    }
    let mut by_tag: FxHashMap<KindCodeKey, Vec<Entry<'_>>> = FxHashMap::default();
    let mut wildcard = Vec::with_capacity(entries.len());
    for &entry in entries {
        if let [only_tag] = entry.shape.tags.as_ref() {
            let mut next = entry;
            if ctx.depth.0 == 1
                && trie_select::is_node_only_target(entry.root, ctx.node_kinds) == Flag::Raised
                && let ActiveFieldEdge::Pending {
                    edge_idx,
                    split: PendingChildSplit::Tag,
                } = entry.active_field
            {
                next.proven_edges.0 |= 1_u64 << edge_idx.0;
                next.active_field = ActiveFieldEdge::None;
            }
            next.path_head = state.push_path(DagPathNode {
                parent: entry.path_head,
                trail_idx: entry.cur_trail_idx,
                src_trail_idx: entry.cur_trail_idx,
                kind: DagStepKind::LocalSplit {
                    shape_edge_id: entry.cur_edge_id,
                    split: PendingChildSplit::Tag,
                },
            });
            by_tag
                .entry(KindCodeKey(u16::from(*only_tag)))
                .or_default()
                .push(next);
        } else {
            wildcard.push(entry);
        }
    }
    let mut buckets: Vec<KindBucket<'_>> = by_tag
        .into_iter()
        .map(|(key, sub_entries)| KindBucket {
            key,
            entries: sub_entries,
        })
        .collect();
    buckets.sort_unstable_by_key(|bucket| bucket.key);
    let next_mask = TrieMask(ctx.used_mask.0 | USED_TAG);
    let next_ctx = BuildCtx {
        used_mask: next_mask,
        root_used_mask: if ctx.depth.0 == 0 {
            next_mask
        } else {
            ctx.root_used_mask
        },
        ..ctx
    };
    let compiled = compile_kind_lut(state, buckets, next_ctx);
    wildcard.extend(compiled.overflow);
    let wild_id = state.build_node(&wildcard, next_ctx);
    let node_id = if matches!(compiled.lut, KindLut::Empty) {
        wild_id
    } else {
        state.alloc(
            TrieNode::Split {
                key: SplitKey::Tag(compiled.lut),
                wildcard: wild_id,
            },
            trie_select::live_set(entries),
        )
    };
    TrieChoice::Built(node_id)
}

/// Attempts to build a direct parent-kind lookup split at root depth.
pub(in super::super) fn build_parent_kind_split(
    state: &mut TrieBuildState,
    entries: &[Entry<'_>],
    ctx: BuildCtx<'_>,
) -> TrieChoice {
    if ctx.depth.0 != 0
        || (ctx.used_mask.0 & USED_PARENT) != 0
        || !entries.iter().any(|entry| {
            matches!(
                trie_select::direct_parent_kinds(entry.shape, ctx.max_kind),
                ParentKinds::Edge { .. }
            )
        })
    {
        return TrieChoice::Unbuilt;
    }
    let mut by_par: Vec<Vec<Entry<'_>>> = vec![Vec::new(); ctx.max_kind.0];
    let mut wildcard = Vec::with_capacity(entries.len());
    for &entry in entries {
        if let ParentKinds::Edge {
            edge_idx,
            kinds,
            fully_proven,
        } = trie_select::direct_parent_kinds(entry.shape, ctx.max_kind)
        {
            let mut proven_edges = entry.proven_edges;
            if fully_proven == Flag::Raised
                && edge_idx.0 < 64
                && trie_select::is_node_only_target(entry.root, ctx.node_kinds) == Flag::Raised
            {
                proven_edges = ProvenEdges(proven_edges.0 | (1_u64 << edge_idx.0));
            }
            let proven = Entry {
                proven_edges,
                ..entry
            };
            push_entry_for_kinds(&mut by_par, kinds, proven);
        } else {
            wildcard.push(entry);
        }
    }
    let next_mask = TrieMask(ctx.used_mask.0 | USED_PARENT);
    let next_ctx = BuildCtx {
        used_mask: next_mask,
        root_used_mask: next_mask,
        ..ctx
    };
    let buckets: Vec<KindBucket<'_>> = by_par
        .into_iter()
        .enumerate()
        .filter(|(_, sub)| !sub.is_empty())
        .filter_map(|(kind_idx, sub)| {
            u16::try_from(kind_idx).ok().map(|ku| KindBucket {
                key: KindCodeKey(ku),
                entries: sub,
            })
        })
        .collect();
    let compiled = compile_kind_lut(state, buckets, next_ctx);
    wildcard.extend(compiled.overflow.into_iter().map(|mut stripped| {
        if let ParentKinds::Edge { edge_idx, .. } =
            trie_select::direct_parent_kinds(stripped.shape, ctx.max_kind)
            && edge_idx.0 < 64
        {
            stripped.proven_edges = ProvenEdges(stripped.proven_edges.0 & !(1_u64 << edge_idx.0));
        }
        stripped
    }));
    let wild_id = state.build_node(&wildcard, next_ctx);
    let node_id = if matches!(compiled.lut, KindLut::Empty) {
        wild_id
    } else {
        state.alloc(
            TrieNode::Split {
                key: SplitKey::ParentKind(compiled.lut),
                wildcard: wild_id,
            },
            trie_select::live_set(entries),
        )
    };
    TrieChoice::Built(node_id)
}

/// Attempts to reset traversal back to the root node to perform additional root splits.
pub(in super::super) fn build_reset_to_root(
    state: &mut TrieBuildState,
    entries: &[Entry<'_>],
    ctx: BuildCtx<'_>,
) -> TrieChoice {
    if ctx.depth.0 == 0 || ctx.in_multi_field == Flag::Raised || ctx.root_used_fields.len() >= 3 {
        return TrieChoice::Unbuilt;
    }
    let reset_entries: Vec<Entry<'_>> = entries
        .iter()
        .map(|&entry| Entry {
            shape: entry.root,
            active_field: ActiveFieldEdge::None,
            cur_trail_idx: 0,
            cur_edge_id: EdgeId(0),
            ..entry
        })
        .collect();
    let reset_mask = TrieMask(
        ctx.root_used_mask.0
            | USED_TAG
            | USED_TEXT
            | USED_OP
            | USED_PARENT
            | USED_FIRST_BYTE
            | USED_NOT_IN_TEXT
            | USED_NOT_IN_STATIC_NAME
            | USED_NOT_IN_STRING_DECODED,
    );
    let has_field = matches!(
        trie_select::fields::pick_best_field(
            &reset_entries,
            ctx.root_used_fields,
            ctx.max_kind,
            ctx.node_kinds,
            TrieAscent::AtOrBelowRoot,
            ctx.multi_valued_fields,
        ),
        FieldPick::Field(_)
    );
    let has_root_split = trie_select::has_remaining_root_split(
        &reset_entries,
        reset_mask,
        ctx.max_kind,
        ctx.multi_valued_fields,
    ) == Flag::Raised;
    if !has_field && !has_root_split {
        return TrieChoice::Unbuilt;
    }
    let next_ctx = BuildCtx {
        depth: TrieDepth(0),
        trail_len: ctx.trail_len,
        used_mask: reset_mask,
        root_used_mask: reset_mask,
        used_fields: ctx.root_used_fields,
        root_used_fields: ctx.root_used_fields,
        used_bytes: ctx.used_bytes,
        max_kind: ctx.max_kind,
        node_kinds: ctx.node_kinds,
        multi_valued_fields: ctx.multi_valued_fields,
        binding_target_source: ctx.binding_target_source,
        in_multi_field: Flag::Lowered,
        ascent: TrieAscent::AtOrBelowRoot,
    };
    let next = state.build_node(&reset_entries, next_ctx);
    TrieChoice::Built(state.alloc(
        TrieNode::ResetToRoot { next },
        trie_select::live_set(entries),
    ))
}
