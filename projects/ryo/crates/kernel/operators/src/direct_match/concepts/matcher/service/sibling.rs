//! Unkeyed sibling axis navigation (`after`, `before`, `prev`, `prior`, `next`, `leading`).

use super::super::interface::MatcherServicePort;
use super::super::types::{
    AxisSession, AxisStep, CachedDirectItem, Cand, CandFound, DirectItemsGranularity, MatchFlow,
    VmRun,
};
pub(super) use super::sibling_items::{
    AllTokenItems, DirectItemLookup, NodesOnlyItems, SignificantTokenItems,
    ensure_direct_items_exact, ensure_direct_items_for, fetch_direct_item,
};
use super::{MatcherSessionService, cache, keyed, local, session};
use crate::direct_match::concepts::vm_ir::ops::SibAxisData;
use crate::direct_match::concepts::vm_ir::schema::{AncScope, AxisExec, SibKeyMode};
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

/// Evaluate `prev`/`next` sibling navigation over `line_tokens` for `MatchElement::Line`.
fn exec_line_sibling<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    owner: Cand<T::Node>,
    nav: Navigation,
    mut sess: AxisSession,
) -> Result<MatchFlow, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let target = match (owner, nav) {
        (
            Cand::Token {
                owner: parent, pos, ..
            },
            Navigation::Prev,
        ) => pos.0.checked_sub(1).and_then(|idx| {
            run.step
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
            run.step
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
        session::step_cand(session_svc, run, &mut sess, cand)?
    } else {
        AxisStep::More
    };
    session::finish_axis(session_svc, run, &sess, step_res)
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
pub(super) fn find_owner_item_pos<Owner, T>(
    session_svc: &MatcherSessionService<'_, Owner, T>,
    sidx: Count,
    owner: Cand<T::Node>,
) -> OwnerItemPos
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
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

/// Evaluate single-step `prev`, `next`, or `prior` sibling navigation.
fn exec_adjacent_sibling<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    target: SiblingTarget<T::Node>,
    spec: &SibAxisData,
    mut sess: AxisSession,
) -> Result<MatchFlow, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let one = session_svc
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
        session::step_cand(session_svc, run, &mut sess, cand)?
    } else {
        AxisStep::More
    };
    session::finish_axis(session_svc, run, &sess, res)
}

/// Evaluate reverse-order `CollectLast` scan for `after`/`before` siblings.
fn exec_collect_last_sibling<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    target: SiblingTarget<T::Node>,
    spec: &SibAxisData,
    mut sess: AxisSession,
) -> Result<MatchFlow, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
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
        let DirectItemLookup::Found(item) = fetch_direct_item(
            session_svc,
            run.step,
            target.parent.node,
            target.actual_granularity,
            &mut cur_sidx,
            cursor,
        ) else {
            break;
        };
        if let CandFound::Found(cand) = item.into_cand(target.parent, spec.element)
            && local::cand_matches_kind(cand, &spec.kinds) == Flag::Raised
        {
            step_res = session::step_cand(session_svc, run, &mut sess, cand)?;
            if step_res != AxisStep::More || sess.has_hit() == Flag::Raised {
                break;
            }
        }
    }
    session::finish_axis(session_svc, run, &sess, step_res)
}

/// Evaluate range sibling scan (`after`, `before`, `leading`) directly over cached items (zero copy).
fn exec_range_sibling<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    target: SiblingTarget<T::Node>,
    spec: &SibAxisData,
    mut sess: AxisSession,
) -> Result<MatchFlow, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let (lo, hi) = match spec.nav {
        Navigation::After => (0_usize, target.pos),
        Navigation::Before => (target.pos + 1, target.len),
        Navigation::Leading => {
            let mut start = target.pos;
            if let Some(slot) = session_svc.state.direct_items.slots.get(target.sidx.0) {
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
        let DirectItemLookup::Found(item) = fetch_direct_item(
            session_svc,
            run.step,
            target.parent.node,
            target.actual_granularity,
            &mut cur_sidx,
            cursor,
        ) else {
            break;
        };
        if let CandFound::Found(cand) = item.into_cand(target.parent, spec.element)
            && local::cand_matches_kind(cand, &spec.kinds) == Flag::Raised
        {
            step_res = session::step_cand(session_svc, run, &mut sess, cand)?;
            if step_res != AxisStep::More {
                break;
            }
        }
    }
    session::finish_axis(session_svc, run, &sess, step_res)
}

/// Execute a sibling or keyed-child axis step.
pub(super) fn exec_sibling_axis<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    owner: Cand<T::Node>,
    spec: &SibAxisData,
    sess: AxisSession,
) -> Result<MatchFlow, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    if spec.element == MatchElement::Line {
        return exec_line_sibling(session_svc, run, owner, spec.nav, sess);
    }
    let is_child_nav = matches!(spec.nav, Navigation::Field(_) | Navigation::Child);
    let ParentLookup::Found(parent) = (if is_child_nav {
        resolve_child_nav_parent(owner)
    } else {
        resolve_sibling_owner_parent(run, owner)
    }) else {
        return session::finish_axis(session_svc, run, &sess, AxisStep::More);
    };
    let (sidx, fallback_granularity) = if is_child_nav {
        (
            ensure_direct_items_for::<NodesOnlyItems, _, _>(session_svc, run.step, parent.node),
            DirectItemsGranularity::NodesOnly,
        )
    } else if matches!(
        spec.nav,
        Navigation::Prev | Navigation::Next | Navigation::Leading
    ) || (spec.element != MatchElement::Node && spec.nav != Navigation::Prior)
        || matches!(owner, Cand::Token { .. })
    {
        (
            ensure_direct_items_for::<AllTokenItems, _, _>(session_svc, run.step, parent.node),
            DirectItemsGranularity::AllTokens,
        )
    } else if spec.nav == Navigation::Prior {
        (
            ensure_direct_items_for::<SignificantTokenItems, _, _>(
                session_svc,
                run.step,
                parent.node,
            ),
            DirectItemsGranularity::SignificantTokens,
        )
    } else {
        (
            ensure_direct_items_for::<NodesOnlyItems, _, _>(session_svc, run.step, parent.node),
            DirectItemsGranularity::NodesOnly,
        )
    };
    if is_child_nav {
        if spec.anc == AncScope::Track {
            run.step.extra_ancestors.push(parent);
            cache::anc_counts_add_kind(
                &mut session_svc.state.anc_query_counts,
                run.anc_count_queries,
                parent.kind,
            )?;
        }
        let res = keyed::eval_keyed(session_svc, run, parent, sidx, Count(0), spec, sess);
        if spec.anc == AncScope::Track {
            let popped = run.step.extra_ancestors.pop();
            debug_assert!(popped.is_some(), "tracked ancestor frame must be popped");
            cache::anc_counts_sub_kind(
                &mut session_svc.state.anc_query_counts,
                run.anc_count_queries,
                parent.kind,
            );
        }
        return res;
    }
    let OwnerItemPos::Found { pos, len } = find_owner_item_pos(session_svc, sidx, owner) else {
        return session::finish_axis(session_svc, run, &sess, AxisStep::More);
    };
    if (spec.nav == Navigation::After && pos == 0)
        || (spec.nav == Navigation::Before && pos + 1 >= len)
    {
        return session::finish_axis(session_svc, run, &sess, AxisStep::More);
    }
    if matches!(spec.nav, Navigation::After | Navigation::Before)
        && !matches!(spec.key_mode, SibKeyMode::Unkeyed)
    {
        return keyed::eval_keyed(session_svc, run, parent, sidx, Count(pos), spec, sess);
    }
    let actual_granularity = session_svc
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
        return exec_adjacent_sibling(session_svc, run, target, spec, sess);
    }
    if sess.exec() == AxisExec::CollectLast
        && matches!(spec.nav, Navigation::After | Navigation::Before)
    {
        return exec_collect_last_sibling(session_svc, run, target, spec, sess);
    }
    exec_range_sibling(session_svc, run, target, spec, sess)
}
