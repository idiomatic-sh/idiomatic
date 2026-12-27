//! Unkeyed sibling axis navigation (`after`, `before`, `prev`, `prior`, `next`, `leading`).

use super::super::interface::MatcherServicePort;
use super::super::types::{
    AxisEval, AxisStep, CachedDirectItem, Cand, CandFound, DirectItemsGranularity, MatchFlow, VmRun,
};
pub(super) use super::sibling_items::{
    AllTokenItems, DirectItemLookup, NodesOnlyItems, SignificantTokenItems,
};
use super::{MatcherSessionService, cache, local};
use crate::direct_match::concepts::vm_ir::ops::SibAxisData;
use crate::direct_match::concepts::vm_ir::schema::{AncScope, AxisExec, SibKeyMode};
use crate::direct_match::schema::MatcherObserver;
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::{Count, Flag};
use ryo_plan::pattern_plan::types::{MatchElement, Navigation};

/// Outcome of locating the enclosing parent frame for a sibling or child-keyed axis.
#[derive(Clone, Copy)]
enum ParentLookup<Node> {
    /// No parent frame exists (e.g., root node or token owner on child nav).
    Absent,
    /// Enclosing parent AST node frame.
    Found(AncestorFrame<Node>),
}

/// Outcome of locating `owner` inside its parent's cached direct-items list.
#[derive(Clone, Copy)]
pub(super) enum OwnerItemPos {
    /// Owner item was not found in the parent's direct-items slice.
    Absent,
    /// Zero-based position and total list length.
    Found {
        /// Zero-based index of `owner`.
        pos: usize,
        /// Total length of the parent's direct-items list.
        len: usize,
    },
}

/// Bundled sibling slice location for unkeyed sibling scan helpers.
#[derive(Clone, Copy)]
struct SiblingTarget<Node> {
    /// Enclosing parent AST node frame.
    parent: AncestorFrame<Node>,
    /// Slot index in `DirectItemsCache`.
    sidx: Count,
    /// Zero-based position of `owner` inside the cached items slice.
    pos: usize,
    /// Total length of the cached items slice.
    len: usize,
    /// Exact cached direct-items granularity for index-preserving cache re-validation.
    actual_granularity: DirectItemsGranularity,
}

/// Resolve the parent AST node owning a keyed-child list (`owner` itself).
const fn resolve_child_nav_parent<Node>(owner: Cand<Node>) -> ParentLookup<Node>
where
    Node: Copy,
{
    match owner {
        Cand::Node { node, facts, .. } => ParentLookup::Found(AncestorFrame {
            node,
            kind: facts.kind,
        }),
        Cand::Token { .. } => ParentLookup::Absent,
    }
}

/// Resolve the enclosing parent AST node owning the sibling list containing `owner`.
fn resolve_sibling_owner_parent<Node>(
    run: &VmRun<'_, '_, Node>,
    owner: Cand<Node>,
) -> ParentLookup<Node>
where
    Node: Copy,
{
    match owner {
        Cand::Token {
            owner: token_owner, ..
        } => ParentLookup::Found(token_owner),
        Cand::Node { .. } => match run
            .step
            .extra_ancestors
            .last()
            .or_else(|| run.step.base_ancestors.last())
            .copied()
        {
            Some(parent) => ParentLookup::Found(parent),
            None => ParentLookup::Absent,
        },
    }
}

/// Locate `owner` inside the cached direct-items slot `sidx`.
pub(super) fn find_owner_item_pos<Owner, T, O>(
    session_svc: &MatcherSessionService<'_, Owner, T, O>,
    sidx: Count,
    owner: Cand<T::Node>,
) -> OwnerItemPos
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
    O: MatcherObserver,
{
    let Some(slot) = session_svc.state.direct_items.slots.get(sidx.0) else {
        return OwnerItemPos::Absent;
    };
    let items = &slot.items;
    let matches_owner = |item: CachedDirectItem<T::Node>| match (item, owner) {
        (CachedDirectItem::Node { node: lhs, .. }, Cand::Node { node: rhs, .. }) => lhs == rhs,
        (
            CachedDirectItem::Token {
                token: lhs,
                idx: lhs_idx,
            },
            Cand::Token {
                token: rhs,
                pos: rhs_pos,
                ..
            },
        ) => {
            lhs.span == rhs.span
                && lhs.kind == rhs.kind
                && (lhs.span.start < lhs.span.end || lhs_idx == rhs_pos)
        }
        (
            CachedDirectItem::Node { .. } | CachedDirectItem::Token { .. },
            Cand::Node { .. } | Cand::Token { .. },
        ) => false,
    };
    let found = if slot.sorted_by_start == Flag::Raised {
        let start = owner.span().start;
        let lo = items.partition_point(|item| item.start_offset() < start);
        items.get(lo..).and_then(|tail| {
            tail.iter()
                .take_while(|item| item.start_offset() == start)
                .position(|&item| matches_owner(item))
                .map(|off| lo + off)
        })
    } else {
        items.iter().position(|&item| matches_owner(item))
    };
    match found {
        Some(pos) => OwnerItemPos::Found {
            pos,
            len: items.len(),
        },
        None => OwnerItemPos::Absent,
    }
}

/// Borrowed execution stage for `sibling.rs`.
pub(super) struct SiblingStage<'m, S> {
    /// Borrowed matcher session service.
    pub(super) svc: &'m mut S,
}

impl<Owner, T, O> SiblingStage<'_, MatcherSessionService<'_, Owner, T, O>>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
    O: MatcherObserver,
{
    /// Evaluate `prev`/`next` sibling navigation over `line_tokens` for `MatchElement::Line`.
    fn exec_line_sibling(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        owner: Cand<T::Node>,
        nav: Navigation,
    ) -> Result<MatchFlow, WalkError> {
        let target = match (owner, nav) {
            (
                Cand::Token {
                    owner: parent, pos, ..
                },
                Navigation::Prev,
            ) => pos.0.checked_sub(1).and_then(|idx| {
                axis.run
                    .step
                    .line_tokens
                    .get(idx)
                    .copied()
                    .map(|tok| Cand::Token {
                        owner: parent,
                        token: tok,
                        fi: Count(idx),
                        pos: Count(idx),
                    })
            }),
            (
                Cand::Token {
                    owner: parent, pos, ..
                },
                Navigation::Next,
            ) => {
                let idx = pos.0 + 1;
                axis.run
                    .step
                    .line_tokens
                    .get(idx)
                    .copied()
                    .map(|tok| Cand::Token {
                        owner: parent,
                        token: tok,
                        fi: Count(idx),
                        pos: Count(idx),
                    })
            }
            (
                Cand::Node { .. } | Cand::Token { .. },
                Navigation::Field(_)
                | Navigation::Child
                | Navigation::Descendant
                | Navigation::Nearest
                | Navigation::Parent
                | Navigation::Ancestor
                | Navigation::After
                | Navigation::Before
                | Navigation::Prev
                | Navigation::Prior
                | Navigation::Leading
                | Navigation::Next
                | Navigation::Declaration
                | Navigation::Shadowed,
            ) => None,
        };
        let step_res = if let Some(cand) = target {
            super::session::SessionStage { svc: self.svc }.step_cand(axis, cand)?
        } else {
            AxisStep::More
        };
        super::session::SessionStage { svc: self.svc }.finish_axis(axis, step_res)
    }

    /// Evaluate single-step `prev`, `next`, or `prior` sibling navigation.
    fn exec_adjacent_sibling(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        target: SiblingTarget<T::Node>,
        spec: &SibAxisData,
    ) -> Result<MatchFlow, WalkError> {
        let one = self
            .svc
            .state
            .direct_items
            .slots
            .get(target.sidx.0)
            .and_then(|slot| match spec.nav {
                Navigation::Prev => {
                    let idx = target.pos.checked_sub(1)?;
                    slot.items.get(idx).copied()
                }
                Navigation::Next => slot.items.get(target.pos + 1).copied(),
                Navigation::Prior => {
                    let prefix = slot.items.get(..target.pos)?;
                    prefix
                        .iter()
                        .rev()
                        .find(|item| item.is_significant() == Flag::Raised)
                        .copied()
                }
                Navigation::Field(_)
                | Navigation::Child
                | Navigation::Descendant
                | Navigation::Nearest
                | Navigation::Parent
                | Navigation::Ancestor
                | Navigation::After
                | Navigation::Before
                | Navigation::Leading
                | Navigation::Declaration
                | Navigation::Shadowed => None,
            });
        let res = if let Some(item) = one
            && let CandFound::Found(cand) = item.into_cand(target.parent, spec.element)
            && local::cand_matches_kind(cand, &spec.kinds) == Flag::Raised
        {
            super::session::SessionStage { svc: self.svc }.step_cand(axis, cand)?
        } else {
            AxisStep::More
        };
        super::session::SessionStage { svc: self.svc }.finish_axis(axis, res)
    }

    /// Evaluate reverse-order `CollectLast` scan for `after`/`before` siblings.
    fn exec_collect_last_sibling(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        target: SiblingTarget<T::Node>,
        spec: &SibAxisData,
    ) -> Result<MatchFlow, WalkError> {
        let (lo, mut cursor) = match spec.nav {
            Navigation::After => (0_usize, target.pos),
            Navigation::Before => (target.pos + 1, target.len),
            Navigation::Field(_)
            | Navigation::Child
            | Navigation::Descendant
            | Navigation::Nearest
            | Navigation::Parent
            | Navigation::Ancestor
            | Navigation::Prev
            | Navigation::Prior
            | Navigation::Leading
            | Navigation::Next
            | Navigation::Declaration
            | Navigation::Shadowed => (0_usize, 0_usize),
        };
        let mut cur_sidx = target.sidx;
        let mut step_res = AxisStep::More;
        while cursor > lo {
            cursor -= 1;
            let (lookup, next_sidx) = super::sibling_items::SiblingItemsStage { svc: self.svc }
                .fetch_direct_item(
                    axis.run.step,
                    target.parent.node,
                    target.actual_granularity,
                    cur_sidx,
                    cursor,
                );
            cur_sidx = next_sidx;
            let DirectItemLookup::Found(item) = lookup else {
                break;
            };
            if let CandFound::Found(cand) = item.into_cand(target.parent, spec.element)
                && local::cand_matches_kind(cand, &spec.kinds) == Flag::Raised
            {
                step_res = super::session::SessionStage { svc: self.svc }.step_cand(axis, cand)?;
                if step_res != AxisStep::More || axis.sess.has_hit() == Flag::Raised {
                    break;
                }
            }
        }
        super::session::SessionStage { svc: self.svc }.finish_axis(axis, step_res)
    }

    /// Evaluate range sibling scan (`after`, `before`, `leading`) directly over cached items (zero copy).
    fn exec_range_sibling(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        target: SiblingTarget<T::Node>,
        spec: &SibAxisData,
    ) -> Result<MatchFlow, WalkError> {
        let (lo, hi) = match spec.nav {
            Navigation::After => (0_usize, target.pos),
            Navigation::Before => (target.pos + 1, target.len),
            Navigation::Leading => {
                let mut start = target.pos;
                if let Some(slot) = self.svc.state.direct_items.slots.get(target.sidx.0) {
                    while start > 0
                        && slot
                            .items
                            .get(start - 1)
                            .is_some_and(|item| item.is_significant() == Flag::Lowered)
                    {
                        start -= 1;
                    }
                }
                (start, target.pos)
            }
            Navigation::Field(_)
            | Navigation::Child
            | Navigation::Descendant
            | Navigation::Nearest
            | Navigation::Parent
            | Navigation::Ancestor
            | Navigation::Prev
            | Navigation::Prior
            | Navigation::Next
            | Navigation::Declaration
            | Navigation::Shadowed => (0_usize, 0_usize),
        };
        let mut cur_sidx = target.sidx;
        let mut step_res = AxisStep::More;
        for cursor in lo..hi {
            let (lookup, next_sidx) = super::sibling_items::SiblingItemsStage { svc: self.svc }
                .fetch_direct_item(
                    axis.run.step,
                    target.parent.node,
                    target.actual_granularity,
                    cur_sidx,
                    cursor,
                );
            cur_sidx = next_sidx;
            let DirectItemLookup::Found(item) = lookup else {
                break;
            };
            if let CandFound::Found(cand) = item.into_cand(target.parent, spec.element)
                && local::cand_matches_kind(cand, &spec.kinds) == Flag::Raised
            {
                step_res = super::session::SessionStage { svc: self.svc }.step_cand(axis, cand)?;
                if step_res != AxisStep::More {
                    break;
                }
            }
        }
        super::session::SessionStage { svc: self.svc }.finish_axis(axis, step_res)
    }

    /// Execute a keyed child/field axis while tracking `parent` as an ancestor when requested.
    fn exec_keyed_child_nav(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        parent: AncestorFrame<T::Node>,
        sidx: Count,
        spec: &SibAxisData,
    ) -> Result<MatchFlow, WalkError> {
        if spec.anc == AncScope::Track {
            axis.run.step.extra_ancestors.push(parent);
            cache::anc_counts_add_kind(
                &mut self.svc.state.anc_query_counts,
                axis.run.anc_count_queries,
                parent.kind,
            )?;
        }
        let res = super::keyed::KeyedStage { svc: self.svc }.eval_keyed(
            axis,
            parent,
            sidx,
            Count(0),
            spec,
        );
        if spec.anc == AncScope::Track {
            let popped = axis.run.step.extra_ancestors.pop();
            debug_assert!(popped.is_some(), "tracked ancestor frame must be popped");
            let sub_res = cache::anc_counts_sub_kind(
                &mut self.svc.state.anc_query_counts,
                axis.run.anc_count_queries,
                parent.kind,
            );
            let flow = res?;
            sub_res?;
            return Ok(flow);
        }
        res
    }

    /// Execute a sibling or keyed-child axis step.
    pub(super) fn exec_sibling_axis(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        owner: Cand<T::Node>,
        spec: &SibAxisData,
    ) -> Result<MatchFlow, WalkError> {
        if spec.element == MatchElement::Line {
            return self.exec_line_sibling(axis, owner, spec.nav);
        }
        let is_child_nav = matches!(spec.nav, Navigation::Field(_) | Navigation::Child);
        let ParentLookup::Found(parent) = (if is_child_nav {
            resolve_child_nav_parent(owner)
        } else {
            resolve_sibling_owner_parent(axis.run, owner)
        }) else {
            return super::session::SessionStage { svc: self.svc }
                .finish_axis(axis, AxisStep::More);
        };
        let (sidx, fallback_granularity) = if is_child_nav {
            (
                super::sibling_items::SiblingItemsStage { svc: self.svc }
                    .ensure_direct_items_for::<NodesOnlyItems>(axis.run.step, parent.node),
                DirectItemsGranularity::NodesOnly,
            )
        } else if matches!(
            spec.nav,
            Navigation::Prev | Navigation::Next | Navigation::Leading
        ) || (spec.element != MatchElement::Node && spec.nav != Navigation::Prior)
            || matches!(owner, Cand::Token { .. })
        {
            (
                super::sibling_items::SiblingItemsStage { svc: self.svc }
                    .ensure_direct_items_for::<AllTokenItems>(axis.run.step, parent.node),
                DirectItemsGranularity::AllTokens,
            )
        } else if spec.nav == Navigation::Prior {
            (
                super::sibling_items::SiblingItemsStage { svc: self.svc }
                    .ensure_direct_items_for::<SignificantTokenItems>(axis.run.step, parent.node),
                DirectItemsGranularity::SignificantTokens,
            )
        } else {
            (
                super::sibling_items::SiblingItemsStage { svc: self.svc }
                    .ensure_direct_items_for::<NodesOnlyItems>(axis.run.step, parent.node),
                DirectItemsGranularity::NodesOnly,
            )
        };
        if is_child_nav {
            return self.exec_keyed_child_nav(axis, parent, sidx, spec);
        }
        let OwnerItemPos::Found { pos, len } = find_owner_item_pos(self.svc, sidx, owner) else {
            return super::session::SessionStage { svc: self.svc }
                .finish_axis(axis, AxisStep::More);
        };
        if (spec.nav == Navigation::After && pos == 0)
            || (spec.nav == Navigation::Before && pos + 1 >= len)
        {
            return super::session::SessionStage { svc: self.svc }
                .finish_axis(axis, AxisStep::More);
        }
        if matches!(spec.nav, Navigation::After | Navigation::Before)
            && !matches!(spec.key_mode, SibKeyMode::Unkeyed)
        {
            return super::keyed::KeyedStage { svc: self.svc }.eval_keyed(
                axis,
                parent,
                sidx,
                Count(pos),
                spec,
            );
        }
        let actual_granularity = self
            .svc
            .state
            .direct_items
            .slots
            .get(sidx.0)
            .map_or(fallback_granularity, |slot| slot.granularity);
        let target = SiblingTarget {
            parent,
            sidx,
            pos,
            len,
            actual_granularity,
        };
        if matches!(
            spec.nav,
            Navigation::Prev | Navigation::Next | Navigation::Prior
        ) {
            return self.exec_adjacent_sibling(axis, target, spec);
        }
        if axis.sess.exec() == AxisExec::CollectLast
            && matches!(spec.nav, Navigation::After | Navigation::Before)
        {
            return self.exec_collect_last_sibling(axis, target, spec);
        }
        self.exec_range_sibling(axis, target, spec)
    }
}
