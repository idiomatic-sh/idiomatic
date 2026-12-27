//! Unified `Seal` quantifier state machine (`AxisSession`).

use super::super::interface::MatcherServicePort;
use super::super::types::{
    AncDelta, AxisEval, AxisSession, AxisStep, Cand, CollectKeysBase, EndFrame, MatchFlow, PcPos,
    RegIdx, SnapEnd, SubLen,
};
use super::MatcherSessionService;
use crate::direct_match::concepts::vm_ir::schema::AxisExec;
use crate::direct_match::schema::MatcherObserver;
use crate::direct_match::schema::internal::AncKindsRef;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::{Count, Flag};

impl AxisSession {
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

/// Test whether `count` strictly exceeds a `u32` cardinality bound without `as` casts.
#[inline]
fn count_exceeds(count: usize, limit: u32) -> Flag {
    if usize::try_from(limit).is_ok_and(|bound| count > bound) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Test whether `count` equals a `u32` cardinality bound without `as` casts.
#[inline]
fn count_equals(count: usize, limit: u32) -> Flag {
    if usize::try_from(limit).is_ok_and(|bound| count == bound) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Borrowed execution stage for `session.rs`.
pub(super) struct SessionStage<'m, S> {
    /// Borrowed matcher session service.
    pub(super) svc: &'m mut S,
}

impl<Owner, T, O> SessionStage<'_, MatcherSessionService<'_, Owner, T, O>>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
    O: MatcherObserver,
{
    /// Initialize a new `AxisSession` frame at instruction `pc`.
    #[inline]
    pub(super) fn begin_axis(
        &mut self,
        dst: RegIdx,
        pc: Count,
        sub_len: SubLen,
        exec: AxisExec,
    ) -> AxisSession {
        let cont_pc = pc.0 + usize::from(sub_len.0);
        let saved_anc_counts = self.svc.state.save_anc_counts();
        AxisSession {
            dst: Count(usize::from(dst.0)),
            sub_pc: Count(pc.0 + 1),
            cont_pc: Count(cont_pc),
            end_pc: PcPos(u16::try_from(cont_pc.saturating_sub(1)).unwrap_or(u16::MAX)),
            exec,
            saved_slots: Count(self.svc.state.slots.len()),
            saved_anc_pool: Count(self.svc.state.anc_pool.len()),
            saved_anc_counts,
            cand_count: Count(0),
            snap_base_slots: Count(self.svc.state.snap_slots.len()),
            snap_base_ends: Count(self.svc.state.snap_ends.len()),
            anc_delta: AncDelta::Unchanged,
            key_pushed: Flag::Lowered,
        }
    }

    /// Evaluate one candidate under a `Probe*` quantifier frame.
    #[inline]
    fn step_cand_probe(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        depth: usize,
    ) -> Result<AxisStep, WalkError> {
        let cand_anc_pool = self.svc.state.anc_pool.len();
        let frame_slot = self
            .svc
            .state
            .conts
            .get_mut(depth)
            .ok_or(WalkError::Library)?;
        *frame_slot = EndFrame::Probe { hit: Flag::Lowered };
        self.svc.state.cont_depth = Count(depth + 1);
        let exec_res =
            super::dispatch::DispatchStage { svc: self.svc }.exec_ops(axis.run, axis.sess.sub_pc);
        self.svc.state.cont_depth = Count(depth);
        self.svc.state.truncate_slots(axis.sess.saved_slots.0);
        self.svc.state.unwind_anc_pool(cand_anc_pool);
        match exec_res? {
            MatchFlow::Continue | MatchFlow::Stop => {}
        }
        if matches!(
            self.svc.state.conts.get(depth),
            Some(EndFrame::Probe { hit: Flag::Raised })
        ) {
            axis.sess.cand_count.0 += 1;
            match axis.sess.exec {
                AxisExec::ProbeAbsent => return Ok(AxisStep::Abort),
                AxisExec::ProbeExists => return Ok(AxisStep::Done),
                AxisExec::ProbeCount(limit)
                    if count_exceeds(axis.sess.cand_count.0, limit) == Flag::Raised =>
                {
                    return Ok(AxisStep::Abort);
                }
                AxisExec::ProbeMoreThan(limit)
                    if count_exceeds(axis.sess.cand_count.0, limit) == Flag::Raised =>
                {
                    return Ok(AxisStep::Done);
                }
                AxisExec::ProbeCount(_)
                | AxisExec::ProbeMoreThan(_)
                | AxisExec::StreamExists
                | AxisExec::StreamFirst
                | AxisExec::CollectLast
                | AxisExec::CollectCount(_)
                | AxisExec::CollectMoreThan(_) => {}
            }
        }
        Ok(AxisStep::More)
    }

    /// Evaluate one candidate under a `Stream*` quantifier frame.
    #[inline]
    fn step_cand_stream(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        depth: usize,
    ) -> Result<AxisStep, WalkError> {
        let cand_anc_pool = self.svc.state.anc_pool.len();
        let prev_ckb = self.svc.state.collect_keys_base;
        let restore_ckb = if axis.sess.exec == AxisExec::StreamFirst {
            self.svc.state.collect_keys_base = CollectKeysBase::Inactive;
            prev_ckb
        } else {
            CollectKeysBase::Inactive
        };
        let frame_slot = self
            .svc
            .state
            .conts
            .get_mut(depth)
            .ok_or(WalkError::Library)?;
        *frame_slot = EndFrame::Stream {
            cont_pc: axis.sess.cont_pc,
            anc_delta: axis.sess.anc_delta,
            cand_hit: Flag::Lowered,
            restore_ckb,
            saved_anc_counts: axis.sess.saved_anc_counts,
        };
        self.svc.state.cont_depth = Count(depth + 1);
        let flow_res =
            super::dispatch::DispatchStage { svc: self.svc }.exec_ops(axis.run, axis.sess.sub_pc);
        self.svc.state.collect_keys_base = prev_ckb;
        self.svc.state.cont_depth = Count(depth);
        self.svc.state.truncate_slots(axis.sess.saved_slots.0);
        self.svc.state.unwind_anc_pool(cand_anc_pool);
        let flow = flow_res?;
        if matches!(
            self.svc.state.conts.get(depth),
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
        cand_snap_slots: usize,
        cand_snap_ends: usize,
        cand_anc_pool: usize,
    ) -> Result<(), WalkError> {
        let new_slot_end = self.svc.state.snap_slots.len();
        let slot_delta = cand_snap_slots
            .checked_sub(sess.snap_base_slots.0)
            .ok_or(WalkError::Library)?;
        let new_slot_len = new_slot_end
            .checked_sub(cand_snap_slots)
            .ok_or(WalkError::Library)?;
        self.svc
            .state
            .snap_slots
            .copy_within(cand_snap_slots..new_slot_end, sess.snap_base_slots.0);
        let outer_pin = sess
            .snap_base_ends
            .0
            .checked_sub(1)
            .and_then(|idx| self.svc.state.snap_ends.get(idx))
            .map_or(0, |end| end.anc_end.0);
        let base_anc = sess.saved_anc_pool.0.max(outer_pin);
        let anc_delta = cand_anc_pool.saturating_sub(base_anc);
        let new_anc_end = self.svc.state.anc_pool.len();
        let new_anc_len = new_anc_end.saturating_sub(cand_anc_pool);
        if anc_delta > 0 && new_anc_end >= cand_anc_pool {
            self.svc
                .state
                .anc_pool
                .copy_within(cand_anc_pool..new_anc_end, base_anc);
            let anc_delta_u32 = u32::try_from(anc_delta).ok().ok_or(WalkError::Library)?;
            let cand_anc_u32 = u32::try_from(cand_anc_pool)
                .ok()
                .ok_or(WalkError::Library)?;
            let dst_slots = self
                .svc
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
            .svc
            .state
            .snap_ends
            .len()
            .checked_sub(cand_snap_ends)
            .ok_or(WalkError::Library)?;
        for offset in 0..count {
            let src_end = self
                .svc
                .state
                .snap_ends
                .get(cand_snap_ends + offset)
                .copied()
                .ok_or(WalkError::Library)?;
            let dst_end = self
                .svc
                .state
                .snap_ends
                .get_mut(sess.snap_base_ends.0 + offset)
                .ok_or(WalkError::Library)?;
            let shifted_slots = src_end
                .slots_end
                .0
                .checked_sub(slot_delta)
                .ok_or(WalkError::Library)?;
            let shifted_anc = if src_end.anc_end.0 >= cand_anc_pool {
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
        self.svc.state.truncate_snaps(
            sess.snap_base_slots.0 + new_slot_len,
            sess.snap_base_ends.0 + count,
        );
        if anc_delta > 0 && new_anc_end >= cand_anc_pool {
            self.svc.state.unwind_anc_pool(base_anc + new_anc_len);
        }
        Ok(())
    }

    /// Evaluate one candidate under a `Collect*` quantifier frame.
    #[inline]
    fn step_cand_collect(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        depth: usize,
    ) -> Result<AxisStep, WalkError> {
        let cand_snap_slots = self.svc.state.snap_slots.len();
        let cand_snap_ends = self.svc.state.snap_ends.len();
        let cand_anc_pool = self.svc.state.anc_pool.len();
        let frame_slot = self
            .svc
            .state
            .conts
            .get_mut(depth)
            .ok_or(WalkError::Library)?;
        *frame_slot = EndFrame::Collect {
            base_slot_len: axis.sess.saved_slots,
            cand_hit: Flag::Lowered,
        };
        self.svc.state.cont_depth = Count(depth + 1);
        let prev_ckb = self.svc.state.collect_keys_base;
        self.svc.state.collect_keys_base = CollectKeysBase::Inactive;
        let exec_res =
            super::dispatch::DispatchStage { svc: self.svc }.exec_ops(axis.run, axis.sess.sub_pc);
        self.svc.state.collect_keys_base = prev_ckb;
        self.svc.state.cont_depth = Count(depth);
        self.svc.state.truncate_slots(axis.sess.saved_slots.0);
        let cand_matched = matches!(
            self.svc.state.conts.get(depth),
            Some(EndFrame::Collect {
                cand_hit: Flag::Raised,
                ..
            })
        );
        if !cand_matched {
            self.svc.state.unwind_anc_pool(cand_anc_pool);
        }
        match exec_res? {
            MatchFlow::Continue | MatchFlow::Stop => {}
        }
        if cand_matched {
            axis.sess.cand_count.0 += 1;
            if axis.sess.exec == AxisExec::CollectLast
                && cand_snap_ends > axis.sess.snap_base_ends.0
            {
                self.replace_collect_last_snapshot(
                    &axis.sess,
                    cand_snap_slots,
                    cand_snap_ends,
                    cand_anc_pool,
                )?;
            }
            if let AxisExec::CollectCount(limit) = axis.sess.exec
                && count_exceeds(axis.sess.cand_count.0, limit) == Flag::Raised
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
        self.svc.state.set_reg(axis.sess.dst, cand);
        self.svc.state.truncate_slots(axis.sess.saved_slots.0);
        let depth = self.svc.state.cont_depth.0;
        let end_slot = self
            .svc
            .state
            .cont_end_pc
            .get_mut(depth)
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
        my_slots_base: usize,
        my_slots_end: usize,
        my_ends_base: usize,
        my_ends_end: usize,
    ) -> Result<(), WalkError> {
        let after_slots = self.svc.state.snap_slots.len();
        let after_ends = self.svc.state.snap_ends.len();
        let outer_slots_len = after_slots
            .checked_sub(my_slots_end)
            .ok_or(WalkError::Library)?;
        let slot_shift = my_slots_end
            .checked_sub(my_slots_base)
            .ok_or(WalkError::Library)?;
        self.svc
            .state
            .snap_slots
            .copy_within(my_slots_end..after_slots, my_slots_base);
        let outer_ends_len = after_ends
            .checked_sub(my_ends_end)
            .ok_or(WalkError::Library)?;
        for offset in 0..outer_ends_len {
            let src = self
                .svc
                .state
                .snap_ends
                .get(my_ends_end + offset)
                .copied()
                .ok_or(WalkError::Library)?;
            let dst = self
                .svc
                .state
                .snap_ends
                .get_mut(my_ends_base + offset)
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
        self.svc.state.truncate_snaps(
            my_slots_base + outer_slots_len,
            my_ends_base + outer_ends_len,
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
                count_equals(axis.sess.cand_count.0, limit) == Flag::Raised
            }
            AxisExec::CollectMoreThan(limit) => {
                count_exceeds(axis.sess.cand_count.0, limit) == Flag::Raised
            }
            AxisExec::ProbeExists
            | AxisExec::ProbeAbsent
            | AxisExec::ProbeCount(_)
            | AxisExec::ProbeMoreThan(_)
            | AxisExec::StreamExists
            | AxisExec::StreamFirst => false,
        };
        let my_slots_base = axis.sess.snap_base_slots.0;
        let my_slots_end = self.svc.state.snap_slots.len();
        let my_ends_base = axis.sess.snap_base_ends.0;
        let my_ends_end = self.svc.state.snap_ends.len();
        let mut flow = MatchFlow::Continue;
        if ok {
            for snap_idx in my_ends_base..my_ends_end {
                let lo = if snap_idx == my_ends_base {
                    my_slots_base
                } else {
                    self.svc
                        .state
                        .snap_ends
                        .get(snap_idx.saturating_sub(1))
                        .copied()
                        .ok_or(WalkError::Library)?
                        .slots_end
                        .0
                };
                let hi = self
                    .svc
                    .state
                    .snap_ends
                    .get(snap_idx)
                    .copied()
                    .ok_or(WalkError::Library)?
                    .slots_end
                    .0;
                let replay_anc_base = self.svc.state.anc_pool.len();
                self.svc.state.truncate_slots(axis.sess.saved_slots.0);
                let slice = self
                    .svc
                    .state
                    .snap_slots
                    .get(lo..hi)
                    .ok_or(WalkError::Library)?;
                self.svc.state.slots.extend_from_slice(slice);
                let replay_res = super::dispatch::DispatchStage { svc: self.svc }
                    .exec_ops(axis.run, axis.sess.cont_pc);
                self.svc.state.truncate_slots(axis.sess.saved_slots.0);
                self.svc.state.unwind_anc_pool(replay_anc_base);
                flow = replay_res?;
                if flow == MatchFlow::Stop {
                    break;
                }
            }
        }
        if self.svc.state.snap_ends.len() > my_ends_end {
            self.compact_outer_replayed_snapshots(
                my_slots_base,
                my_slots_end,
                my_ends_base,
                my_ends_end,
            )?;
        } else {
            self.svc.state.truncate_snaps(my_slots_base, my_ends_base);
        }
        self.svc.state.unwind_anc_pool(axis.sess.saved_anc_pool.0);
        Ok(flow)
    }

    /// Finalize `axis.sess` after axis iteration finishes, flushing snapshots and invoking continuations.
    #[inline]
    pub(super) fn finish_axis(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        step_res: AxisStep,
    ) -> Result<MatchFlow, WalkError> {
        let restore_res = self
            .svc
            .state
            .restore_anc_counts(axis.sess.saved_anc_counts);
        if axis.sess.key_pushed == Flag::Raised {
            drop(self.svc.state.key_stack.pop());
        }
        restore_res?;
        if step_res == AxisStep::PropagateStop {
            self.svc
                .state
                .truncate_snaps(axis.sess.snap_base_slots.0, axis.sess.snap_base_ends.0);
            self.svc.state.unwind_anc_pool(axis.sess.saved_anc_pool.0);
            return Ok(MatchFlow::Stop);
        }
        if step_res == AxisStep::Abort {
            self.svc
                .state
                .truncate_snaps(axis.sess.snap_base_slots.0, axis.sess.snap_base_ends.0);
            self.svc.state.unwind_anc_pool(axis.sess.saved_anc_pool.0);
            return Ok(MatchFlow::Continue);
        }
        match axis.sess.exec {
            AxisExec::StreamExists | AxisExec::StreamFirst => Ok(MatchFlow::Continue),
            AxisExec::ProbeExists => {
                if axis.sess.cand_count.0 > 0 {
                    super::dispatch::DispatchStage { svc: self.svc }
                        .exec_ops(axis.run, axis.sess.cont_pc)
                } else {
                    Ok(MatchFlow::Continue)
                }
            }
            AxisExec::ProbeAbsent => {
                if axis.sess.cand_count.0 == 0 {
                    super::dispatch::DispatchStage { svc: self.svc }
                        .exec_ops(axis.run, axis.sess.cont_pc)
                } else {
                    Ok(MatchFlow::Continue)
                }
            }
            AxisExec::ProbeCount(limit) => {
                if count_equals(axis.sess.cand_count.0, limit) == Flag::Raised {
                    super::dispatch::DispatchStage { svc: self.svc }
                        .exec_ops(axis.run, axis.sess.cont_pc)
                } else {
                    Ok(MatchFlow::Continue)
                }
            }
            AxisExec::ProbeMoreThan(limit) => {
                if count_exceeds(axis.sess.cand_count.0, limit) == Flag::Raised {
                    super::dispatch::DispatchStage { svc: self.svc }
                        .exec_ops(axis.run, axis.sess.cont_pc)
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
