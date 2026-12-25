//! Descendant (`contains`) axis adapter with grammar `skip_mask`, `Outside` stops, and needle pre-filters.

use super::super::types::{AncDelta, Cand};
use super::axes::load_toks;
use super::checks::UNRESOLVED_FI;
use super::{AxisSession, AxisStep, Flow, VmCtx, local};
use instrumentation::Instruments;
use crate::direct_match::schema::{DescAxisData, KindFilter};
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, NodeFacts, TokenSelection};
use ryo_language::{ByteSpan, Count, Flag, KindBits};
use ryo_plan::pattern_plan::types::MatchElement;

#[derive(Clone, Copy)]
struct DescCtx<'a> {
    element: MatchElement,
    kinds: &'a KindFilter,
    selection: TokenSelection,
    stops: &'a [KindBits],
    skip_mask: KindMask,
}

fn desc_dfs<T: SyntaxTreeServicePort, I: Instruments>(
    ctx: &mut VmCtx<'_, '_, T, I>,
    node: T::Node,
    facts: NodeFacts,
    is_root: bool,
    dctx: DescCtx<'_>,
    sess: &mut AxisSession,
) -> Result<AxisStep, WalkError> {
    if !is_root {
        if dctx.stops.contains(&facts.kind) {
            return Ok(AxisStep::More);
        }
        if dctx.element != MatchElement::Token && dctx.kinds.matches(facts.kind) {
            let r = sess.step_cand(
                ctx,
                Cand::Node {
                    node,
                    facts,
                    fi: UNRESOLVED_FI,
                },
            )?;
            if r != AxisStep::More {
                return Ok(r);
            }
        }
        if dctx.element == MatchElement::Node
            && dctx.skip_mask.contains(facts.kind) == Flag::Raised
        {
            return Ok(AxisStep::More);
        }
    }
    let owner_frame = AncestorFrame { node, facts };
    ctx.step.extra_ancestors.push(owner_frame);
    let res = (|| -> Result<AxisStep, WalkError> {
        if dctx.element != MatchElement::Node {
            let tb = load_toks(ctx.tree, ctx.state, ctx.step, node, dctx.selection);
            let te = ctx.state.toks_buf.len();
            for i in tb..te {
                let tok = ctx.state.toks_buf[i];
                if !dctx.kinds.matches(tok.kind) {
                    continue;
                }
                let r = sess.step_cand(
                    ctx,
                    Cand::Token {
                        owner: owner_frame,
                        token: tok,
                        fi: Count(i - tb),
                        pos: Count(i - tb),
                    },
                )?;
                if r != AxisStep::More {
                    ctx.state.toks_buf.truncate(tb);
                    return Ok(r);
                }
            }
            ctx.state.toks_buf.truncate(tb);
        }
        let nb = ctx.state.nodes_buf.len();
        ctx.tree.children(node, &mut ctx.state.nodes_buf);
        let ne = ctx.state.nodes_buf.len();
        for i in nb..ne {
            let ch = ctx.state.nodes_buf[i];
            let cf = ctx.tree.node(ch);
            let r = desc_dfs(ctx, ch, cf, false, dctx, sess)?;
            if r != AxisStep::More {
                ctx.state.nodes_buf.truncate(nb);
                return Ok(r);
            }
        }
        ctx.state.nodes_buf.truncate(nb);
        Ok(AxisStep::More)
    })();
    let _ = ctx.step.extra_ancestors.pop();
    res
}

pub(super) fn exec_desc_axis<T: SyntaxTreeServicePort, I: Instruments>(
    ctx: &mut VmCtx<'_, '_, T, I>,
    owner: Cand<T::Node>,
    spec: &DescAxisData,
    mut sess: AxisSession,
) -> Result<Flow, WalkError> {
    let Cand::Node { node, facts, .. } = owner else {
        return sess.finish(ctx, AxisStep::More);
    };
    if let Some(idx) = spec.needles_idx
        && !local::needles_ok(
            &ctx.prog.needles[usize::from(idx)],
            local::slice_of(ctx.step.source, facts.span)?,
        )
    {
        return sess.finish(ctx, AxisStep::More);
    }
    if let Some(slot) = spec.dyn_needle_slot
        && let Some(bound) = ctx.state.find_slot(slot)
    {
        let needle = local::slice_of(
            ctx.step.source,
            ByteSpan {
                start: bound.start,
                end: bound.end,
            },
        )?;
        if !needle.is_empty()
            && memchr::memmem::find(local::slice_of(ctx.step.source, facts.span)?, needle).is_none()
        {
            return sess.finish(ctx, AxisStep::More);
        }
    }
    let selection = spec.tok_scope.selection();
    let dctx = DescCtx {
        element: spec.element,
        kinds: &spec.kinds,
        selection,
        stops: &spec.stops,
        skip_mask: *spec.skip_mask,
    };
    sess.anc_delta = AncDelta::Pushed {
        saved_extra_len: ctx.step.extra_ancestors.len(),
    };
    let r = desc_dfs(ctx, node, facts, true, dctx, &mut sess)?;
    sess.finish(ctx, r)
}
