//! `TrieNode::Field` single-child, absent, and multi-valued streaming transition steps.

use super::{DispatchCursor, FieldBranch};
use crate::direct_match::concepts::decision_dag::service::lookup::{
    kind_lut_all_dead, kind_lut_get, live_or_empty, trie_is_empty,
};
use crate::direct_match::concepts::decision_dag::types::{BranchTarget, TrailIndex, TrieFrame};
use crate::direct_match::concepts::screener::types::ActiveScreenView;
use crate::direct_match::concepts::vm_ir::schema::{TRIE_EMPTY, TrieId};
use crate::direct_match::concepts::vm_ir::trie::eval::is_terminal_leaf;
use crate::direct_match::concepts::vm_ir::trie::{KindLut, TrieNode};
use crate::direct_match::schema::{BitWord, DedupGen};
use ryo_language::Flag;
use ryo_language::connection::errors::WalkError;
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
    base_mark: TrailIndex,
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
    trie_live: &[BitWord],
    child: T::Node,
    branch: &FieldBranch<'_>,
) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
{
    let child_kind = tree.node_kind(child);
    let sub_live = live_or_empty(trie_live, kind_lut_get(branch.by_kind, child_kind));
    let any_live = live_or_empty(trie_live, branch.any_kind);
    let has_sub = trie_is_empty(sub_live) == Flag::Lowered;
    let has_any = trie_is_empty(any_live) == Flag::Lowered;
    if has_sub || has_any {
        cursor.push_if_live(trie_live, branch.wildcard);
        cursor.register = cursor.trail.push(child)?;
        if has_sub {
            if has_any {
                cursor.stack.push(TrieFrame {
                    id: any_live,
                    dedup_gen: cursor.dedup_gen,
                    non_cap_dedup_gen: cursor.non_cap_dedup_gen,
                    mark: cursor.trail.mark(),
                    target: BranchTarget::Register(cursor.register),
                });
            }
            cursor.cur_id = sub_live;
        } else {
            cursor.cur_id = any_live;
        }
    } else {
        cursor.cur_id = live_or_empty(trie_live, branch.wildcard);
    }
    Ok(())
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
    let sub_live = if mctx.has_by_kind == Flag::Raised {
        let child_kind = tree.node_kind(child);
        if !streaming && (*seen_leaf_kinds)[child_kind] == Flag::Raised {
            TRIE_EMPTY
        } else {
            let cand = live_or_empty(
                mctx.trie_live,
                kind_lut_get(mctx.branch.by_kind, child_kind),
            );
            if !streaming
                && (trie_is_empty(cand) == Flag::Raised
                    || is_terminal_leaf(mctx.arena, cand) == Flag::Raised)
            {
                seen_leaf_kinds.extend([child_kind]);
            }
            cand
        }
    } else {
        TRIE_EMPTY
    };
    let has_sub = trie_is_empty(sub_live) == Flag::Lowered;
    if !has_sub && mctx.any_per_child == Flag::Lowered {
        return;
    }
    if mctx.any_per_child == Flag::Raised {
        // The kind-specific branch runs first and appends this child.
        // Keep its register live for the sibling branch, including any
        // facts already resolved by that first branch.
        let (mark, target) = if has_sub {
            (
                TrailIndex(mctx.base_mark.0 + 1),
                BranchTarget::Register(mctx.base_mark),
            )
        } else {
            (mctx.base_mark, BranchTarget::Child(child))
        };
        cursor.stack.push(TrieFrame {
            id: mctx.any_live,
            dedup_gen: mctx.cur_gen,
            non_cap_dedup_gen: mctx.cur_non_cap_gen,
            mark,
            target,
        });
    }
    if has_sub {
        cursor.stack.push(TrieFrame {
            id: sub_live,
            dedup_gen: mctx.cur_gen,
            non_cap_dedup_gen: mctx.cur_non_cap_gen,
            mark: mctx.base_mark,
            target: BranchTarget::Child(child),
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
        let base_mark = cursor.trail.mark();
        let cur_gen = cursor.advance_gen(cursor.dedup_gen);
        let cur_non_cap_gen = if streaming == Flag::Raised {
            cursor.non_cap_dedup_gen
        } else {
            cursor.advance_gen(cursor.non_cap_dedup_gen)
        };
        if has_any && any_is_leaf == Flag::Raised {
            cursor.stack.push(TrieFrame {
                id: any_live,
                dedup_gen: cur_gen,
                non_cap_dedup_gen: cur_non_cap_gen,
                mark: base_mark,
                target: BranchTarget::Register(cursor.register),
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
                base_mark,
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
) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
{
    let trie_live = active.trie_live;
    if kind_lut_all_dead(active, branch.by_kind) == Flag::Raised
        && trie_is_empty(live_or_empty(trie_live, branch.any_kind)) == Flag::Raised
        && trie_is_empty(live_or_empty(trie_live, branch.absent)) == Flag::Raised
        && trie_is_empty(live_or_empty(trie_live, branch.multi_only)) == Flag::Raised
    {
        cursor.cur_id = live_or_empty(trie_live, branch.wildcard);
        return Ok(());
    }
    let owner = cursor.trail.node_at(cursor.register)?;
    match tree.field_child(owner, branch.field) {
        FieldChild::Absent => step_absent_field(cursor, trie_live, branch.absent, branch.wildcard),
        FieldChild::Single(child) => {
            step_single_field_child(cursor, tree, trie_live, child, branch)?;
        }
        FieldChild::Multiple => {
            let base = cursor.field_buf.len();
            tree.field_children(owner, branch.field, cursor.field_buf);
            let end = cursor.field_buf.len();
            let count = end - base;
            if count == 0 {
                cursor.field_buf.truncate(base);
                step_absent_field(cursor, trie_live, branch.absent, branch.wildcard);
            } else if count == 1 {
                let single = cursor.field_buf.get(base).copied();
                cursor.field_buf.truncate(base);
                if let Some(child) = single {
                    step_single_field_child(cursor, tree, trie_live, child, branch)?;
                } else {
                    cursor.cur_id = live_or_empty(trie_live, branch.wildcard);
                }
            } else {
                step_multi_field_children(cursor, tree, arena, trie_live, branch, base, end);
            }
        }
    }
    Ok(())
}
