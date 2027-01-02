//! Unified `Seal` quantifier state machine (`AxisSession`).

use super::super::interface::MatcherServicePort;
use super::super::schema::{
    AncDelta, AxisStep, CollectKeysBase, EndFrame, MatchFlow, MatchLimit, PcPos, RegIdx, SnapEnd,
    SubLen,
};
use super::super::types::{AxisEval, AxisSession, Cand};
use super::MatcherSessionService;
use crate::direct_match::concepts::program_ir::schema::AncKindsRef;
use crate::direct_match::concepts::vm_ir::schema::AxisExec;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::{Count, Flag};

impl AxisSession {
    /// Apply a single witnessed match to the probe quantifier.
    #[inline]
    pub(super) fn record_probe_hit(&mut self) -> AxisStep {
        self.cand_count.0 += 1;
        match self.exec {
            AxisExec::ProbeAbsent => return AxisStep::Abort,
            AxisExec::ProbeExists => return AxisStep::Done,
            AxisExec::ProbeCount(limit)
                if count_exceeds(self.cand_count, MatchLimit(limit)) == Flag::Raised =>
            {
                return AxisStep::Abort;
            }
            AxisExec::ProbeMoreThan(limit)
                if count_exceeds(self.cand_count, MatchLimit(limit)) == Flag::Raised =>
            {
                return AxisStep::Done;
            }
            AxisExec::ProbeCount(_)
            | AxisExec::ProbeMoreThan(_)
            | AxisExec::StreamExists
            | AxisExec::StreamFirst
            | AxisExec::CollectLast
            | AxisExec::CollectCount(_)
            | AxisExec::CollectMoreThan(_) => {}
        }
        AxisStep::More
    }

    /// Return the quantifier execution mode for this axis session.
    #[inline]
    pub(super) const fn exec(&self) -> AxisExec {
        self.exec
    }

    /// Return `Flag::Raised` once at least one candidate matched this axis session.
    #[inline]
    pub(super) const fn has_hit(&self) -> Flag {
        if self.cand_count.0 > 0 {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
}

/// Test whether `count` strictly exceeds a `MatchLimit` cardinality bound without `as` casts.
#[inline]
pub(super) fn count_exceeds(count: Count, limit: MatchLimit) -> Flag {
    if usize::try_from(limit.0).is_ok_and(|bound| count.0 > bound) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Test whether `count` equals a `MatchLimit` cardinality bound without `as` casts.
#[inline]
pub(super) fn count_equals(count: Count, limit: MatchLimit) -> Flag {
    if usize::try_from(limit.0).is_ok_and(|bound| count.0 == bound) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

impl<Owner, T> MatcherSessionService<'_, Owner, T>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    /// Initialize a new `AxisSession` frame at instruction `pc`.
    #[inline]
    pub(super) fn begin_axis(
        &mut self,
        dst: RegIdx,
        pc: Count,
        sub_len: SubLen,
        exec: AxisExec,
    ) -> Result<AxisSession, WalkError> {
        let cont_pc = pc.0 + usize::from(sub_len.0);
        let Ok(end_raw) = u16::try_from(cont_pc.saturating_sub(1)) else {
            return Err(WalkError::Library);
        };
        let saved_anc_counts = self.state.save_anc_counts();
        Ok(AxisSession {
            dst: Count(usize::from(dst.0)),
            sub_pc: Count(pc.0 + 1),
            cont_pc: Count(cont_pc),
            end_pc: PcPos(end_raw),
            exec,
            saved_slots: self.state.slots.len(),
            saved_anc_pool: Count(self.state.anc_pool.len()),
            saved_anc_counts,
            cand_count: Count(0),
            snap_base_slots: Count(self.state.snap_slots.len()),
            snap_base_ends: Count(self.state.snap_ends.len()),
            anc_delta: AncDelta::Unchanged,
            key_pushed: Flag::Lowered,
        })
    }

    /// Evaluate one candidate under a `Probe*` quantifier frame.
    #[inline]
    fn step_cand_probe(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        depth: Count,
    ) -> Result<AxisStep, WalkError> {
        let cand_anc_pool = Count(self.state.anc_pool.len());
        let frame_slot = self
            .state
            .conts
            .get_mut(depth.0)
            .ok_or(WalkError::Library)?;
        *frame_slot = EndFrame::Probe { hit: Flag::Lowered };
        self.state.cont_depth = Count(depth.0 + 1);
        let exec_res = self.exec_ops(axis.run, axis.sess.sub_pc);
        self.state.cont_depth = depth;
        self.state.truncate_slots(axis.sess.saved_slots);
        self.state.unwind_anc_pool(cand_anc_pool);
        match exec_res? {
            MatchFlow::Continue | MatchFlow::Stop => {}
        }
        if matches!(
            self.state.conts.get(depth.0),
            Some(EndFrame::Probe { hit: Flag::Raised })
        ) {
            return Ok(axis.sess.record_probe_hit());
        }
        Ok(AxisStep::More)
    }

    /// Evaluate one candidate under a `Stream*` quantifier frame.
    #[inline]
    fn step_cand_stream(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        depth: Count,
    ) -> Result<AxisStep, WalkError> {
        let cand_anc_pool = Count(self.state.anc_pool.len());
        let prev_ckb = self.state.collect_keys_base;
        let restore_ckb = if axis.sess.exec == AxisExec::StreamFirst {
            self.state.collect_keys_base = CollectKeysBase::Inactive;
            prev_ckb
        } else {
            CollectKeysBase::Inactive
        };
        let frame_slot = self
            .state
            .conts
            .get_mut(depth.0)
            .ok_or(WalkError::Library)?;
        *frame_slot = EndFrame::Stream {
            cont_pc: axis.sess.cont_pc,
            anc_delta: axis.sess.anc_delta,
            cand_hit: Flag::Lowered,
            restore_ckb,
            saved_anc_counts: axis.sess.saved_anc_counts,
        };
        self.state.cont_depth = Count(depth.0 + 1);
        let flow_res = self.exec_ops(axis.run, axis.sess.sub_pc);
        self.state.collect_keys_base = prev_ckb;
        self.state.cont_depth = depth;
        self.state.truncate_slots(axis.sess.saved_slots);
        self.state.unwind_anc_pool(cand_anc_pool);
        let flow = flow_res?;
        if matches!(
            self.state.conts.get(depth.0),
            Some(EndFrame::Stream {
                cand_hit: Flag::Raised,
                ..
            })
        ) {
            axis.sess.cand_count.0 += 1;
            if flow == MatchFlow::Stop {
                return Ok(AxisStep::PropagateStop);
            }
            if axis.sess.exec == AxisExec::StreamFirst {
                return Ok(AxisStep::Done);
            }
        } else if flow == MatchFlow::Stop {
            return Ok(AxisStep::PropagateStop);
        } else {
            // Candidate did not match; continue scanning remaining candidates.
        }
        Ok(AxisStep::More)
    }

    /// Replace an earlier `CollectLast` candidate's snapshots and compact its `anc_pool` slice in place.
    fn replace_collect_last_snapshot(
        &mut self,
        sess: &AxisSession,
        cand_snap_slots: Count,
        cand_snap_ends: Count,
        cand_anc_pool: Count,
    ) -> Result<(), WalkError> {
        let new_slot_end = self.state.snap_slots.len();
        let slot_delta = cand_snap_slots
            .0
            .checked_sub(sess.snap_base_slots.0)
            .ok_or(WalkError::Library)?;
        let new_slot_len = new_slot_end
            .checked_sub(cand_snap_slots.0)
            .ok_or(WalkError::Library)?;
        self.state
            .snap_slots
            .copy_within(cand_snap_slots.0..new_slot_end, sess.snap_base_slots.0);
        let outer_pin = sess
            .snap_base_ends
            .0
            .checked_sub(1)
            .and_then(|idx| self.state.snap_ends.get(idx))
            .map_or(0, |end| end.anc_end.0);
        let base_anc = sess.saved_anc_pool.0.max(outer_pin);
        let anc_delta = cand_anc_pool.0.saturating_sub(base_anc);
        let new_anc_end = self.state.anc_pool.len();
        let new_anc_len = new_anc_end.saturating_sub(cand_anc_pool.0);
        if anc_delta > 0 && new_anc_end >= cand_anc_pool.0 {
            self.state
                .anc_pool
                .copy_within(cand_anc_pool.0..new_anc_end, base_anc);
            let Ok(anc_delta_u32) = u32::try_from(anc_delta) else {
                return Err(WalkError::Library);
            };
            let Ok(cand_anc_u32) = u32::try_from(cand_anc_pool.0) else {
                return Err(WalkError::Library);
            };
            let dst_slots = self
                .state
                .snap_slots
                .get_mut(sess.snap_base_slots.0..sess.snap_base_slots.0 + new_slot_len)
                .ok_or(WalkError::Library)?;
            for bound in dst_slots {
                if let AncKindsRef::Range { start, len } = bound.anc_ref
                    && start >= cand_anc_u32
                {
                    let shifted = start.checked_sub(anc_delta_u32).ok_or(WalkError::Library)?;
                    bound.anc_ref = AncKindsRef::Range {
                        start: shifted,
                        len,
                    };
                }
            }
        }
        let count = self
            .state
            .snap_ends
            .len()
            .checked_sub(cand_snap_ends.0)
            .ok_or(WalkError::Library)?;
        for offset in 0..count {
            let src_end = self
                .state
                .snap_ends
                .get(cand_snap_ends.0 + offset)
                .copied()
                .ok_or(WalkError::Library)?;
            let dst_end = self
                .state
                .snap_ends
                .get_mut(sess.snap_base_ends.0 + offset)
                .ok_or(WalkError::Library)?;
            let shifted_slots = src_end
                .slots_end
                .0
                .checked_sub(slot_delta)
                .ok_or(WalkError::Library)?;
            let shifted_anc = if src_end.anc_end.0 >= cand_anc_pool.0 {
                src_end
                    .anc_end
                    .0
                    .checked_sub(anc_delta)
                    .ok_or(WalkError::Library)?
            } else {
                src_end.anc_end.0
            };
            *dst_end = SnapEnd {
                slots_end: Count(shifted_slots),
                anc_end: Count(shifted_anc),
            };
        }
        self.state.truncate_snaps(
            Count(sess.snap_base_slots.0 + new_slot_len),
            Count(sess.snap_base_ends.0 + count),
        );
        if anc_delta > 0 && new_anc_end >= cand_anc_pool.0 {
            self.state.unwind_anc_pool(Count(base_anc + new_anc_len));
        }
        Ok(())
    }

    /// Evaluate one candidate under a `Collect*` quantifier frame.
    #[inline]
    fn step_cand_collect(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        depth: Count,
    ) -> Result<AxisStep, WalkError> {
        let cand_snap_slots = Count(self.state.snap_slots.len());
        let cand_snap_ends = Count(self.state.snap_ends.len());
        let cand_anc_pool = Count(self.state.anc_pool.len());
        let frame_slot = self
            .state
            .conts
            .get_mut(depth.0)
            .ok_or(WalkError::Library)?;
        *frame_slot = EndFrame::Collect {
            base_slot_len: axis.sess.saved_slots,
            cand_hit: Flag::Lowered,
        };
        self.state.cont_depth = Count(depth.0 + 1);
        let prev_ckb = self.state.collect_keys_base;
        self.state.collect_keys_base = CollectKeysBase::Inactive;
        let exec_res = self.exec_ops(axis.run, axis.sess.sub_pc);
        self.state.collect_keys_base = prev_ckb;
        self.state.cont_depth = depth;
        self.state.truncate_slots(axis.sess.saved_slots);
        let cand_matched = matches!(
            self.state.conts.get(depth.0),
            Some(EndFrame::Collect {
                cand_hit: Flag::Raised,
                ..
            })
        );
        if !cand_matched {
            self.state.unwind_anc_pool(cand_anc_pool);
        }
        match exec_res? {
            MatchFlow::Continue | MatchFlow::Stop => {}
        }
        if cand_matched {
            axis.sess.cand_count.0 += 1;
            if axis.sess.exec == AxisExec::CollectLast
                && cand_snap_ends.0 > axis.sess.snap_base_ends.0
            {
                self.replace_collect_last_snapshot(
                    &axis.sess,
                    cand_snap_slots,
                    cand_snap_ends,
                    cand_anc_pool,
                )?;
            }
            if let AxisExec::CollectCount(limit) = axis.sess.exec
                && count_exceeds(axis.sess.cand_count, MatchLimit(limit)) == Flag::Raised
            {
                return Ok(AxisStep::Abort);
            }
        }
        Ok(AxisStep::More)
    }

    /// Bind `cand` into `axis.sess.dst`, execute the sealed sub-block, and update quantifier state.
    #[inline]
    pub(super) fn step_cand(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        cand: Cand<T::Node>,
    ) -> Result<AxisStep, WalkError> {
        self.state.set_reg(axis.sess.dst, cand);
        self.state.truncate_slots(axis.sess.saved_slots);
        let depth = self.state.cont_depth;
        let end_slot = self
            .state
            .cont_end_pc
            .get_mut(depth.0)
            .ok_or(WalkError::Library)?;
        *end_slot = axis.sess.end_pc;
        match axis.sess.exec {
            AxisExec::ProbeExists
            | AxisExec::ProbeAbsent
            | AxisExec::ProbeCount(_)
            | AxisExec::ProbeMoreThan(_) => self.step_cand_probe(axis, depth),
            AxisExec::StreamExists | AxisExec::StreamFirst => self.step_cand_stream(axis, depth),
            AxisExec::CollectLast | AxisExec::CollectCount(_) | AxisExec::CollectMoreThan(_) => {
                self.step_cand_collect(axis, depth)
            }
        }
    }

    /// Preserve snapshots appended by an enclosing `Collect*` axis during inner snapshot replay.
    fn compact_outer_replayed_snapshots(
        &mut self,
        my_slots_base: Count,
        my_slots_end: Count,
        my_ends_base: Count,
        my_ends_end: Count,
    ) -> Result<(), WalkError> {
        let after_slots = self.state.snap_slots.len();
        let after_ends = self.state.snap_ends.len();
        let outer_slots_len = after_slots
            .checked_sub(my_slots_end.0)
            .ok_or(WalkError::Library)?;
        let slot_shift = my_slots_end
            .0
            .checked_sub(my_slots_base.0)
            .ok_or(WalkError::Library)?;
        self.state
            .snap_slots
            .copy_within(my_slots_end.0..after_slots, my_slots_base.0);
        let outer_ends_len = after_ends
            .checked_sub(my_ends_end.0)
            .ok_or(WalkError::Library)?;
        for offset in 0..outer_ends_len {
            let src = self
                .state
                .snap_ends
                .get(my_ends_end.0 + offset)
                .copied()
                .ok_or(WalkError::Library)?;
            let dst = self
                .state
                .snap_ends
                .get_mut(my_ends_base.0 + offset)
                .ok_or(WalkError::Library)?;
            let shifted_slots = src
                .slots_end
                .0
                .checked_sub(slot_shift)
                .ok_or(WalkError::Library)?;
            *dst = SnapEnd {
                slots_end: Count(shifted_slots),
                anc_end: src.anc_end,
            };
        }
        self.state.truncate_snaps(
            Count(my_slots_base.0 + outer_slots_len),
            Count(my_ends_base.0 + outer_ends_len),
        );
        Ok(())
    }

    /// Replay collected slot snapshots for `Collect*` quantifiers and preserve any enclosing snapshots.
    fn finish_axis_collect(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
    ) -> Result<MatchFlow, WalkError> {
        let ok = match axis.sess.exec {
            AxisExec::CollectLast => axis.sess.cand_count.0 > 0,
            AxisExec::CollectCount(limit) => {
                count_equals(axis.sess.cand_count, MatchLimit(limit)) == Flag::Raised
            }
            AxisExec::CollectMoreThan(limit) => {
                count_exceeds(axis.sess.cand_count, MatchLimit(limit)) == Flag::Raised
            }
            AxisExec::ProbeExists
            | AxisExec::ProbeAbsent
            | AxisExec::ProbeCount(_)
            | AxisExec::ProbeMoreThan(_)
            | AxisExec::StreamExists
            | AxisExec::StreamFirst => false,
        };
        let my_slots_base = axis.sess.snap_base_slots;
        let my_slots_end = Count(self.state.snap_slots.len());
        let my_ends_base = axis.sess.snap_base_ends;
        let my_ends_end = Count(self.state.snap_ends.len());
        let mut flow = MatchFlow::Continue;
        if ok {
            for snap_idx in my_ends_base.0..my_ends_end.0 {
                let lo = if snap_idx == my_ends_base.0 {
                    my_slots_base.0
                } else {
                    self.state
                        .snap_ends
                        .get(snap_idx.saturating_sub(1))
                        .copied()
                        .ok_or(WalkError::Library)?
                        .slots_end
                        .0
                };
                let hi = self
                    .state
                    .snap_ends
                    .get(snap_idx)
                    .copied()
                    .ok_or(WalkError::Library)?
                    .slots_end
                    .0;
                let replay_anc_base = Count(self.state.anc_pool.len());
                self.state.truncate_slots(axis.sess.saved_slots);
                let slice = self
                    .state
                    .snap_slots
                    .get(lo..hi)
                    .ok_or(WalkError::Library)?;
                self.state.slots.extend_from_slice(slice);
                let replay_res = self.exec_ops(axis.run, axis.sess.cont_pc);
                self.state.truncate_slots(axis.sess.saved_slots);
                self.state.unwind_anc_pool(replay_anc_base);
                flow = replay_res?;
                if flow == MatchFlow::Stop {
                    break;
                }
            }
        }
        if self.state.snap_ends.len() > my_ends_end.0 {
            self.compact_outer_replayed_snapshots(
                my_slots_base,
                my_slots_end,
                my_ends_base,
                my_ends_end,
            )?;
        } else {
            self.state.truncate_snaps(my_slots_base, my_ends_base);
        }
        self.state.unwind_anc_pool(axis.sess.saved_anc_pool);
        Ok(flow)
    }

    /// Finalize `axis.sess` after axis iteration finishes, flushing snapshots and invoking continuations.
    #[inline]
    pub(super) fn finish_axis(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        step_res: AxisStep,
    ) -> Result<MatchFlow, WalkError> {
        let restore_res = self.state.restore_anc_counts(axis.sess.saved_anc_counts);
        if axis.sess.key_pushed == Flag::Raised {
            drop(self.state.key_stack.pop());
        }
        restore_res?;
        if step_res == AxisStep::PropagateStop {
            self.state
                .truncate_snaps(axis.sess.snap_base_slots, axis.sess.snap_base_ends);
            self.state.unwind_anc_pool(axis.sess.saved_anc_pool);
            return Ok(MatchFlow::Stop);
        }
        if step_res == AxisStep::Abort {
            self.state
                .truncate_snaps(axis.sess.snap_base_slots, axis.sess.snap_base_ends);
            self.state.unwind_anc_pool(axis.sess.saved_anc_pool);
            return Ok(MatchFlow::Continue);
        }
        match axis.sess.exec {
            AxisExec::StreamExists | AxisExec::StreamFirst => Ok(MatchFlow::Continue),
            AxisExec::ProbeExists => {
                if axis.sess.cand_count.0 > 0 {
                    self.exec_ops(axis.run, axis.sess.cont_pc)
                } else {
                    Ok(MatchFlow::Continue)
                }
            }
            AxisExec::ProbeAbsent => {
                if axis.sess.cand_count.0 == 0 {
                    self.exec_ops(axis.run, axis.sess.cont_pc)
                } else {
                    Ok(MatchFlow::Continue)
                }
            }
            AxisExec::ProbeCount(limit) => {
                if count_equals(axis.sess.cand_count, MatchLimit(limit)) == Flag::Raised {
                    self.exec_ops(axis.run, axis.sess.cont_pc)
                } else {
                    Ok(MatchFlow::Continue)
                }
            }
            AxisExec::ProbeMoreThan(limit) => {
                if count_exceeds(axis.sess.cand_count, MatchLimit(limit)) == Flag::Raised {
                    self.exec_ops(axis.run, axis.sess.cont_pc)
                } else {
                    Ok(MatchFlow::Continue)
                }
            }
            AxisExec::CollectLast | AxisExec::CollectCount(_) | AxisExec::CollectMoreThan(_) => {
                self.finish_axis_collect(axis)
            }
        }
    }
}
