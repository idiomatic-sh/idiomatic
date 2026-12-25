//! Out-of-line cold check and sub-span capture handlers kept off `exec_ops`'s hot L1i loop.

use super::super::types::{Cand, NodeStep};
use super::{Flow, VmCtx, exec_ops, local};
use crate::direct_match::schema::{
    AncScope, BoundSlot, CapturePattern, CompiledFactTest, DirectBoundNode, LineExact,
    NodeIdentity, OpCheckData, OpSpellingFilter, RegexCheckData, SourceCheckData,
};
use instrumentation::Instruments;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::NodeOperator;
use ryo_language::{ByteSpan, Count, Offset};

pub(super) const UNRESOLVED_FI: Count = Count(usize::MAX);

#[inline(never)]
pub(super) fn resolve_field_index<T: SyntaxTreeServicePort, I: Instruments>(
    ctx: &mut VmCtx<'_, '_, T, I>,
    cand: Cand<T::Node>,
) -> Count {
    match cand {
        Cand::Token { fi, .. } => fi,
        Cand::Node { fi, .. } if fi != UNRESOLVED_FI => fi,
        Cand::Node { node, facts, .. } => {
            let Some(parent) = ctx
                .step
                .extra_ancestors
                .last()
                .or_else(|| ctx.step.base_ancestors.last())
                .copied()
            else {
                return Count(0);
            };
            let nb = ctx.state.nodes_buf.len();
            ctx.tree.children(parent.node, &mut ctx.state.nodes_buf);
            let mut fp = 0_usize;
            for &ch in &ctx.state.nodes_buf[nb..] {
                if ch == node {
                    break;
                }
                if ctx.tree.node(ch).field == facts.field {
                    fp += 1;
                }
            }
            ctx.state.nodes_buf.truncate(nb);
            Count(fp)
        }
    }
}

#[inline]
pub(super) fn record_local_ns<N, I: Instruments>(
    t0: Option<u64>,
    instruments: &I,
    step: &mut NodeStep<'_, N>,
) {
    if let (Some(start), Some(tm)) = (t0, step.timing.as_deref_mut()) {
        tm.local_ns += instruments.now_ns().saturating_sub(start);
    }
}

#[inline(never)]
pub(super) fn check_fact_or_cold<T: SyntaxTreeServicePort, I: Instruments>(
    ctx: &mut VmCtx<'_, '_, T, I>,
    reg: u8,
    tests: &[CompiledFactTest],
) -> Result<bool, WalkError> {
    let t0 = ctx.step.timing.is_some().then(|| ctx.instruments.now_ns());
    let cand = ctx.state.regs[usize::from(reg)];
    let mut any = false;
    for test in tests {
        let val = local::read_fact(ctx.tree, cand, test.property)?;
        if local::check_fact_test(val, test) {
            any = true;
            break;
        }
    }
    record_local_ns(t0, ctx.instruments, ctx.step);
    Ok(any)
}

#[inline(never)]
pub(super) fn check_op_cold<T: SyntaxTreeServicePort, I: Instruments>(
    ctx: &VmCtx<'_, '_, T, I>,
    reg: u8,
    data: &OpCheckData,
) -> Result<bool, WalkError> {
    if matches!(data.allow, OpSpellingFilter::Impossible) {
        return Ok(false);
    }
    let Cand::Node { node, .. } = ctx.state.regs[usize::from(reg)] else {
        return Ok(false);
    };
    let NodeOperator::Present { span: osp, .. } = ctx.tree.operator(node) else {
        return Ok(false);
    };
    let b = local::slice_of(ctx.step.source, osp)?;
    if let OpSpellingFilter::OneOf(al) = &data.allow
        && !al.iter().any(|e| e.as_ref() == b)
    {
        return Ok(false);
    }
    Ok(!data.exclude.iter().any(|f| f.as_ref() == b))
}

#[inline(never)]
pub(super) fn check_source_cold<T: SyntaxTreeServicePort, I: Instruments>(
    ctx: &VmCtx<'_, '_, T, I>,
    reg: u8,
    data: &SourceCheckData,
) -> Result<bool, WalkError> {
    let b = local::slice_of(ctx.step.source, ctx.state.regs[usize::from(reg)].span())?;
    Ok(data.allow.iter().all(|g| g.iter().any(|x| x.as_ref() == b))
        && !data.exclude.iter().any(|x| x.as_ref() == b))
}

#[inline(never)]
pub(super) fn check_line_cold<T: SyntaxTreeServicePort, I: Instruments>(
    ctx: &mut VmCtx<'_, '_, T, I>,
    reg: u8,
    line_head: AncScope,
    exact: LineExact,
) -> Result<bool, WalkError> {
    let lo = usize::try_from(ctx.state.regs[usize::from(reg)].span().start.0)
        .map_err(|_e| WalkError::Library)?;
    if ctx.step.line_starts.is_empty() {
        ctx.step.line_starts.push(Count(0));
        for i in memchr::memchr_iter(b'\n', ctx.step.source) {
            ctx.step.line_starts.push(Count(i + 1));
        }
    }
    let line = ctx.step.line_starts.partition_point(|x| x.0 <= lo);
    if let LineExact::Exact(e) = exact
        && line != e.0
    {
        return Ok(false);
    }
    if line_head == AncScope::Track {
        let ls = ctx
            .step
            .line_starts
            .get(line.saturating_sub(1))
            .map_or(0, |c| c.0);
        if !ctx
            .step
            .source
            .get(ls..lo)
            .ok_or(WalkError::Library)?
            .iter()
            .all(|&b| matches!(b, b' ' | b'\t'))
        {
            return Ok(false);
        }
    }
    Ok(true)
}

#[inline(never)]
pub(super) fn check_regex_cold<T: SyntaxTreeServicePort, I: Instruments>(
    ctx: &VmCtx<'_, '_, T, I>,
    reg: u8,
    data: &RegexCheckData,
) -> Result<bool, WalkError> {
    let b = local::slice_of(ctx.step.source, ctx.state.regs[usize::from(reg)].span())?;
    Ok(local::needles_ok(&data.needles, b)
        && data.matches.iter().all(|r| r.is_match(b))
        && !data.excludes.iter().any(|r| r.is_match(b)))
}

#[inline(never)]
pub(super) fn check_join_cold<T: SyntaxTreeServicePort, I: Instruments>(
    ctx: &VmCtx<'_, '_, T, I>,
    self_reg: u8,
    join_idx: u16,
) -> Result<bool, WalkError> {
    let jt = &ctx.prog.joins[usize::from(join_idx)];
    local::check_join(
        ctx.tree,
        ctx.step.source,
        &ctx.state.slots,
        ctx.state.regs[usize::from(self_reg)],
        jt,
    )
}

pub(super) fn exec_capture<T: SyntaxTreeServicePort, I: Instruments>(
    ctx: &mut VmCtx<'_, '_, T, I>,
    pc: usize,
    cand: Cand<T::Node>,
    slot: Option<Count>,
    pattern: &CapturePattern,
) -> Result<Flow, WalkError> {
    let saved = ctx.state.slots.len();
    let Some(sl) = slot else {
        let ok = match pattern {
            CapturePattern::Whole => true,
            CapturePattern::Group(re) => {
                re.is_match(local::slice_of(ctx.step.source, cand.span())?)
            }
            CapturePattern::EscapePair {
                lead,
                skip_ascii,
                cap_ascii,
                skip_unicode,
                cap_unicode,
            } => local::escape_pair_has_match(
                local::slice_of(ctx.step.source, cand.span())?,
                *lead,
                skip_ascii,
                cap_ascii,
                skip_unicode,
                cap_unicode,
            ),
        };
        if !ok {
            return Ok(Flow::Continue);
        }
        return exec_ops(ctx, pc + 1);
    };
    match pattern {
        CapturePattern::Whole => {
            ctx.state.slots.push(local::make_bound_slot(sl, cand));
            let flow = exec_ops(ctx, pc + 1)?;
            ctx.state.slots.truncate(saved);
            Ok(flow)
        }
        CapturePattern::EscapePair {
            lead,
            skip_ascii,
            cap_ascii,
            skip_unicode,
            cap_unicode,
        } => {
            let (sp, id, fi) = cand_meta(cand);
            let hay = local::slice_of(ctx.step.source, sp)?;
            let mut pos = 0_usize;
            while let Some(rel) = memchr::memchr(*lead, &hay[pos..]) {
                let idx = pos + rel;
                let next = idx + 1;
                if let Some(len) = local::escape_pair_next_len(hay, next, skip_ascii, skip_unicode)
                {
                    pos = next + len;
                } else if let Some(len) =
                    local::escape_pair_next_len(hay, next, cap_ascii, cap_unicode)
                {
                    let cs = Offset(
                        sp.start.0 + u32::try_from(idx).map_err(|_e| WalkError::Library)?,
                    );
                    let ce = Offset(
                        sp.start.0 + u32::try_from(next + len).map_err(|_e| WalkError::Library)?,
                    );
                    ctx.state.slots.push(BoundSlot {
                        slot: sl,
                        id,
                        start: cs,
                        end: ce,
                        field_index: fi,
                        node: DirectBoundNode::Leaf,
                    });
                    let flow = exec_ops(ctx, pc + 1)?;
                    ctx.state.slots.truncate(saved);
                    if flow == Flow::Stop {
                        return Ok(Flow::Stop);
                    }
                    pos = next + len;
                } else {
                    pos = next;
                }
            }
            Ok(Flow::Continue)
        }
        CapturePattern::Group(re) => {
            let (sp, id, fi) = cand_meta(cand);
            for cap in re.captures_iter(local::slice_of(ctx.step.source, sp)?) {
                let Some(g) = cap.get(1) else {
                    continue;
                };
                let cs =
                    Offset(sp.start.0 + u32::try_from(g.start()).map_err(|_e| WalkError::Library)?);
                let ce =
                    Offset(sp.start.0 + u32::try_from(g.end()).map_err(|_e| WalkError::Library)?);
                ctx.state.slots.push(BoundSlot {
                    slot: sl,
                    id,
                    start: cs,
                    end: ce,
                    field_index: fi,
                    node: DirectBoundNode::Leaf,
                });
                let flow = exec_ops(ctx, pc + 1)?;
                ctx.state.slots.truncate(saved);
                if flow == Flow::Stop {
                    return Ok(Flow::Stop);
                }
            }
            Ok(Flow::Continue)
        }
    }
}

#[inline]
const fn cand_meta<N: Copy>(cand: Cand<N>) -> (ByteSpan, NodeIdentity, Count) {
    match cand {
        Cand::Node { facts, fi, .. } => (
            facts.span,
            NodeIdentity {
                start: facts.span.start,
                end: facts.span.end,
                kind: facts.kind,
            },
            fi,
        ),
        Cand::Token { token, fi, .. } => (
            token.span,
            NodeIdentity {
                start: token.span.start,
                end: token.span.end,
                kind: token.kind,
            },
            fi,
        ),
    }
}
