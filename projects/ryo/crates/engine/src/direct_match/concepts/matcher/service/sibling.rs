//! Unkeyed sibling axis navigation (`after`, `before`, `prev`, `prior`, `next`, `leading`).

use super::super::types::{CachedDirectItem as DirectItem, Cand};
use super::keyed::eval_keyed;
use super::{AxisSession, AxisStep, Flow, VmCtx, axes};
use instrumentation::Instruments;
use crate::direct_match::schema::{KindFilter, SibAxisData, SibKeyMode};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::{Count, Flag};
use ryo_plan::pattern_plan::types::{MatchElement, Navigation};

pub(super) use super::keyed::{eval_key, eval_key_hash, record_key_hash};

#[inline]
pub(super) fn cand_matches_kind<N: Copy>(cand: Cand<N>, kinds: &KindFilter) -> bool {
    match cand {
        Cand::Node { facts, .. } => kinds.matches(facts.kind),
        Cand::Token { token, .. } => kinds.matches(token.kind),
    }
}

pub(super) fn exec_sibling_axis<T: SyntaxTreeServicePort, I: Instruments>(
    ctx: &mut VmCtx<'_, '_, T, I>,
    owner: Cand<T::Node>,
    spec: &SibAxisData,
    mut sess: AxisSession,
) -> Result<Flow, WalkError> {
    let Some(parent) = (match owner {
        Cand::Token { owner: t, .. } => Some(t),
        Cand::Node { .. } => ctx
            .step
            .extra_ancestors
            .last()
            .or_else(|| ctx.step.base_ancestors.last())
            .copied(),
    }) else {
        return sess.finish(ctx, AxisStep::More);
    };
    let wt = spec.element != MatchElement::Node
        || matches!(
            spec.nav,
            Navigation::Prev | Navigation::Prior | Navigation::Next | Navigation::Leading
        )
        || matches!(owner, Cand::Token { .. });
    let wf = if wt { Flag::Raised } else { Flag::Lowered };
    let sidx = if let Some(i) = ctx.state.direct_items.slots.iter().position(|s| {
        s.valid == Flag::Raised
            && s.start == parent.facts.span.start
            && s.end == parent.facts.span.end
            && (s.with_tokens == wf || (s.with_tokens == Flag::Raised && !wt))
    }) {
        i
    } else {
        ctx.state.direct_items.slots.swap(0, 1);
        let mut items = std::mem::take(&mut ctx.state.direct_items.slots[0].items);
        ctx.state.direct_items.slots[0].valid = Flag::Lowered;
        if wt {
            axes::collect_direct_into(ctx.tree, ctx.state, ctx.step, parent.node, &mut items);
        } else {
            let nb = ctx.state.nodes_buf.len();
            ctx.tree.children(parent.node, &mut ctx.state.nodes_buf);
            items.clear();
            items.reserve(ctx.state.nodes_buf.len() - nb);
            for (i, &n) in ctx.state.nodes_buf[nb..].iter().enumerate() {
                items.push(DirectItem::Node {
                    node: n,
                    facts: ctx.tree.node(n),
                    idx: Count(i),
                });
            }
            ctx.state.nodes_buf.truncate(nb);
        }
        let sl = &mut ctx.state.direct_items.slots[0];
        sl.start = parent.facts.span.start;
        sl.end = parent.facts.span.end;
        sl.with_tokens = wf;
        sl.valid = Flag::Raised;
        sl.items = items;
        0
    };
    let (pos, len) = {
        let items = &ctx.state.direct_items.slots[sidx].items;
        let Some(p) = items.iter().position(|it| match (*it, owner) {
            (DirectItem::Node { node: a, .. }, Cand::Node { node: b, .. }) => a == b,
            (
                DirectItem::Token { token: a, idx: ai },
                Cand::Token {
                    token: b, pos: tp, ..
                },
            ) => ai == tp && a.span == b.span && a.kind == b.kind,
            _ => false,
        }) else {
            return sess.finish(ctx, AxisStep::More);
        };
        (p, items.len())
    };
    if (spec.nav == Navigation::After && pos == 0)
        || (spec.nav == Navigation::Before && pos + 1 >= len)
    {
        return sess.finish(ctx, AxisStep::More);
    }
    if matches!(spec.nav, Navigation::After | Navigation::Before)
        && !matches!(spec.key_mode, SibKeyMode::Unkeyed)
    {
        return eval_keyed(ctx, parent, sidx, pos, spec, sess);
    }
    if matches!(
        spec.nav,
        Navigation::Prev | Navigation::Next | Navigation::Prior
    ) {
        let one = match spec.nav {
            Navigation::Prev => pos
                .checked_sub(1)
                .map(|i| ctx.state.direct_items.slots[sidx].items[i]),
            Navigation::Next => ctx.state.direct_items.slots[sidx].items.get(pos + 1).copied(),
            _ => {
                let it = &ctx.state.direct_items.slots[sidx].items;
                (0..pos)
                    .rev()
                    .find(|&i| it[i].is_significant() == Flag::Raised)
                    .map(|i| it[i])
            }
        };
        let r = if let Some(it) = one
            && let Some(c) = it.into_cand(parent, spec.element)
            && cand_matches_kind(c, &spec.kinds)
        {
            sess.step_cand(ctx, c)?
        } else {
            AxisStep::More
        };
        return sess.finish(ctx, r);
    }
    let base = ctx.state.sib_scratch.len();
    {
        let it = &ctx.state.direct_items.slots[sidx].items;
        let sub = match spec.nav {
            Navigation::After => &it[..pos],
            Navigation::Before => &it[pos + 1..],
            _ => {
                let mut lo = pos;
                while lo > 0 && it[lo - 1].is_significant() == Flag::Lowered {
                    lo -= 1;
                }
                &it[lo..pos]
            }
        };
        ctx.state.sib_scratch.extend_from_slice(sub);
    }
    let end = ctx.state.sib_scratch.len();
    let mut step_res = AxisStep::More;
    for i in base..end {
        let it = ctx.state.sib_scratch[i];
        if let Some(c) = it.into_cand(parent, spec.element)
            && cand_matches_kind(c, &spec.kinds)
        {
            step_res = sess.step_cand(ctx, c)?;
            if step_res != AxisStep::More {
                break;
            }
        }
    }
    ctx.state.sib_scratch.truncate(base);
    sess.finish(ctx, step_res)
}
