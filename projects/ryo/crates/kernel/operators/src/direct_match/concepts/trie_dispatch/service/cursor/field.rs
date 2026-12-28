//! `TrieNode::Field` single-child, absent, and multi-valued streaming transition steps.

use super::{DispatchCursor, FieldBranch};
use crate::direct_match::concepts::screener::types::ActiveScreenView;
use crate::direct_match::concepts::trie_dispatch::service::lookup::{
    kind_lut_all_dead, kind_lut_get, live_or_empty, trie_is_empty,
};
use crate::direct_match::concepts::trie_dispatch::service::stack::{TrailPush, TrieFrame};
use crate::direct_match::concepts::vm_ir::schema::{TRIE_EMPTY, TrieId};
use crate::direct_match::concepts::vm_ir::trie::eval::is_terminal_leaf;
use crate::direct_match::concepts::vm_ir::trie::{KindLut, TrieNode};
use crate::direct_match::schema::{BitWord, DedupGen};
use ryo_language::Flag;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{FieldChild, KindMask};

/// Shared per-field multi-child dispatch parameters.
struct MultiFieldCtx<'a> {
    /// Compiled trie node arena.
    arena: &'a [TrieNode],
    /// Active trie-liveness bitset.
    trie_live: &'a [BitWord],
    /// Unpacked `TrieNode::Field` branch descriptors.
    branch: &'a FieldBranch<'a>,
    /// Live `any_kind` target (or `TRIE_EMPTY`).
    any_live: TrieId,
    /// Raised iff `any_kind` must be dispatched per child.
    any_per_child: Flag,
    /// Raised iff `branch.by_kind` is non-empty.
    has_by_kind: Flag,
    /// Raised iff children must stream without kind deduplication.
    streaming: Flag,
    /// Base trail length restored before pushing each child.
    base_trail_len: u8,
    /// Non-capturing deduplication generation for pushed children.
    cur_gen: DedupGen,
    /// Capturing/streaming deduplication generation for pushed children.
    cur_non_cap_gen: DedupGen,
}

/// Advance cursor for an absent field, avoiding stack push/pop when `absent` is dead.
#[inline]
fn step_absent_field<Node>(
    cursor: &mut DispatchCursor<'_, '_, Node>,
    trie_live: &[BitWord],
    absent: TrieId,
    wildcard: TrieId,
) where
    Node: Copy,
{
    let absent_live = live_or_empty(trie_live, absent);
    if trie_is_empty(absent_live) == Flag::Lowered {
        cursor.push_if_live(trie_live, wildcard);
        cursor.cur_id = absent_live;
    } else {
        cursor.cur_id = live_or_empty(trie_live, wildcard);
    }
}

/// Descend into a single resolved field child node, binding it onto `cursor.trail`.
#[inline]
fn step_single_field_child<T>(
    cursor: &mut DispatchCursor<'_, '_, T::Node>,
    tree: &T,
    arena: &[TrieNode],
    trie_live: &[BitWord],
    child: T::Node,
    branch: &FieldBranch<'_>,
) where
    T: SyntaxTreeServicePort,
{
    let child_kind = tree.node_kind(child);
    let sub_live = live_or_empty(trie_live, kind_lut_get(branch.by_kind, child_kind));
    let any_live = live_or_empty(trie_live, branch.any_kind);
    let has_sub = trie_is_empty(sub_live) == Flag::Lowered;
    let has_any = trie_is_empty(any_live) == Flag::Lowered;
    if has_sub || has_any {
        cursor.push_if_live(trie_live, branch.wildcard);
        let sub_needs_child = has_sub && is_terminal_leaf(arena, sub_live) == Flag::Lowered;
        let any_needs_child = has_any && is_terminal_leaf(arena, any_live) == Flag::Lowered;
        if sub_needs_child || any_needs_child {
            let child_facts = tree.node(child);
            cursor.cur = child;
            cursor.cur_facts = child_facts;
            cursor.trail.push_full(child, child_facts);
        } else {
            cursor.trail.push_node_only(child);
        }
        if has_sub {
            if has_any {
                cursor.stack.push(TrieFrame {
                    cur: cursor.cur,
                    cur_facts: cursor.cur_facts,
                    id: any_live,
                    dedup_gen: cursor.dedup_gen,
                    non_cap_dedup_gen: cursor.non_cap_dedup_gen,
                    trail_len: cursor.trail.len(),
                    trail_push: TrailPush::None,
                });
            }
            cursor.cur_id = sub_live;
        } else {
            cursor.cur_id = any_live;
        }
    } else {
        cursor.cur_id = live_or_empty(trie_live, branch.wildcard);
    }
}

/// Inspect one child inside a multi-valued field and push its matching continuation frame(s).
#[inline]
fn push_multi_field_child<T>(
    cursor: &mut DispatchCursor<'_, '_, T::Node>,
    tree: &T,
    mctx: &MultiFieldCtx<'_>,
    seen_leaf_kinds: &mut KindMask,
    child: T::Node,
) where
    T: SyntaxTreeServicePort,
{
    let streaming = mctx.streaming == Flag::Raised;
    let (sub_live, sub_is_leaf) = if mctx.has_by_kind == Flag::Raised {
        let child_kind = tree.node_kind(child);
        if !streaming && (*seen_leaf_kinds)[child_kind] == Flag::Raised {
            (TRIE_EMPTY, Flag::Lowered)
        } else {
            let cand = live_or_empty(
                mctx.trie_live,
                kind_lut_get(mctx.branch.by_kind, child_kind),
            );
            if trie_is_empty(cand) == Flag::Raised {
                if !streaming {
                    seen_leaf_kinds.extend([child_kind]);
                }
                (TRIE_EMPTY, Flag::Lowered)
            } else if is_terminal_leaf(mctx.arena, cand) == Flag::Raised {
                if !streaming {
                    seen_leaf_kinds.extend([child_kind]);
                }
                (cand, Flag::Raised)
            } else {
                (cand, Flag::Lowered)
            }
        }
    } else {
        (TRIE_EMPTY, Flag::Lowered)
    };
    let has_sub = trie_is_empty(sub_live) == Flag::Lowered;
    if !has_sub && mctx.any_per_child == Flag::Lowered {
        return;
    }
    let any_needs_facts = mctx.any_per_child == Flag::Raised
        && is_terminal_leaf(mctx.arena, mctx.any_live) == Flag::Lowered;
    let sub_needs_facts = has_sub && sub_is_leaf == Flag::Lowered;
    let (frame_cur, frame_facts, trail_push) = if any_needs_facts || sub_needs_facts {
        (child, tree.node(child), TrailPush::PushFull)
    } else {
        (child, cursor.cur_facts, TrailPush::PushNodeOnly)
    };
    if mctx.any_per_child == Flag::Raised {
        cursor.stack.push(TrieFrame {
            cur: frame_cur,
            cur_facts: frame_facts,
            id: mctx.any_live,
            dedup_gen: mctx.cur_gen,
            non_cap_dedup_gen: mctx.cur_non_cap_gen,
            trail_len: mctx.base_trail_len,
            trail_push,
        });
    }
    if has_sub {
        cursor.stack.push(TrieFrame {
            cur: frame_cur,
            cur_facts: frame_facts,
            id: sub_live,
            dedup_gen: mctx.cur_gen,
            non_cap_dedup_gen: mctx.cur_non_cap_gen,
            trail_len: mctx.base_trail_len,
            trail_push,
        });
    }
}

/// Push live child branches for a multi-valued field, streaming every child when `stream_children` is raised.
#[inline(never)]
fn step_multi_field_children<T>(
    cursor: &mut DispatchCursor<'_, '_, T::Node>,
    tree: &T,
    arena: &[TrieNode],
    trie_live: &[BitWord],
    branch: &FieldBranch<'_>,
    base: usize,
    end: usize,
) where
    T: SyntaxTreeServicePort,
{
    cursor.push_if_live(trie_live, branch.wildcard);
    cursor.push_if_live(trie_live, branch.multi_only);
    let any_live = live_or_empty(trie_live, branch.any_kind);
    let has_any = trie_is_empty(any_live) == Flag::Lowered;
    let streaming = branch.stream_children;
    let any_is_leaf = if has_any && streaming == Flag::Lowered {
        is_terminal_leaf(arena, any_live)
    } else {
        Flag::Lowered
    };
    let any_per_child = if has_any && any_is_leaf == Flag::Lowered {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    let has_by_kind = if matches!(branch.by_kind, KindLut::Empty) {
        Flag::Lowered
    } else {
        Flag::Raised
    };
    if has_any || has_by_kind == Flag::Raised {
        let base_trail_len = cursor.trail.len();
        let cur_gen = cursor.advance_gen(cursor.dedup_gen);
        let cur_non_cap_gen = if streaming == Flag::Raised {
            cursor.non_cap_dedup_gen
        } else {
            cursor.advance_gen(cursor.non_cap_dedup_gen)
        };
        if has_any && any_is_leaf == Flag::Raised {
            cursor.stack.push(TrieFrame {
                cur: cursor.cur,
                cur_facts: cursor.cur_facts,
                id: any_live,
                dedup_gen: cur_gen,
                non_cap_dedup_gen: cur_non_cap_gen,
                trail_len: base_trail_len,
                trail_push: TrailPush::None,
            });
        }
        if has_by_kind == Flag::Raised || any_per_child == Flag::Raised {
            let mctx = MultiFieldCtx {
                arena,
                trie_live,
                branch,
                any_live,
                any_per_child,
                has_by_kind,
                streaming,
                base_trail_len,
                cur_gen,
                cur_non_cap_gen,
            };
            let mut seen_leaf_kinds = KindMask::EMPTY;
            for idx in (base..end).rev() {
                if let Some(&child) = cursor.field_buf.get(idx) {
                    push_multi_field_child(cursor, tree, &mctx, &mut seen_leaf_kinds, child);
                }
            }
        }
    }
    cursor.field_buf.truncate(base);
    cursor.cur_id = TRIE_EMPTY;
}

/// Evaluate a `TrieNode::Field` dispatch node across absent, single, and multi-valued fields.
#[inline]
pub(super) fn step_field_node<T>(
    cursor: &mut DispatchCursor<'_, '_, T::Node>,
    tree: &T,
    arena: &[TrieNode],
    active: ActiveScreenView<'_>,
    branch: &FieldBranch<'_>,
) where
    T: SyntaxTreeServicePort,
{
    let trie_live = active.trie_live;
    if kind_lut_all_dead(active, branch.by_kind) == Flag::Raised
        && trie_is_empty(live_or_empty(trie_live, branch.any_kind)) == Flag::Raised
        && trie_is_empty(live_or_empty(trie_live, branch.absent)) == Flag::Raised
        && trie_is_empty(live_or_empty(trie_live, branch.multi_only)) == Flag::Raised
    {
        cursor.cur_id = live_or_empty(trie_live, branch.wildcard);
        return;
    }
    match tree.field_child(cursor.cur, branch.field) {
        FieldChild::Absent => step_absent_field(cursor, trie_live, branch.absent, branch.wildcard),
        FieldChild::Single(child) => {
            step_single_field_child(cursor, tree, arena, trie_live, child, branch);
        }
        FieldChild::Multiple => {
            let base = cursor.field_buf.len();
            tree.field_children(cursor.cur, branch.field, cursor.field_buf);
            let end = cursor.field_buf.len();
            let count = end - base;
            if count == 0 {
                cursor.field_buf.truncate(base);
                step_absent_field(cursor, trie_live, branch.absent, branch.wildcard);
            } else if count == 1 {
                let single = cursor.field_buf.get(base).copied();
                cursor.field_buf.truncate(base);
                if let Some(child) = single {
                    step_single_field_child(cursor, tree, arena, trie_live, child, branch);
                } else {
                    cursor.cur_id = live_or_empty(trie_live, branch.wildcard);
                }
            } else {
                step_multi_field_children(cursor, tree, arena, trie_live, branch, base, end);
            }
        }
    }
}
