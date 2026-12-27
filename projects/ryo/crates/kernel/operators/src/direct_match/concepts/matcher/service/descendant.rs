//! Descendant (`contains`) axis adapter with grammar `skip_mask`, `Outside` stops, and needle pre-filters.

use super::super::constants::UNRESOLVED_FI;
use super::super::interface::MatcherServicePort;
use super::super::types::{
    AncDelta, AxisSession, AxisStep, Cand, DescCtx, DescWorkItem, MatchFlow, SlotLookup, VmRun,
};
use super::{MatcherSessionService, axes, cache, descendant_keyed, local, session};
use crate::direct_match::concepts::vm_ir::ops::{DescAxisData, DescLowerBound, DescUpperBound};
use crate::direct_match::concepts::vm_ir::schema::{DynNeedleTarget, NeedleSlot, SibKeyMode};
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{NodeFacts, TokenSelection};
use ryo_language::{ByteSpan, Count, Flag, KindBits, Offset};
use ryo_plan::pattern_plan::types::MatchElement;

/// Resolved byte-offset window pruning descendant traversal.
#[derive(Clone, Copy)]
enum DescBounds {
    /// Window is unsatisfiable (empty); skip descent entirely.
    Empty,
    /// Valid inclusive `[min_end_req, max_start_allowed]` pruning window.
    Window {
        /// Minimum allowed `span.end` byte offset.
        min_end_req: u32,
        /// Maximum allowed `span.start` byte offset.
        max_start_allowed: u32,
    },
}

/// Return `Flag::Raised` when `stops` is non-empty and contains `kind`.
#[inline]
pub(super) fn stops_contain(stops: &[KindBits], kind: KindBits) -> Flag {
    if !stops.is_empty() && stops.contains(&kind) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Release `desc_stack` back to `stack_base` without freeing intra-file capacity.
#[inline]
pub(super) fn release_desc_stack<Node>(stack: &mut Vec<DescWorkItem<Node>>, stack_base: usize) {
    stack.truncate(stack_base);
}

/// Push direct children of `node` onto `desc_stack` in reverse order for exact preorder traversal.
#[inline]
pub(super) fn push_children_reversed<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    node: T::Node,
) where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let node_base = session_svc.state.nodes_buf.len();
    session_svc
        .tree
        .children(node, &mut session_svc.state.nodes_buf);
    let node_end = session_svc.state.nodes_buf.len();
    if let Some(children) = session_svc.state.nodes_buf.get(node_base..node_end) {
        session_svc
            .state
            .desc_stack
            .extend(children.iter().rev().copied().map(DescWorkItem::Visit));
    }
    session_svc.state.nodes_buf.truncate(node_base);
}

/// Evaluate direct lexical tokens of `owner_frame` during descendant DFS.
fn desc_dfs_tokens<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    owner_frame: AncestorFrame<T::Node>,
    dctx: &DescCtx<'_>,
    sess: &mut AxisSession,
) -> Result<AxisStep, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let tok_base = axes::load_toks(session_svc, run.step, owner_frame.node, dctx.selection).0;
    let tok_end = session_svc.state.toks_buf.len();
    let mut step_out = AxisStep::More;
    for idx in tok_base..tok_end {
        let Some(&tok) = session_svc.state.toks_buf.get(idx) else {
            break;
        };
        if tok.span.end.0 < dctx.min_end_req || tok.span.start.0 > dctx.max_start_allowed {
            continue;
        }
        if local::kind_filter_matches(dctx.kinds, tok.kind) == Flag::Lowered {
            continue;
        }
        let res = session::step_cand(
            session_svc,
            run,
            sess,
            Cand::Token {
                owner: owner_frame,
                token: tok,
                fi: Count(idx - tok_base),
                pos: Count(idx - tok_base),
            },
        )?;
        if res != AxisStep::More {
            step_out = res;
            break;
        }
    }
    session_svc.state.toks_buf.truncate(tok_base);
    Ok(step_out)
}

/// Inspect one strict descendant node when matching `MatchElement::Node` only.
#[inline]
fn desc_visit_node_only<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    child: T::Node,
    dctx: &DescCtx<'_>,
    sess: &mut AxisSession,
) -> Result<AxisStep, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let child_kind = session_svc.tree.node_kind(child);
    if stops_contain(dctx.stops, child_kind) == Flag::Raised {
        return Ok(AxisStep::More);
    }
    let child_leaf = session_svc.tree.is_leaf(child);
    if child_leaf == Flag::Raised || dctx.skip_mask[child_kind] == Flag::Raised {
        if local::kind_filter_matches(dctx.kinds, child_kind) == Flag::Raised {
            let child_facts = session_svc.tree.node(child);
            if child_facts.span.end.0 < dctx.min_end_req
                || child_facts.span.start.0 > dctx.max_start_allowed
            {
                return Ok(AxisStep::More);
            }
            return session::step_cand(
                session_svc,
                run,
                sess,
                Cand::Node {
                    node: child,
                    facts: child_facts,
                    fi: UNRESOLVED_FI,
                },
            );
        }
        return Ok(AxisStep::More);
    }
    let child_facts = session_svc.tree.node(child);
    if child_facts.span.end.0 < dctx.min_end_req
        || child_facts.span.start.0 > dctx.max_start_allowed
    {
        return Ok(AxisStep::More);
    }
    if local::kind_filter_matches(dctx.kinds, child_facts.kind) == Flag::Raised {
        let res = session::step_cand(
            session_svc,
            run,
            sess,
            Cand::Node {
                node: child,
                facts: child_facts,
                fi: UNRESOLVED_FI,
            },
        )?;
        if res != AxisStep::More {
            return Ok(res);
        }
    }
    run.step.extra_ancestors.push(AncestorFrame {
        node: child,
        kind: child_facts.kind,
    });
    cache::anc_counts_add_kind(
        &mut session_svc.state.anc_query_counts,
        run.anc_count_queries,
        child_facts.kind,
    )?;
    session_svc.state.desc_stack.push(DescWorkItem::Leave);
    push_children_reversed(session_svc, child);
    Ok(AxisStep::More)
}

/// Inspect one strict descendant node when matching tokens or mixed elements.
#[inline]
fn desc_visit_mixed<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    child: T::Node,
    dctx: &DescCtx<'_>,
    sess: &mut AxisSession,
) -> Result<AxisStep, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let child_facts = session_svc.tree.node(child);
    if child_facts.span.end.0 < dctx.min_end_req
        || child_facts.span.start.0 > dctx.max_start_allowed
    {
        return Ok(AxisStep::More);
    }
    if stops_contain(dctx.stops, child_facts.kind) == Flag::Raised {
        return Ok(AxisStep::More);
    }
    if dctx.element != MatchElement::Token
        && local::kind_filter_matches(dctx.kinds, child_facts.kind) == Flag::Raised
    {
        let res = session::step_cand(
            session_svc,
            run,
            sess,
            Cand::Node {
                node: child,
                facts: child_facts,
                fi: UNRESOLVED_FI,
            },
        )?;
        if res != AxisStep::More {
            return Ok(res);
        }
    }
    let is_leaf = session_svc.tree.is_leaf(child);
    let owner_frame = AncestorFrame {
        node: child,
        kind: child_facts.kind,
    };
    run.step.extra_ancestors.push(owner_frame);
    cache::anc_counts_add_kind(
        &mut session_svc.state.anc_query_counts,
        run.anc_count_queries,
        owner_frame.kind,
    )?;
    session_svc.state.desc_stack.push(DescWorkItem::Leave);
    let tok_step = desc_dfs_tokens(session_svc, run, owner_frame, dctx, sess)?;
    if tok_step != AxisStep::More {
        return Ok(tok_step);
    }
    if is_leaf == Flag::Lowered {
        push_children_reversed(session_svc, child);
    }
    Ok(AxisStep::More)
}

/// Drain the iterative preorder descendant worklist above `stack_base`.
fn desc_dfs_loop<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    stack_base: usize,
    dctx: &DescCtx<'_>,
    sess: &mut AxisSession,
) -> Result<AxisStep, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    while session_svc.state.desc_stack.len() > stack_base
        && let Some(item) = session_svc.state.desc_stack.pop()
    {
        match item {
            DescWorkItem::Leave => {
                if let Some(popped) = run.step.extra_ancestors.pop() {
                    cache::anc_counts_sub_kind(
                        &mut session_svc.state.anc_query_counts,
                        run.anc_count_queries,
                        popped.kind,
                    );
                }
            }
            DescWorkItem::Visit(child) => {
                let res = if dctx.element == MatchElement::Node {
                    desc_visit_node_only(session_svc, run, child, dctx, sess)?
                } else {
                    desc_visit_mixed(session_svc, run, child, dctx, sess)?
                };
                if res != AxisStep::More {
                    return Ok(res);
                }
            }
        }
    }
    Ok(AxisStep::More)
}

/// Iterative preorder depth-first descendant walk pruned by `skip_mask`, `stops`, and byte-offset bounds.
fn desc_dfs<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    root: T::Node,
    facts: NodeFacts,
    dctx: &DescCtx<'_>,
    sess: &mut AxisSession,
) -> Result<AxisStep, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let is_leaf = session_svc.tree.is_leaf(root);
    if dctx.element == MatchElement::Node && is_leaf == Flag::Raised {
        return Ok(AxisStep::More);
    }
    let saved_extra_len = run.step.extra_ancestors.len();
    let saved_counts_pos = cache::anc_counts_save(
        &session_svc.state.anc_query_counts,
        &mut session_svc.state.anc_query_save,
    );
    let stack_base = session_svc.state.desc_stack.len();
    let owner_frame = AncestorFrame {
        node: root,
        kind: facts.kind,
    };
    run.step.extra_ancestors.push(owner_frame);
    let res = (|| -> Result<AxisStep, WalkError> {
        cache::anc_counts_add_kind(
            &mut session_svc.state.anc_query_counts,
            run.anc_count_queries,
            owner_frame.kind,
        )?;
        if dctx.element != MatchElement::Node {
            let tok_step = desc_dfs_tokens(session_svc, run, owner_frame, dctx, sess)?;
            if tok_step != AxisStep::More {
                return Ok(tok_step);
            }
        }
        if is_leaf == Flag::Raised {
            return Ok(AxisStep::More);
        }
        push_children_reversed(session_svc, root);
        desc_dfs_loop(session_svc, run, stack_base, dctx, sess)
    })();
    run.step.extra_ancestors.truncate(saved_extra_len);
    cache::anc_counts_restore(
        &mut session_svc.state.anc_query_counts,
        &mut session_svc.state.anc_query_save,
        saved_counts_pos,
    );
    release_desc_stack(&mut session_svc.state.desc_stack, stack_base);
    res
}

/// Resolve lower/upper byte-offset pruning bounds from bound capture slots.
fn resolve_desc_bounds<Owner, T>(
    session_svc: &MatcherSessionService<'_, Owner, T>,
    facts: NodeFacts,
    spec: &DescAxisData,
) -> DescBounds
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let min_end_req = match spec.min_bound {
        DescLowerBound::Unbounded => 0_u32,
        DescLowerBound::AfterStart(slot) => match session_svc.state.find_slot_for_pruning(slot) {
            SlotLookup::Found(bound) => bound.start.0.saturating_add(1),
            SlotLookup::Absent => 0_u32,
        },
        DescLowerBound::AtLeastStart(slot) => match session_svc.state.find_slot_for_pruning(slot) {
            SlotLookup::Found(bound) => bound.start.0,
            SlotLookup::Absent => 0_u32,
        },
        DescLowerBound::AtLeastEnd(slot) => match session_svc.state.find_slot_for_pruning(slot) {
            SlotLookup::Found(bound) => bound.end.0,
            SlotLookup::Absent => 0_u32,
        },
    };
    let max_start_allowed = match spec.max_bound {
        DescUpperBound::Unbounded => u32::MAX,
        DescUpperBound::BeforeStart(slot) => match session_svc.state.find_slot_for_pruning(slot) {
            SlotLookup::Found(bound) => {
                let Some(prev) = bound.start.0.checked_sub(1) else {
                    return DescBounds::Empty;
                };
                prev
            }
            SlotLookup::Absent => u32::MAX,
        },
        DescUpperBound::AtMostStart(slot) => match session_svc.state.find_slot_for_pruning(slot) {
            SlotLookup::Found(bound) => bound.start.0,
            SlotLookup::Absent => u32::MAX,
        },
        DescUpperBound::BeforeEnd(slot) => match session_svc.state.find_slot_for_pruning(slot) {
            SlotLookup::Found(bound) => {
                let Some(prev) = bound.end.0.checked_sub(1) else {
                    return DescBounds::Empty;
                };
                prev
            }
            SlotLookup::Absent => u32::MAX,
        },
    };
    if facts.span.end.0 < min_end_req
        || facts.span.start.0 > max_start_allowed
        || min_end_req > max_start_allowed.saturating_add(1)
    {
        return DescBounds::Empty;
    }
    DescBounds::Window {
        min_end_req,
        max_start_allowed,
    }
}

/// Evaluate static and dynamic needle pre-filters before entering descendant DFS.
fn check_desc_needles<Owner, T>(
    session_svc: &MatcherSessionService<'_, Owner, T>,
    run: &VmRun<'_, '_, T::Node>,
    facts: NodeFacts,
    spec: &DescAxisData,
    min_end_req: u32,
    max_start_allowed: u32,
) -> Result<Flag, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    if let NeedleSlot::At(idx) = spec.needles_idx {
        let needles = run
            .prog
            .needles
            .get(usize::from(idx))
            .ok_or(WalkError::Library)?;
        if local::needles_ok(needles, local::slice_of(run.step.source, facts.span)?)
            == Flag::Lowered
        {
            return Ok(Flag::Lowered);
        }
    }
    let (needle_slot, clamp_upper) = match spec.dyn_needle {
        DynNeedleTarget::Absent => return Ok(Flag::Raised),
        DynNeedleTarget::Root(slot) => (slot, Flag::Raised),
        DynNeedleTarget::Nested(slot) => (slot, Flag::Lowered),
    };
    if let SlotLookup::Found(bound) = session_svc.state.find_slot_for_pruning(needle_slot) {
        let needle = local::slice_of(
            run.step.source,
            ByteSpan {
                start: bound.start,
                end: bound.end,
            },
        )?;
        if !needle.0.is_empty() {
            let lo = facts.span.start.0.max(min_end_req);
            let hi = if clamp_upper == Flag::Raised {
                let needle_len = u32::try_from(needle.0.len()).unwrap_or(u32::MAX);
                facts
                    .span
                    .end
                    .0
                    .min(max_start_allowed.saturating_add(needle_len))
            } else {
                facts.span.end.0
            };
            if lo > hi {
                return Ok(Flag::Lowered);
            }
            let hay = local::slice_of(
                run.step.source,
                ByteSpan {
                    start: Offset(lo),
                    end: Offset(hi),
                },
            )?;
            if memchr::memmem::find(hay.0, needle.0).is_none() {
                return Ok(Flag::Lowered);
            }
        }
    }
    Ok(Flag::Raised)
}

/// Fast-path flat span-token scan when descendant traversal needs only leaf tokens without ancestors.
fn exec_desc_flat_tokens<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    node: T::Node,
    facts: NodeFacts,
    spec: &DescAxisData,
    dctx: &DescCtx<'_>,
    sess: &mut AxisSession,
) -> Result<AxisStep, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let tok_base = session_svc.state.toks_buf.len();
    session_svc.tree.span_tokens(
        node,
        facts.span,
        dctx.selection,
        &mut session_svc.state.toks_buf,
    );
    let tok_end = session_svc.state.toks_buf.len();
    let owner_frame = AncestorFrame {
        node,
        kind: facts.kind,
    };
    let mut step_out = AxisStep::More;
    for idx in tok_base..tok_end {
        let Some(&tok) = session_svc.state.toks_buf.get(idx) else {
            break;
        };
        if tok.span.end.0 < dctx.min_end_req || tok.span.start.0 > dctx.max_start_allowed {
            continue;
        }
        if local::kind_filter_matches(&spec.kinds, tok.kind) == Flag::Lowered {
            continue;
        }
        step_out = session::step_cand(
            session_svc,
            run,
            sess,
            Cand::Token {
                owner: owner_frame,
                token: tok,
                fi: Count(idx - tok_base),
                pos: Count(idx - tok_base),
            },
        )?;
        if step_out != AxisStep::More {
            break;
        }
    }
    session_svc.state.toks_buf.truncate(tok_base);
    Ok(step_out)
}

/// Execute a descendant (`contains`) axis step.
pub(super) fn exec_desc_axis<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    owner: Cand<T::Node>,
    spec: &DescAxisData,
    mut sess: AxisSession,
) -> Result<MatchFlow, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let Cand::Node { node, facts, .. } = owner else {
        return session::finish_axis(session_svc, run, &sess, AxisStep::More);
    };
    let DescBounds::Window {
        min_end_req,
        max_start_allowed,
    } = resolve_desc_bounds(session_svc, facts, spec)
    else {
        return session::finish_axis(session_svc, run, &sess, AxisStep::More);
    };
    if !matches!(spec.key_mode, SibKeyMode::Unkeyed) {
        return descendant_keyed::exec_desc_keyed(
            session_svc,
            run,
            descendant_keyed::DescKeyedEntry {
                owner_node: node,
                owner_facts: facts,
                min_end_req,
                max_start_allowed,
            },
            spec,
            sess,
        );
    }
    if check_desc_needles(
        session_svc,
        run,
        facts,
        spec,
        min_end_req,
        max_start_allowed,
    )? == Flag::Lowered
    {
        return session::finish_axis(session_svc, run, &sess, AxisStep::More);
    }
    let dctx = DescCtx {
        element: spec.element,
        kinds: &spec.kinds,
        selection: TokenSelection::from(&spec.tok_scope),
        stops: &spec.stops,
        skip_mask: *spec.skip_mask,
        min_end_req,
        max_start_allowed,
    };
    if spec.flat_tokens == Flag::Raised {
        let res = exec_desc_flat_tokens(session_svc, run, node, facts, spec, &dctx, &mut sess)?;
        return session::finish_axis(session_svc, run, &sess, res);
    }
    sess.anc_delta = AncDelta::Pushed {
        saved_extra_len: Count(run.step.extra_ancestors.len()),
    };
    let res = desc_dfs(session_svc, run, node, facts, &dctx, &mut sess)?;
    session::finish_axis(session_svc, run, &sess, res)
}
