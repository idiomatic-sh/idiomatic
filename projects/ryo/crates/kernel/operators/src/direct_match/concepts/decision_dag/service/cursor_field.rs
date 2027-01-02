//! `TrieNode::Field` single-child, absent, and multi-valued streaming transition steps.

use super::super::interface::DecisionDagServicePort;
use super::super::types::{
    BranchTarget, ChildBufSlice, FieldBranch, MultiFieldCtx, TrailIndex, TrieFrame,
};
use super::{DecisionDagSessionService, trie_eval};
use crate::direct_match::concepts::screener::types::ActiveScreenView;
use crate::direct_match::concepts::vm_ir::schema::{BitWord, TRIE_EMPTY, TrieId};
use crate::direct_match::concepts::vm_trie::schema::{KindLut, TrieNode};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{EMPTY_KIND_MASK, FieldChild, KindMask};
use ryo_language::{Count, Flag};

impl<Owner, T> DecisionDagSessionService<'_, Owner, T>
where
    Owner: DecisionDagServicePort,
    T: SyntaxTreeServicePort,
{
    /// Advance cursor for an absent field, avoiding stack push/pop when `absent` is dead.
    #[inline]
    fn step_absent_field(&mut self, trie_live: &[BitWord], absent: TrieId, wildcard: TrieId) {
        let absent_live = trie_eval::live_or_empty(trie_live, absent);
        if trie_eval::trie_is_empty(absent_live) == Flag::Lowered {
            self.push_if_live(trie_live, wildcard);
            self.cur_id = absent_live;
        } else {
            self.cur_id = trie_eval::live_or_empty(trie_live, wildcard);
        }
    }

    /// Descend into a single resolved field child node, binding it onto `self.trail`.
    #[inline]
    fn step_single_field_child(
        &mut self,
        trie_live: &[BitWord],
        child: T::Node,
        branch: &FieldBranch<'_>,
    ) -> Result<(), WalkError> {
        let child_kind = self.tree.node_kind(child);
        let sub_live = trie_eval::live_or_empty(
            trie_live,
            trie_eval::kind_lut_get(branch.by_kind, child_kind),
        );
        let any_live = trie_eval::live_or_empty(trie_live, branch.any_kind);
        let has_sub = trie_eval::trie_is_empty(sub_live) == Flag::Lowered;
        let has_any = trie_eval::trie_is_empty(any_live) == Flag::Lowered;
        if has_sub || has_any {
            self.push_if_live(trie_live, branch.wildcard);
            self.register = self.trail.push(child)?;
            if has_sub {
                if has_any {
                    self.stack.push(TrieFrame {
                        id: any_live,
                        dedup_gen: self.dedup_gen,
                        non_cap_dedup_gen: self.non_cap_dedup_gen,
                        mark: self.trail.mark(),
                        target: BranchTarget::Register(self.register),
                    });
                }
                self.cur_id = sub_live;
            } else {
                self.cur_id = any_live;
            }
        } else {
            self.cur_id = trie_eval::live_or_empty(trie_live, branch.wildcard);
        }
        Ok(())
    }

    /// Inspect one child inside a multi-valued field and push its matching continuation frame(s).
    #[inline]
    fn push_multi_field_child(
        &mut self,
        mctx: &MultiFieldCtx<'_>,
        seen_leaf_kinds: &mut KindMask,
        child: T::Node,
    ) {
        let streaming = mctx.streaming == Flag::Raised;
        let sub_live = if mctx.has_by_kind == Flag::Raised {
            let child_kind = self.tree.node_kind(child);
            if !streaming && (*seen_leaf_kinds)[child_kind] == Flag::Raised {
                TRIE_EMPTY
            } else {
                let cand = trie_eval::live_or_empty(
                    mctx.trie_live,
                    trie_eval::kind_lut_get(mctx.branch.by_kind, child_kind),
                );
                if !streaming
                    && (trie_eval::trie_is_empty(cand) == Flag::Raised
                        || trie_eval::is_terminal_leaf(mctx.arena, cand) == Flag::Raised)
                {
                    seen_leaf_kinds.extend([child_kind]);
                }
                cand
            }
        } else {
            TRIE_EMPTY
        };
        let has_sub = trie_eval::trie_is_empty(sub_live) == Flag::Lowered;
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
            self.stack.push(TrieFrame {
                id: mctx.any_live,
                dedup_gen: mctx.cur_gen,
                non_cap_dedup_gen: mctx.cur_non_cap_gen,
                mark,
                target,
            });
        }
        if has_sub {
            self.stack.push(TrieFrame {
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
    fn step_multi_field_children(
        &mut self,
        arena: &[TrieNode],
        trie_live: &[BitWord],
        branch: &FieldBranch<'_>,
        range: ChildBufSlice,
    ) {
        self.push_if_live(trie_live, branch.wildcard);
        self.push_if_live(trie_live, branch.multi_only);
        let any_live = trie_eval::live_or_empty(trie_live, branch.any_kind);
        let has_any = trie_eval::trie_is_empty(any_live) == Flag::Lowered;
        let streaming = branch.stream_children;
        let any_is_leaf = if has_any && streaming == Flag::Lowered {
            trie_eval::is_terminal_leaf(arena, any_live)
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
            let base_mark = self.trail.mark();
            let cur_gen = self.advance_gen(self.dedup_gen);
            let cur_non_cap_gen = if streaming == Flag::Raised {
                self.non_cap_dedup_gen
            } else {
                self.advance_gen(self.non_cap_dedup_gen)
            };
            if has_any && any_is_leaf == Flag::Raised {
                self.stack.push(TrieFrame {
                    id: any_live,
                    dedup_gen: cur_gen,
                    non_cap_dedup_gen: cur_non_cap_gen,
                    mark: base_mark,
                    target: BranchTarget::Register(self.register),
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
                let mut seen_leaf_kinds = EMPTY_KIND_MASK;
                for idx in (range.base.0..range.end.0).rev() {
                    if let Some(&child) = self.field_buf.0.get(idx) {
                        self.push_multi_field_child(&mctx, &mut seen_leaf_kinds, child);
                    }
                }
            }
        }
        self.field_buf.0.truncate(range.base.0);
        self.cur_id = TRIE_EMPTY;
    }

    /// Evaluate a `TrieNode::Field` dispatch node across absent, single, and multi-valued fields.
    #[inline]
    pub(super) fn step_field_node(
        &mut self,
        arena: &[TrieNode],
        active: ActiveScreenView<'_>,
        branch: &FieldBranch<'_>,
    ) -> Result<(), WalkError> {
        let trie_live = active.trie_live;
        if trie_eval::kind_lut_all_dead(active.admitted_bits, trie_live, branch.by_kind)
            == Flag::Raised
            && trie_eval::trie_is_empty(trie_eval::live_or_empty(trie_live, branch.any_kind))
                == Flag::Raised
            && trie_eval::trie_is_empty(trie_eval::live_or_empty(trie_live, branch.absent))
                == Flag::Raised
            && trie_eval::trie_is_empty(trie_eval::live_or_empty(trie_live, branch.multi_only))
                == Flag::Raised
        {
            self.cur_id = trie_eval::live_or_empty(trie_live, branch.wildcard);
            return Ok(());
        }
        let owner = self.trail.node_at(self.register)?;
        match self.tree.field_child(owner, branch.field) {
            FieldChild::Absent => {
                self.step_absent_field(trie_live, branch.absent, branch.wildcard);
            }
            FieldChild::Single(child) => {
                self.step_single_field_child(trie_live, child, branch)?;
            }
            FieldChild::Multiple => {
                let base = self.field_buf.0.len();
                self.tree
                    .field_children(owner, branch.field, &mut self.field_buf);
                let end = self.field_buf.0.len();
                let count = end - base;
                if count == 0 {
                    self.field_buf.0.truncate(base);
                    self.step_absent_field(trie_live, branch.absent, branch.wildcard);
                } else if count == 1 {
                    let single = self.field_buf.0.get(base).copied();
                    self.field_buf.0.truncate(base);
                    if let Some(child) = single {
                        self.step_single_field_child(trie_live, child, branch)?;
                    } else {
                        self.cur_id = trie_eval::live_or_empty(trie_live, branch.wildcard);
                    }
                } else {
                    self.step_multi_field_children(
                        arena,
                        trie_live,
                        branch,
                        ChildBufSlice {
                            base: Count(base),
                            end: Count(end),
                        },
                    );
                }
            }
        }
        Ok(())
    }
}
