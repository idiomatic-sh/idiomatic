//! Unified `Seal` quantifier state machine (`AxisSession`).

use super::MatcherSessionService;
use super::super::interface::MatcherServicePort;
use super::super::types::{
    AncDelta, AxisSession, AxisStep, Cand, EndFrame, MatchFlow, PcPos, RegIdx, SubLen, VmRun,
};
use crate::direct_match::concepts::vm_ir::schema::AxisExec;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::{Count, Flag};

impl AxisSession {
    #[inline]
    pub(super) const fn exec(&self) -> AxisExec {
        self.exec
    }

    #[inline]
    pub(super) const fn has_hit(&self) -> Flag {
        if self.cand_count.0 > 0 {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
}

impl<Owner: MatcherServicePort, T: SyntaxTreeServicePort> MatcherSessionService<'_, Owner, T> {
    #[inline]
    pub(super) fn begin_axis(
        &self,
        dst: RegIdx,
        pc: Count,
        sub_len: SubLen,
        exec: AxisExec,
    ) -> AxisSession {
        let cont_pc = pc.0 + usize::from(sub_len.0);
        AxisSession {
            dst: Count(usize::from(dst.0)),
            sub_pc: Count(pc.0 + 1),
            cont_pc: Count(cont_pc),
            end_pc: PcPos(u16::try_from(cont_pc - 1).unwrap_or(u16::MAX)),
            exec,
            saved_slots: Count(self.state.slots.len()),
            cand_count: Count(0),
            snap_base_slots: Count(self.state.snap_slots.len()),
            snap_base_ends: Count(self.state.snap_ends.len()),
            anc_delta: AncDelta::Unchanged,
            key_pushed: Flag::Lowered,
        }
    }

    #[inline]
    pub(super) fn step_cand(
        &mut self,
        run: &mut VmRun<'_, '_, T::Node>,
        sess: &mut AxisSession,
        cand: Cand<T::Node>,
    ) -> Result<AxisStep, WalkError> {
        self.state.set_reg(sess.dst, cand);
        self.state.slots.truncate(sess.saved_slots.0);
        let depth = self.state.cont_depth.0;
        self.state.cont_end_pc[depth] = sess.end_pc;
        match sess.exec {
            AxisExec::ProbeExists
            | AxisExec::ProbeAbsent
            | AxisExec::ProbeCount(_)
            | AxisExec::ProbeMoreThan(_) => {
                self.state.conts[depth] = EndFrame::Probe { hit: Flag::Lowered };
                self.state.cont_depth = Count(depth + 1);
                match self.exec_ops(run, sess.sub_pc)? {
                    MatchFlow::Continue | MatchFlow::Stop => {}
                }
                self.state.cont_depth = Count(depth);
                self.state.slots.truncate(sess.saved_slots.0);
                if matches!(self.state.conts[depth], EndFrame::Probe { hit: Flag::Raised }) {
                    sess.cand_count.0 += 1;
                    match sess.exec {
                        AxisExec::ProbeAbsent => return Ok(AxisStep::Abort),
                        AxisExec::ProbeExists => return Ok(AxisStep::Done),
                        AxisExec::ProbeCount(n) if sess.cand_count.0 > n as usize => {
                            return Ok(AxisStep::Abort);
                        }
                        AxisExec::ProbeMoreThan(n) if sess.cand_count.0 > n as usize => {
                            return Ok(AxisStep::Done);
                        }
                        _ => {}
                    }
                }
                Ok(AxisStep::More)
            }
            AxisExec::StreamExists | AxisExec::StreamFirst => {
                self.state.conts[depth] = EndFrame::Stream {
                    cont_pc: sess.cont_pc,
                    anc_delta: sess.anc_delta,
                    cand_hit: Flag::Lowered,
                };
                self.state.cont_depth = Count(depth + 1);
                let flow = self.exec_ops(run, sess.sub_pc)?;
                self.state.cont_depth = Count(depth);
                self.state.slots.truncate(sess.saved_slots.0);
                if flow == MatchFlow::Stop {
                    return Ok(AxisStep::PropagateStop);
                }
                if matches!(
                    self.state.conts[depth],
                    EndFrame::Stream {
                        cand_hit: Flag::Raised,
                        ..
                    }
                ) && sess.exec == AxisExec::StreamFirst
                {
                    return Ok(AxisStep::Done);
                }
                Ok(AxisStep::More)
            }
            AxisExec::CollectLast | AxisExec::CollectCount(_) | AxisExec::CollectMoreThan(_) => {
                let cand_snap_slots = self.state.snap_slots.len();
                let cand_snap_ends = self.state.snap_ends.len();
                self.state.conts[depth] = EndFrame::Collect {
                    base_slot_len: sess.saved_slots,
                    cand_hit: Flag::Lowered,
                };
                self.state.cont_depth = Count(depth + 1);
                match self.exec_ops(run, sess.sub_pc)? {
                    MatchFlow::Continue | MatchFlow::Stop => {}
                }
                self.state.cont_depth = Count(depth);
                self.state.slots.truncate(sess.saved_slots.0);
                if matches!(
                    self.state.conts[depth],
                    EndFrame::Collect {
                        cand_hit: Flag::Raised,
                        ..
                    }
                ) {
                    sess.cand_count.0 += 1;
                    if sess.exec == AxisExec::CollectLast
                        && cand_snap_ends > sess.snap_base_ends.0
                    {
                        let new_slot_end = self.state.snap_slots.len();
                        let delta = cand_snap_slots - sess.snap_base_slots.0;
                        self.state
                            .snap_slots
                            .copy_within(cand_snap_slots..new_slot_end, sess.snap_base_slots.0);
                        self.state.snap_slots.truncate(
                            sess.snap_base_slots.0 + (new_slot_end - cand_snap_slots),
                        );
                        let count = self.state.snap_ends.len() - cand_snap_ends;
                        for i in 0..count {
                            self.state.snap_ends[sess.snap_base_ends.0 + i] =
                                Count(self.state.snap_ends[cand_snap_ends + i].0 - delta);
                        }
                        self.state.snap_ends.truncate(sess.snap_base_ends.0 + count);
                    }
                    if matches!(sess.exec, AxisExec::CollectCount(n) if sess.cand_count.0 > n as usize)
                    {
                        return Ok(AxisStep::Abort);
                    }
                }
                Ok(AxisStep::More)
            }
        }
    }

    pub(super) fn finish_axis(
        &mut self,
        run: &mut VmRun<'_, '_, T::Node>,
        sess: AxisSession,
        step_res: AxisStep,
    ) -> Result<MatchFlow, WalkError> {
        if sess.key_pushed == Flag::Raised {
            drop(self.state.key_stack.pop());
        }
        if step_res == AxisStep::PropagateStop {
            self.state.snap_slots.truncate(sess.snap_base_slots.0);
            self.state.snap_ends.truncate(sess.snap_base_ends.0);
            return Ok(MatchFlow::Stop);
        }
        if step_res == AxisStep::Abort {
            self.state.snap_slots.truncate(sess.snap_base_slots.0);
            self.state.snap_ends.truncate(sess.snap_base_ends.0);
            return Ok(MatchFlow::Continue);
        }
        match sess.exec {
            AxisExec::StreamExists | AxisExec::StreamFirst => Ok(MatchFlow::Continue),
            AxisExec::ProbeExists => {
                if sess.cand_count.0 > 0 {
                    self.exec_ops(run, sess.cont_pc)
                } else {
                    Ok(MatchFlow::Continue)
                }
            }
            AxisExec::ProbeAbsent => {
                if sess.cand_count.0 == 0 {
                    self.exec_ops(run, sess.cont_pc)
                } else {
                    Ok(MatchFlow::Continue)
                }
            }
            AxisExec::ProbeCount(n) => {
                if sess.cand_count.0 == n as usize {
                    self.exec_ops(run, sess.cont_pc)
                } else {
                    Ok(MatchFlow::Continue)
                }
            }
            AxisExec::ProbeMoreThan(n) => {
                if sess.cand_count.0 > n as usize {
                    self.exec_ops(run, sess.cont_pc)
                } else {
                    Ok(MatchFlow::Continue)
                }
            }
            AxisExec::CollectLast | AxisExec::CollectCount(_) | AxisExec::CollectMoreThan(_) => {
                let ok = match sess.exec {
                    AxisExec::CollectLast => sess.cand_count.0 > 0,
                    AxisExec::CollectCount(n) => sess.cand_count.0 == n as usize,
                    AxisExec::CollectMoreThan(n) => sess.cand_count.0 > n as usize,
                    _ => false,
                };
                let mut flow = MatchFlow::Continue;
                if ok {
                    let my_ends = self.state.snap_ends.len();
                    for r in sess.snap_base_ends.0..my_ends {
                        let lo = if r == sess.snap_base_ends.0 {
                            sess.snap_base_slots.0
                        } else {
                            self.state.snap_ends[r - 1].0
                        };
                        let hi = self.state.snap_ends[r].0;
                        self.state.slots.truncate(sess.saved_slots.0);
                        self.state
                            .slots
                            .extend_from_slice(&self.state.snap_slots[lo..hi]);
                        flow = self.exec_ops(run, sess.cont_pc)?;
                        self.state.slots.truncate(sess.saved_slots.0);
                        if flow == MatchFlow::Stop {
                            break;
                        }
                    }
                }
                self.state.snap_slots.truncate(sess.snap_base_slots.0);
                self.state.snap_ends.truncate(sess.snap_base_ends.0);
                Ok(flow)
            }
        }
    }
}
