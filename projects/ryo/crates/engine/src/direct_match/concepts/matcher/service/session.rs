//! Unified `Seal` quantifier state machine (`AxisSession`) and `EndSub` continuation driver.

use super::super::types::{AncDelta, Cand, EdgeKeyOwned, EndFrame, MatcherState};
use super::{AxisStep, Flow, VmCtx, exec_ops, sibling};
use instrumentation::Instruments;
use crate::direct_match::schema::AxisExec;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;

pub(super) struct AxisSession {
    pub(super) dst: usize,
    pub(super) sub_pc: usize,
    pub(super) cont_pc: usize,
    pub(super) end_pc: u16,
    exec: AxisExec,
    saved_slots: usize,
    cand_count: usize,
    snap_base_slots: usize,
    snap_base_ends: usize,
    pub(super) anc_delta: AncDelta,
    pub(super) key_pushed: bool,
}

impl AxisSession {
    #[inline]
    pub(super) fn begin<N>(
        dst: u8,
        pc: usize,
        sub_len: u16,
        exec: AxisExec,
        state: &MatcherState<N>,
    ) -> Self {
        let cont_pc = pc + usize::from(sub_len);
        Self {
            dst: usize::from(dst),
            sub_pc: pc + 1,
            cont_pc,
            end_pc: u16::try_from(cont_pc - 1).unwrap_or(u16::MAX),
            exec,
            saved_slots: state.slots.len(),
            cand_count: 0,
            snap_base_slots: state.snap_slots.len(),
            snap_base_ends: state.snap_ends.len(),
            anc_delta: AncDelta::Unchanged,
            key_pushed: false,
        }
    }

    #[inline]
    pub(super) fn step_cand<T: SyntaxTreeServicePort, I: Instruments>(
        &mut self,
        ctx: &mut VmCtx<'_, '_, T, I>,
        cand: Cand<T::Node>,
    ) -> Result<AxisStep, WalkError> {
        ctx.state.set_reg(self.dst, cand);
        ctx.state.slots.truncate(self.saved_slots);
        let depth = ctx.state.cont_depth;
        ctx.state.cont_end_pc[depth] = self.end_pc;
        match self.exec {
            AxisExec::ProbeExists
            | AxisExec::ProbeAbsent
            | AxisExec::ProbeCount(_)
            | AxisExec::ProbeMoreThan(_) => {
                ctx.state.conts[depth] = EndFrame::Probe { hit: false };
                ctx.state.cont_depth = depth + 1;
                let _ = exec_ops(ctx, self.sub_pc)?;
                ctx.state.cont_depth = depth;
                ctx.state.slots.truncate(self.saved_slots);
                let hit = matches!(ctx.state.conts[depth], EndFrame::Probe { hit: true });
                if hit {
                    self.cand_count += 1;
                    match self.exec {
                        AxisExec::ProbeAbsent => return Ok(AxisStep::Abort),
                        AxisExec::ProbeExists => return Ok(AxisStep::Done),
                        AxisExec::ProbeCount(n) if self.cand_count > n as usize => {
                            return Ok(AxisStep::Abort);
                        }
                        AxisExec::ProbeMoreThan(n) if self.cand_count > n as usize => {
                            return Ok(AxisStep::Done);
                        }
                        _ => {}
                    }
                }
                Ok(AxisStep::More)
            }
            AxisExec::StreamExists | AxisExec::StreamFirst => {
                ctx.state.conts[depth] = EndFrame::Stream {
                    cont_pc: self.cont_pc,
                    anc_delta: self.anc_delta,
                    cand_hit: false,
                };
                ctx.state.cont_depth = depth + 1;
                let flow = exec_ops(ctx, self.sub_pc)?;
                ctx.state.cont_depth = depth;
                ctx.state.slots.truncate(self.saved_slots);
                if flow == Flow::Stop {
                    return Ok(AxisStep::PropagateStop);
                }
                let cand_hit = matches!(
                    ctx.state.conts[depth],
                    EndFrame::Stream { cand_hit: true, .. }
                );
                if cand_hit && self.exec == AxisExec::StreamFirst {
                    return Ok(AxisStep::Done);
                }
                Ok(AxisStep::More)
            }
            AxisExec::CollectLast | AxisExec::CollectCount(_) | AxisExec::CollectMoreThan(_) => {
                let cand_snap_slots = ctx.state.snap_slots.len();
                let cand_snap_ends = ctx.state.snap_ends.len();
                ctx.state.conts[depth] = EndFrame::Collect {
                    base_slot_len: self.saved_slots,
                    cand_hit: false,
                };
                ctx.state.cont_depth = depth + 1;
                let _ = exec_ops(ctx, self.sub_pc)?;
                ctx.state.cont_depth = depth;
                ctx.state.slots.truncate(self.saved_slots);
                let cand_hit = matches!(
                    ctx.state.conts[depth],
                    EndFrame::Collect { cand_hit: true, .. }
                );
                if cand_hit {
                    self.cand_count += 1;
                    if self.exec == AxisExec::CollectLast && cand_snap_ends > self.snap_base_ends {
                        let new_slot_end = ctx.state.snap_slots.len();
                        let delta = cand_snap_slots - self.snap_base_slots;
                        ctx.state
                            .snap_slots
                            .copy_within(cand_snap_slots..new_slot_end, self.snap_base_slots);
                        ctx.state
                            .snap_slots
                            .truncate(self.snap_base_slots + (new_slot_end - cand_snap_slots));
                        let count = ctx.state.snap_ends.len() - cand_snap_ends;
                        for i in 0..count {
                            ctx.state.snap_ends[self.snap_base_ends + i] =
                                ctx.state.snap_ends[cand_snap_ends + i] - delta;
                        }
                        ctx.state.snap_ends.truncate(self.snap_base_ends + count);
                    }
                    if matches!(self.exec, AxisExec::CollectCount(n) if self.cand_count > n as usize)
                    {
                        return Ok(AxisStep::Abort);
                    }
                }
                Ok(AxisStep::More)
            }
        }
    }

    pub(super) fn finish<T: SyntaxTreeServicePort, I: Instruments>(
        self,
        ctx: &mut VmCtx<'_, '_, T, I>,
        step_res: AxisStep,
    ) -> Result<Flow, WalkError> {
        if self.key_pushed {
            drop(ctx.state.key_stack.pop());
        }
        if step_res == AxisStep::PropagateStop {
            ctx.state.snap_slots.truncate(self.snap_base_slots);
            ctx.state.snap_ends.truncate(self.snap_base_ends);
            return Ok(Flow::Stop);
        }
        if step_res == AxisStep::Abort {
            ctx.state.snap_slots.truncate(self.snap_base_slots);
            ctx.state.snap_ends.truncate(self.snap_base_ends);
            return Ok(Flow::Continue);
        }
        match self.exec {
            AxisExec::StreamExists | AxisExec::StreamFirst => Ok(Flow::Continue),
            AxisExec::ProbeExists => {
                if self.cand_count > 0 {
                    exec_ops(ctx, self.cont_pc)
                } else {
                    Ok(Flow::Continue)
                }
            }
            AxisExec::ProbeAbsent => {
                if self.cand_count == 0 {
                    exec_ops(ctx, self.cont_pc)
                } else {
                    Ok(Flow::Continue)
                }
            }
            AxisExec::ProbeCount(n) => {
                if self.cand_count == n as usize {
                    exec_ops(ctx, self.cont_pc)
                } else {
                    Ok(Flow::Continue)
                }
            }
            AxisExec::ProbeMoreThan(n) => {
                if self.cand_count > n as usize {
                    exec_ops(ctx, self.cont_pc)
                } else {
                    Ok(Flow::Continue)
                }
            }
            AxisExec::CollectLast | AxisExec::CollectCount(_) | AxisExec::CollectMoreThan(_) => {
                let ok = match self.exec {
                    AxisExec::CollectLast => self.cand_count > 0,
                    AxisExec::CollectCount(n) => self.cand_count == n as usize,
                    AxisExec::CollectMoreThan(n) => self.cand_count > n as usize,
                    _ => false,
                };
                let mut flow = Flow::Continue;
                if ok {
                    let my_ends = ctx.state.snap_ends.len();
                    for r in self.snap_base_ends..my_ends {
                        let lo = if r == self.snap_base_ends {
                            self.snap_base_slots
                        } else {
                            ctx.state.snap_ends[r - 1]
                        };
                        let hi = ctx.state.snap_ends[r];
                        ctx.state.slots.truncate(self.saved_slots);
                        ctx.state
                            .slots
                            .extend_from_slice(&ctx.state.snap_slots[lo..hi]);
                        flow = exec_ops(ctx, self.cont_pc)?;
                        ctx.state.slots.truncate(self.saved_slots);
                        if flow == Flow::Stop {
                            break;
                        }
                    }
                }
                ctx.state.snap_slots.truncate(self.snap_base_slots);
                ctx.state.snap_ends.truncate(self.snap_base_ends);
                Ok(flow)
            }
        }
    }
}

pub(super) fn exec_end_sub<T: SyntaxTreeServicePort, I: Instruments>(
    ctx: &mut VmCtx<'_, '_, T, I>,
) -> Result<Flow, WalkError> {
    let top = ctx.state.cont_depth - 1;
    if let Some(kf) = ctx.state.key_stack.last()
        && kf.depth == top
    {
        let ok = if kf.wanted == EdgeKeyOwned::Wild {
            true
        } else if let Some(sb) = ctx.state.find_slot(kf.sibling) {
            sibling::eval_key(ctx.tree, ctx.step.source, sb, kf.property)?
                .is_some_and(|k| k == kf.wanted || k == EdgeKeyOwned::Wild)
        } else {
            false
        };
        if !ok {
            return Ok(Flow::Continue);
        }
    }
    match ctx.state.conts[top] {
        EndFrame::Emit => Ok(Flow::Continue),
        EndFrame::Probe { .. } => {
            ctx.state.conts[top] = EndFrame::Probe { hit: true };
            Ok(Flow::Stop)
        }
        EndFrame::Stream {
            cont_pc, anc_delta, ..
        } => {
            let updated = EndFrame::Stream {
                cont_pc,
                anc_delta,
                cand_hit: true,
            };
            ctx.state.cont_depth = top;
            let res = match anc_delta {
                AncDelta::Unchanged => exec_ops(ctx, cont_pc),
                AncDelta::Pushed { saved_extra_len } => {
                    let save_start = ctx.state.anc_save.len();
                    ctx.state
                        .anc_save
                        .extend_from_slice(&ctx.step.extra_ancestors[saved_extra_len..]);
                    ctx.step.extra_ancestors.truncate(saved_extra_len);
                    let r = exec_ops(ctx, cont_pc);
                    ctx.step
                        .extra_ancestors
                        .extend_from_slice(&ctx.state.anc_save[save_start..]);
                    ctx.state.anc_save.truncate(save_start);
                    r
                }
                AncDelta::Truncated {
                    saved_base_len,
                    ne,
                    tail_start,
                    tail_len,
                } => {
                    let cur_base = ctx.step.base_ancestors;
                    let save_start = ctx.state.anc_save.len();
                    ctx.state
                        .anc_save
                        .extend_from_slice(&ctx.step.extra_ancestors[ne..]);
                    ctx.step.extra_ancestors.truncate(ne);
                    ctx.step
                        .extra_ancestors
                        .extend_from_slice(&ctx.state.anc_save[tail_start..tail_start + tail_len]);
                    ctx.step.base_ancestors = &ctx.orig_base[..saved_base_len];
                    let r = exec_ops(ctx, cont_pc);
                    ctx.step.base_ancestors = cur_base;
                    ctx.step.extra_ancestors.truncate(ne);
                    ctx.step
                        .extra_ancestors
                        .extend_from_slice(&ctx.state.anc_save[save_start..]);
                    ctx.state.anc_save.truncate(save_start);
                    r
                }
            };
            ctx.state.conts[top] = updated;
            ctx.state.cont_depth = top + 1;
            res
        }
        EndFrame::Collect { base_slot_len, .. } => {
            ctx.state.conts[top] = EndFrame::Collect {
                base_slot_len,
                cand_hit: true,
            };
            ctx.state
                .snap_slots
                .extend_from_slice(&ctx.state.slots[base_slot_len..]);
            ctx.state.snap_ends.push(ctx.state.snap_slots.len());
            Ok(Flow::Continue)
        }
        EndFrame::CollectKeys {
            base_slot_len,
            sibling,
            property,
            idx,
        } => {
            if let Some(sb) = ctx.state.slots[base_slot_len..]
                .iter()
                .find(|s| s.slot == sibling)
                .copied()
                && let Some(kh) = sibling::eval_key_hash(ctx.tree, ctx.step.source, sb, property)?
            {
                sibling::record_key_hash(&mut ctx.state.sibling_index, kh, idx);
            }
            Ok(Flow::Continue)
        }
    }
}
