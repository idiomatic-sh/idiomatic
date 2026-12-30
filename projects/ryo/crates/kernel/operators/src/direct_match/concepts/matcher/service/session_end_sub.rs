//! `EndSub` continuation handler for sealed VM sub-blocks.

use super::super::interface::MatcherServicePort;
use super::super::schema::{
    AncDelta, BoundSlotLookup, CollectKeysBase, EndFrame, KeyCacheTarget, MatchFlow, MatchKeyProbe,
    SnapEnd,
};
use super::super::types::VmRun;
use super::{MatcherSessionService, keyed_extract};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::{Count, Flag};

impl<Owner, T> MatcherSessionService<'_, Owner, T>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    /// Verify any exact sibling key filter anchored at continuation depth `top`.
    pub(super) fn verify_active_key_filter(
        &self,
        run: &VmRun<'_, '_, T::Node>,
        top: Count,
    ) -> Result<Flag, WalkError> {
        let Some(filter) = self
            .state
            .key_stack
            .iter()
            .rev()
            .find(|entry| entry.depth == top)
        else {
            return Ok(Flag::Raised);
        };
        let BoundSlotLookup::Found(bound) = self.state.find_slot(filter.sibling) else {
            return Ok(Flag::Lowered);
        };
        self.slot_matches_key(run.step.source, bound, filter.property, &filter.wanted)
    }

    /// Execute `cont_pc` under the owner's ancestor stack restored from `anc_delta`.
    fn run_stream_with_anc_delta(
        &mut self,
        run: &mut VmRun<'_, '_, T::Node>,
        cont_pc: Count,
        anc_delta: AncDelta,
    ) -> Result<MatchFlow, WalkError> {
        match anc_delta {
            AncDelta::Unchanged => self.exec_ops(run, cont_pc),
            AncDelta::Pushed { saved_extra_len } => {
                let save_start = Count(self.state.anc_save.len());
                let pushed = run
                    .step
                    .extra_ancestors
                    .get(saved_extra_len.0..)
                    .ok_or(WalkError::Library)?;
                self.state.anc_save.extend_from_slice(pushed);
                run.step.extra_ancestors.truncate(saved_extra_len.0);
                let flow = self.exec_ops(run, cont_pc);
                let restore_res = match self.state.anc_save.get(save_start.0..) {
                    Some(restored) => {
                        run.step.extra_ancestors.extend_from_slice(restored);
                        Ok(())
                    }
                    None => Err(WalkError::Library),
                };
                self.state.truncate_anc_save(save_start);
                let flow = flow?;
                restore_res?;
                Ok(flow)
            }
            AncDelta::Truncated {
                saved_base_len,
                ne,
                tail_start,
                tail_len,
            } => {
                let cur_base = run.step.base_ancestors;
                let save_start = Count(self.state.anc_save.len());
                let pushed = run
                    .step
                    .extra_ancestors
                    .get(ne.0..)
                    .ok_or(WalkError::Library)?;
                self.state.anc_save.extend_from_slice(pushed);
                run.step.extra_ancestors.truncate(ne.0);
                let tail_end = tail_start
                    .0
                    .checked_add(tail_len.0)
                    .ok_or(WalkError::Library)?;
                let saved_tail = self
                    .state
                    .anc_save
                    .get(tail_start.0..tail_end)
                    .ok_or(WalkError::Library)?;
                run.step.extra_ancestors.extend_from_slice(saved_tail);
                run.step.base_ancestors = run
                    .orig_base
                    .get(..saved_base_len.0)
                    .ok_or(WalkError::Library)?;
                let flow = self.exec_ops(run, cont_pc);
                run.step.base_ancestors = cur_base;
                run.step.extra_ancestors.truncate(ne.0);
                let restore_res = match self.state.anc_save.get(save_start.0..) {
                    Some(restored) => {
                        run.step.extra_ancestors.extend_from_slice(restored);
                        Ok(())
                    }
                    None => Err(WalkError::Library),
                };
                self.state.truncate_anc_save(save_start);
                let flow = flow?;
                restore_res?;
                Ok(flow)
            }
        }
    }

    /// Resume a `Stream` continuation at `cont_pc` while restoring/re-applying `anc_delta` and `anc_query_counts`.
    fn exec_end_sub_stream(
        &mut self,
        run: &mut VmRun<'_, '_, T::Node>,
        top: Count,
        cont_pc: Count,
        anc_delta: AncDelta,
        restore_ckb: CollectKeysBase,
        saved_anc_counts: Count,
    ) -> Result<MatchFlow, WalkError> {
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
        let saved_ckb = self.state.collect_keys_base;
        if !matches!(restore_ckb, CollectKeysBase::Inactive) {
            self.state.collect_keys_base = restore_ckb;
        }
        let saved_filter = if self
            .state
            .key_stack
            .last()
            .is_some_and(|filter| filter.depth == top)
        {
            self.state.key_stack.pop()
        } else {
            None
        };
        let cand_counts_pos = self.state.save_anc_counts();
        self.state.load_anc_counts_snapshot(saved_anc_counts)?;
        self.state.cont_depth = top;
        let res = self.run_stream_with_anc_delta(run, cont_pc, anc_delta);
        let restore_res = self.state.restore_anc_counts(cand_counts_pos);
        self.state.collect_keys_base = saved_ckb;
        if let Some(filter) = saved_filter {
            self.state.key_stack.push(filter);
        }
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
        restore_res?;
        frame_restore?;
        end_restore?;
        Ok(flow)
    }

    /// Record a collected key hash into the target sibling or descendant index slot.
    fn record_collected_key(
        &mut self,
        run: &VmRun<'_, '_, T::Node>,
        frame: EndFrame,
    ) -> Result<MatchFlow, WalkError> {
        let EndFrame::CollectKeys {
            target,
            base_slot_len,
            sibling,
            property,
            idx,
            kslot,
            stop_region,
            build_gen,
        } = frame
        else {
            return Ok(MatchFlow::Continue);
        };
        if let Some(bound) = self
            .state
            .slots
            .as_slice()
            .get(base_slot_len.0..)
            .and_then(|slice| slice.iter().find(|entry| entry.slot == sibling).copied())
            && let MatchKeyProbe::Present(key_hash) =
                self.eval_key_hash(run.step.source, bound, property)?
        {
            match target {
                KeyCacheTarget::Sibling => {
                    let Some(index_slot) = self.state.sibling_index.slots.get(kslot.0) else {
                        return Err(WalkError::Library);
                    };
                    if index_slot.build_gen != build_gen {
                        return Err(WalkError::Library);
                    }
                    keyed_extract::record_key_hash(
                        &mut self.state.sibling_index,
                        kslot,
                        key_hash,
                        idx,
                    )?;
                }
                KeyCacheTarget::Descendant => {
                    let Some(index_slot) = self.state.desc_index.slots.get(kslot.0) else {
                        return Err(WalkError::Library);
                    };
                    if index_slot.build_gen != build_gen {
                        return Err(WalkError::Library);
                    }
                    self.state.desc_index.record_pending_desc_key(
                        kslot,
                        idx,
                        key_hash,
                        stop_region,
                    )?;
                }
            }
        }
        Ok(MatchFlow::Continue)
    }

    /// Dispatch the top continuation frame when `VmOp::EndSub` is reached.
    pub(super) fn exec_end_sub(
        &mut self,
        run: &mut VmRun<'_, '_, T::Node>,
    ) -> Result<MatchFlow, WalkError> {
        let top = Count(
            self.state
                .cont_depth
                .0
                .checked_sub(1)
                .ok_or(WalkError::Library)?,
        );
        if self.verify_active_key_filter(run, top)? == Flag::Lowered {
            return Ok(MatchFlow::Continue);
        }
        let frame = self
            .state
            .conts
            .get(top.0)
            .copied()
            .ok_or(WalkError::Library)?;
        match frame {
            EndFrame::Emit => Ok(MatchFlow::Continue),
            EndFrame::Probe { .. } => {
                let frame_slot = self.state.conts.get_mut(top.0).ok_or(WalkError::Library)?;
                *frame_slot = EndFrame::Probe { hit: Flag::Raised };
                Ok(MatchFlow::Stop)
            }
            EndFrame::Stream {
                cont_pc,
                anc_delta,
                restore_ckb,
                saved_anc_counts,
                ..
            } => self.exec_end_sub_stream(
                run,
                top,
                cont_pc,
                anc_delta,
                restore_ckb,
                saved_anc_counts,
            ),
            EndFrame::Collect { base_slot_len, .. } => {
                let frame_slot = self.state.conts.get_mut(top.0).ok_or(WalkError::Library)?;
                *frame_slot = EndFrame::Collect {
                    base_slot_len,
                    cand_hit: Flag::Raised,
                };
                let captured = self
                    .state
                    .slots
                    .as_slice()
                    .get(base_slot_len.0..)
                    .ok_or(WalkError::Library)?;
                self.state.snap_slots.extend_from_slice(captured);
                self.state.snap_ends.push(SnapEnd {
                    slots_end: Count(self.state.snap_slots.len()),
                    anc_end: Count(self.state.anc_pool.len()),
                });
                Ok(MatchFlow::Continue)
            }
            EndFrame::CollectKeys { .. } => self.record_collected_key(run, frame),
        }
    }
}
