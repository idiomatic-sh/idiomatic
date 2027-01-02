//! Lexical descendant axis quantifier execution and `EndSub` continuation handling.

use super::super::constants::UNRESOLVED_FI;
use super::super::interface::MatcherServicePort;
use super::super::schema::{
    AncDelta, AxisStep, BoundSlotLookup, CollectKeysBase, EndFrame, MatchFlow, MatchLimit, PcPos,
    RegIdx, SnapEnd,
};
use super::super::types::{AxisEval, AxisSession, Cand, DescSpanWindow, VmRun};
use super::{MatcherLexicalSessionService, local, session};
use crate::direct_match::concepts::vm_ir::schema::{
    AxisExec, DynNeedleTarget, LexicalNoNode, NeedleSlot,
};
use crate::direct_match::concepts::vm_ops::schema::{DescAxisData, DescLowerBound, DescUpperBound};
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::TokenSelection;
use ryo_language::{ByteSpan, Count, Flag, KindBits, Offset};
use ryo_plan::pattern_plan::types::MatchElement;

/// Shared sentinel owner frame for rejected-file lexical token candidates.
const LEXICAL_OWNER: AncestorFrame<LexicalNoNode> = AncestorFrame {
    node: LexicalNoNode,
    kind: KindBits(0),
};

impl<Owner, L> MatcherLexicalSessionService<'_, Owner, L>
where
    Owner: MatcherServicePort,
    L: LexicalFileServicePort,
{
    /// Resolve inclusive `[min_end_req, max_start_allowed]` byte-offset bounds for a descendant axis.
    fn resolve_lexical_desc_span(
        &self,
        parent_span: ByteSpan,
        spec: &DescAxisData,
    ) -> DescSpanWindow {
        let min_end_req = match spec.min_bound {
            DescLowerBound::Unbounded => 0_u32,
            DescLowerBound::AfterStart(slot) => match self.state.find_slot_for_pruning(slot) {
                BoundSlotLookup::Found(bound) => bound.start.0.saturating_add(1),
                BoundSlotLookup::Absent => 0_u32,
            },
            DescLowerBound::AtLeastStart(slot) => match self.state.find_slot_for_pruning(slot) {
                BoundSlotLookup::Found(bound) => bound.start.0,
                BoundSlotLookup::Absent => 0_u32,
            },
            DescLowerBound::AtLeastEnd(slot) => match self.state.find_slot_for_pruning(slot) {
                BoundSlotLookup::Found(bound) => bound.end.0,
                BoundSlotLookup::Absent => 0_u32,
            },
        };
        let max_start_allowed = match spec.max_bound {
            DescUpperBound::Unbounded => u32::MAX,
            DescUpperBound::BeforeStart(slot) => match self.state.find_slot_for_pruning(slot) {
                BoundSlotLookup::Found(bound) => match bound.start.0.checked_sub(1) {
                    Some(prev) => prev,
                    None => return DescSpanWindow::Empty,
                },
                BoundSlotLookup::Absent => u32::MAX,
            },
            DescUpperBound::AtMostStart(slot) => match self.state.find_slot_for_pruning(slot) {
                BoundSlotLookup::Found(bound) => bound.start.0,
                BoundSlotLookup::Absent => u32::MAX,
            },
            DescUpperBound::BeforeEnd(slot) => match self.state.find_slot_for_pruning(slot) {
                BoundSlotLookup::Found(bound) => match bound.end.0.checked_sub(1) {
                    Some(prev) => prev,
                    None => return DescSpanWindow::Empty,
                },
                BoundSlotLookup::Absent => u32::MAX,
            },
        };
        if parent_span.end.0 < min_end_req
            || parent_span.start.0 > max_start_allowed
            || min_end_req > max_start_allowed.saturating_add(1)
        {
            return DescSpanWindow::Empty;
        }
        DescSpanWindow::Window {
            min_end_req: Offset(min_end_req),
            max_start_allowed: Offset(max_start_allowed),
        }
    }

    /// Execute one lexical `DescendantAxis` (strictly token-only, stop-free, static-needle-only).
    pub(super) fn exec_lexical_descendant(
        &mut self,
        run: &mut VmRun<'_, '_, LexicalNoNode>,
        pc: Count,
        spec: &DescAxisData,
    ) -> Result<MatchFlow, WalkError> {
        if spec.element != MatchElement::Token
            || !spec.stops.is_empty()
            || !matches!(spec.dyn_needle, DynNeedleTarget::Absent)
        {
            return Err(WalkError::Library);
        }
        let parent_span = self.state.reg(RegIdx(spec.src))?.span();
        if let NeedleSlot::At(idx) = spec.needles_idx {
            let needles = run
                .prog
                .needles
                .get(usize::from(idx))
                .ok_or(WalkError::Library)?;
            if local::needles_ok(needles, local::slice_of(run.step.source, parent_span)?)
                == Flag::Lowered
            {
                return self.finish_empty_lexical_axis(run, pc, spec);
            }
        }
        let DescSpanWindow::Window {
            min_end_req,
            max_start_allowed,
        } = self.resolve_lexical_desc_span(parent_span, spec)
        else {
            return self.finish_empty_lexical_axis(run, pc, spec);
        };
        let cont_pc = pc.0 + usize::from(spec.sub_len);
        let Ok(end_raw) = u16::try_from(cont_pc.saturating_sub(1)) else {
            return Err(WalkError::Library);
        };
        let sess = AxisSession {
            dst: Count(usize::from(spec.dst)),
            sub_pc: Count(pc.0 + 1),
            cont_pc: Count(cont_pc),
            end_pc: PcPos(end_raw),
            exec: spec.exec,
            saved_slots: self.state.slots.len(),
            saved_anc_pool: Count(self.state.anc_pool.len()),
            saved_anc_counts: Count(0),
            cand_count: Count(0),
            snap_base_slots: Count(self.state.snap_slots.len()),
            snap_base_ends: Count(self.state.snap_ends.len()),
            anc_delta: AncDelta::Unchanged,
            key_pushed: Flag::Lowered,
        };
        let tok_base = self.state.toks_buf.0.len();
        self.lexical.file_tokens(
            TokenSelection::from(&spec.tok_scope),
            &mut self.state.toks_buf,
        );
        let tok_end = self.state.toks_buf.0.len();
        let depth = self.state.cont_depth;
        if let Some(end_slot) = self.state.cont_end_pc.get_mut(depth.0) {
            *end_slot = sess.end_pc;
        } else {
            self.state.toks_buf.0.truncate(tok_base);
            return Err(WalkError::Library);
        }
        let mut idx = tok_base;
        let mut aborted = Flag::Lowered;
        let mut propagate_stop = Flag::Lowered;
        let mut axis = AxisEval { run, sess };
        while idx < tok_end {
            let Some(&tok) = self.state.toks_buf.0.get(idx) else {
                break;
            };
            idx += 1;
            if tok.span.start < parent_span.start
                || tok.span.end > parent_span.end
                || tok.span.end < min_end_req
                || tok.span.start > max_start_allowed
                || local::kind_filter_matches(&spec.kinds, tok.kind) == Flag::Lowered
            {
                continue;
            }
            let cand = Cand::Token {
                owner: LEXICAL_OWNER,
                token: tok,
                fi: UNRESOLVED_FI,
                pos: UNRESOLVED_FI,
            };
            self.state.set_reg(axis.sess.dst, cand);
            let step = match self.step_lexical_cand(&mut axis, depth) {
                Ok(step) => step,
                Err(err) => {
                    self.state.toks_buf.0.truncate(tok_base);
                    return Err(err);
                }
            };
            match step {
                AxisStep::More => {}
                AxisStep::Done => break,
                AxisStep::Abort => {
                    aborted = Flag::Raised;
                    break;
                }
                AxisStep::PropagateStop => {
                    propagate_stop = Flag::Raised;
                    break;
                }
            }
        }
        self.state.toks_buf.0.truncate(tok_base);
        let AxisEval { run, sess } = axis;
        if propagate_stop == Flag::Raised {
            self.state.snap_slots.truncate(sess.snap_base_slots.0);
            self.state.snap_ends.truncate(sess.snap_base_ends.0);
            return Ok(MatchFlow::Stop);
        }
        if aborted == Flag::Raised {
            self.state.snap_slots.truncate(sess.snap_base_slots.0);
            self.state.snap_ends.truncate(sess.snap_base_ends.0);
            return Ok(MatchFlow::Continue);
        }
        match sess.exec {
            AxisExec::StreamExists | AxisExec::StreamFirst => Ok(MatchFlow::Continue),
            AxisExec::ProbeAbsent => {
                if sess.has_hit() == Flag::Lowered {
                    self.exec_lexical_ops(run, sess.cont_pc)
                } else {
                    Ok(MatchFlow::Continue)
                }
            }
            AxisExec::ProbeExists => {
                if sess.has_hit() == Flag::Raised {
                    self.exec_lexical_ops(run, sess.cont_pc)
                } else {
                    Ok(MatchFlow::Continue)
                }
            }
            AxisExec::ProbeCount(limit) => {
                if session::count_equals(sess.cand_count, MatchLimit(limit)) == Flag::Raised {
                    self.exec_lexical_ops(run, sess.cont_pc)
                } else {
                    Ok(MatchFlow::Continue)
                }
            }
            AxisExec::ProbeMoreThan(limit) => {
                if session::count_exceeds(sess.cand_count, MatchLimit(limit)) == Flag::Raised {
                    self.exec_lexical_ops(run, sess.cont_pc)
                } else {
                    Ok(MatchFlow::Continue)
                }
            }
            AxisExec::CollectLast | AxisExec::CollectCount(_) | AxisExec::CollectMoreThan(_) => {
                self.finish_lexical_collect(run, &sess)
            }
        }
    }

    /// Evaluate one candidate inside a lexical `DescendantAxis` quantifier frame.
    fn step_lexical_cand(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, LexicalNoNode>,
        depth: Count,
    ) -> Result<AxisStep, WalkError> {
        let frame_slot = self
            .state
            .conts
            .get_mut(depth.0)
            .ok_or(WalkError::Library)?;
        match axis.sess.exec {
            AxisExec::ProbeAbsent
            | AxisExec::ProbeExists
            | AxisExec::ProbeCount(_)
            | AxisExec::ProbeMoreThan(_) => {
                *frame_slot = EndFrame::Probe { hit: Flag::Lowered };
                self.state.cont_depth = Count(depth.0 + 1);
                let exec_res = self.exec_lexical_ops(axis.run, axis.sess.sub_pc);
                self.state.cont_depth = depth;
                self.state.truncate_slots(axis.sess.saved_slots);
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
            AxisExec::StreamExists | AxisExec::StreamFirst => {
                *frame_slot = EndFrame::Stream {
                    cont_pc: axis.sess.cont_pc,
                    anc_delta: AncDelta::Unchanged,
                    cand_hit: Flag::Lowered,
                    restore_ckb: CollectKeysBase::Inactive,
                    saved_anc_counts: Count(0),
                };
                self.state.cont_depth = Count(depth.0 + 1);
                let flow_res = self.exec_lexical_ops(axis.run, axis.sess.sub_pc);
                self.state.cont_depth = depth;
                self.state.truncate_slots(axis.sess.saved_slots);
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
            AxisExec::CollectLast | AxisExec::CollectCount(_) | AxisExec::CollectMoreThan(_) => {
                let cand_snap_slots = Count(self.state.snap_slots.len());
                let cand_snap_ends = Count(self.state.snap_ends.len());
                *frame_slot = EndFrame::Collect {
                    base_slot_len: axis.sess.saved_slots,
                    cand_hit: Flag::Lowered,
                };
                self.state.cont_depth = Count(depth.0 + 1);
                let exec_res = self.exec_lexical_ops(axis.run, axis.sess.sub_pc);
                self.state.cont_depth = depth;
                self.state.truncate_slots(axis.sess.saved_slots);
                match exec_res? {
                    MatchFlow::Continue | MatchFlow::Stop => {}
                }
                let hit = matches!(
                    self.state.conts.get(depth.0),
                    Some(EndFrame::Collect {
                        cand_hit: Flag::Raised,
                        ..
                    })
                );
                if hit {
                    axis.sess.cand_count.0 += 1;
                    match axis.sess.exec {
                        AxisExec::CollectLast => {
                            if cand_snap_ends.0 > axis.sess.snap_base_ends.0 {
                                self.replace_lexical_collect_last(
                                    &axis.sess,
                                    cand_snap_slots,
                                    cand_snap_ends,
                                )?;
                            }
                        }
                        AxisExec::CollectCount(limit)
                            if session::count_exceeds(axis.sess.cand_count, MatchLimit(limit))
                                == Flag::Raised =>
                        {
                            return Ok(AxisStep::Abort);
                        }
                        AxisExec::CollectCount(_)
                        | AxisExec::CollectMoreThan(_)
                        | AxisExec::ProbeAbsent
                        | AxisExec::ProbeExists
                        | AxisExec::ProbeCount(_)
                        | AxisExec::ProbeMoreThan(_)
                        | AxisExec::StreamExists
                        | AxisExec::StreamFirst => {}
                    }
                }
                Ok(AxisStep::More)
            }
        }
    }

    /// Replace an earlier `CollectLast` candidate's snapshots in place while shifting each `SnapEnd`.
    fn replace_lexical_collect_last(
        &mut self,
        sess: &AxisSession,
        cand_snap_slots: Count,
        cand_snap_ends: Count,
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
            *dst_end = SnapEnd {
                slots_end: Count(shifted_slots),
                anc_end: Count(0),
            };
        }
        self.state
            .snap_slots
            .truncate(sess.snap_base_slots.0 + new_slot_len);
        self.state.snap_ends.truncate(sess.snap_base_ends.0 + count);
        Ok(())
    }

    /// Finalize a pre-pruned empty lexical `DescendantAxis`.
    fn finish_empty_lexical_axis(
        &mut self,
        run: &mut VmRun<'_, '_, LexicalNoNode>,
        pc: Count,
        spec: &DescAxisData,
    ) -> Result<MatchFlow, WalkError> {
        let empty_ok = match spec.exec {
            AxisExec::ProbeAbsent | AxisExec::ProbeCount(0) | AxisExec::CollectCount(0) => {
                Flag::Raised
            }
            AxisExec::ProbeExists
            | AxisExec::ProbeCount(_)
            | AxisExec::ProbeMoreThan(_)
            | AxisExec::StreamExists
            | AxisExec::StreamFirst
            | AxisExec::CollectLast
            | AxisExec::CollectCount(_)
            | AxisExec::CollectMoreThan(_) => Flag::Lowered,
        };
        if empty_ok == Flag::Raised {
            self.exec_lexical_ops(run, Count(pc.0 + usize::from(spec.sub_len)))
        } else {
            Ok(MatchFlow::Continue)
        }
    }

    /// Compact snapshots appended by an enclosing `Collect*` frame while replaying this inner `Collect*`.
    fn compact_lexical_outer_replayed_snapshots(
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

    /// Replay collected lexical snapshots for `Collect*` and preserve any enclosing snapshots.
    fn finish_lexical_collect(
        &mut self,
        run: &mut VmRun<'_, '_, LexicalNoNode>,
        sess: &AxisSession,
    ) -> Result<MatchFlow, WalkError> {
        let ok = match sess.exec {
            AxisExec::CollectLast => sess.has_hit(),
            AxisExec::CollectCount(limit) => {
                session::count_equals(sess.cand_count, MatchLimit(limit))
            }
            AxisExec::CollectMoreThan(limit) => {
                session::count_exceeds(sess.cand_count, MatchLimit(limit))
            }
            AxisExec::ProbeAbsent
            | AxisExec::ProbeExists
            | AxisExec::ProbeCount(_)
            | AxisExec::ProbeMoreThan(_)
            | AxisExec::StreamExists
            | AxisExec::StreamFirst => Flag::Lowered,
        };
        let my_slots_base = sess.snap_base_slots;
        let my_slots_end = Count(self.state.snap_slots.len());
        let my_ends_base = sess.snap_base_ends;
        let my_ends_end = Count(self.state.snap_ends.len());
        let mut flow = MatchFlow::Continue;
        if ok == Flag::Raised {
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
                self.state.truncate_slots(sess.saved_slots);
                let slice = self
                    .state
                    .snap_slots
                    .get(lo..hi)
                    .ok_or(WalkError::Library)?;
                self.state.slots.extend_from_slice(slice);
                let replay_res = self.exec_lexical_ops(run, sess.cont_pc);
                self.state.truncate_slots(sess.saved_slots);
                flow = replay_res?;
                if flow == MatchFlow::Stop {
                    break;
                }
            }
        }
        if self.state.snap_ends.len() > my_ends_end.0 {
            self.compact_lexical_outer_replayed_snapshots(
                my_slots_base,
                my_slots_end,
                my_ends_base,
                my_ends_end,
            )?;
        } else {
            self.state.truncate_snaps(my_slots_base, my_ends_base);
        }
        Ok(flow)
    }

    /// Handle `VmOp::EndSub` for active lexical quantifier frames.
    pub(super) fn exec_lexical_end_sub(
        &mut self,
        run: &mut VmRun<'_, '_, LexicalNoNode>,
    ) -> Result<MatchFlow, WalkError> {
        let top = Count(self.state.cont_depth.0.saturating_sub(1));
        let frame = self
            .state
            .conts
            .get(top.0)
            .copied()
            .ok_or(WalkError::Library)?;
        match frame {
            EndFrame::Probe { .. } => {
                if let Some(slot) = self.state.conts.get_mut(top.0) {
                    *slot = EndFrame::Probe { hit: Flag::Raised };
                }
                Ok(MatchFlow::Stop)
            }
            EndFrame::Stream {
                cont_pc,
                anc_delta,
                restore_ckb,
                saved_anc_counts,
                ..
            } => {
                let saved_end_pc = self
                    .state
                    .cont_end_pc
                    .get(top.0)
                    .copied()
                    .ok_or(WalkError::Library)?;
                let updated = EndFrame::Stream {
                    cont_pc,
                    anc_delta,
                    cand_hit: Flag::Raised,
                    restore_ckb,
                    saved_anc_counts,
                };
                self.state.cont_depth = top;
                let res = self.exec_lexical_ops(run, cont_pc);
                let frame_restore = match self.state.conts.get_mut(top.0) {
                    Some(frame_slot) => {
                        *frame_slot = updated;
                        Ok(())
                    }
                    None => Err(WalkError::Library),
                };
                let end_restore = match self.state.cont_end_pc.get_mut(top.0) {
                    Some(end_slot) => {
                        *end_slot = saved_end_pc;
                        Ok(())
                    }
                    None => Err(WalkError::Library),
                };
                self.state.cont_depth = Count(top.0 + 1);
                let flow = res?;
                frame_restore?;
                end_restore?;
                Ok(flow)
            }
            EndFrame::Collect { base_slot_len, .. } => {
                if let Some(slot) = self.state.conts.get_mut(top.0) {
                    *slot = EndFrame::Collect {
                        base_slot_len,
                        cand_hit: Flag::Raised,
                    };
                }
                let added = self
                    .state
                    .slots
                    .as_slice()
                    .get(base_slot_len.0..)
                    .ok_or(WalkError::Library)?;
                self.state.snap_slots.extend_from_slice(added);
                self.state.snap_ends.push(SnapEnd {
                    slots_end: Count(self.state.snap_slots.len()),
                    anc_end: Count(0),
                });
                Ok(MatchFlow::Continue)
            }
            EndFrame::Emit | EndFrame::CollectKeys { .. } => Err(WalkError::Library),
        }
    }
}
