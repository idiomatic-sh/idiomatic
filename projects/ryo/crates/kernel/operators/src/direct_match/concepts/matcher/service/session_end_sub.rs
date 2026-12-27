//! `EndSub` continuation handler for sealed VM sub-blocks.

use super::super::interface::MatcherServicePort;
use super::super::types::{
    AncDelta, CollectKeysBase, EndFrame, KeyCacheTarget, MatchFlow, MatchKeyProbe, SlotLookup,
    SnapEnd, VmRun,
};
use super::{MatcherSessionService, keyed_extract};
use crate::direct_match::schema::MatcherObserver;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::{Count, Flag};

/// Verify any exact sibling key filter anchored at continuation depth `top`.
fn verify_active_key_filter<Owner, T, O>(
    session: &MatcherSessionService<'_, Owner, T, O>,
    run: &VmRun<'_, '_, T::Node>,
    top: usize,
) -> Result<Flag, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
    O: MatcherObserver,
{
    let Some(filter) = session
        .state
        .key_stack
        .iter()
        .rev()
        .find(|entry| entry.depth.0 == top)
    else {
        return Ok(Flag::Raised);
    };
    let SlotLookup::Found(bound) = session.state.find_slot(filter.sibling) else {
        return Ok(Flag::Lowered);
    };
    keyed_extract::slot_matches_key(
        session,
        run.step.source,
        bound,
        filter.property,
        &filter.wanted,
    )
}

/// Borrowed execution stage for `session_end_sub.rs`.
pub(super) struct SessionEndSubStage<'m, S> {
    /// Borrowed matcher session service.
    pub(super) svc: &'m mut S,
}

impl<Owner, T, O> SessionEndSubStage<'_, MatcherSessionService<'_, Owner, T, O>>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
    O: MatcherObserver,
{
    /// Execute `cont_pc` under the owner's ancestor stack restored from `anc_delta`.
    fn run_stream_with_anc_delta(
        &mut self,
        run: &mut VmRun<'_, '_, T::Node>,
        cont_pc: Count,
        anc_delta: AncDelta,
    ) -> Result<MatchFlow, WalkError> {
        match anc_delta {
            AncDelta::Unchanged => {
                super::dispatch::DispatchStage { svc: self.svc }.exec_ops(run, cont_pc)
            }
            AncDelta::Pushed { saved_extra_len } => {
                let save_start = self.svc.state.anc_save.len();
                let pushed = run
                    .step
                    .extra_ancestors
                    .get(saved_extra_len.0..)
                    .ok_or(WalkError::Library)?;
                self.svc.state.anc_save.extend_from_slice(pushed);
                run.step.extra_ancestors.truncate(saved_extra_len.0);
                let flow = super::dispatch::DispatchStage { svc: self.svc }.exec_ops(run, cont_pc);
                let restore_res = match self.svc.state.anc_save.get(save_start..) {
                    Some(restored) => {
                        run.step.extra_ancestors.extend_from_slice(restored);
                        Ok(())
                    }
                    None => Err(WalkError::Library),
                };
                self.svc.state.truncate_anc_save(save_start);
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
                let save_start = self.svc.state.anc_save.len();
                let pushed = run
                    .step
                    .extra_ancestors
                    .get(ne.0..)
                    .ok_or(WalkError::Library)?;
                self.svc.state.anc_save.extend_from_slice(pushed);
                run.step.extra_ancestors.truncate(ne.0);
                let tail_end = tail_start
                    .0
                    .checked_add(tail_len.0)
                    .ok_or(WalkError::Library)?;
                let saved_tail = self
                    .svc
                    .state
                    .anc_save
                    .get(tail_start.0..tail_end)
                    .ok_or(WalkError::Library)?;
                run.step.extra_ancestors.extend_from_slice(saved_tail);
                run.step.base_ancestors = run
                    .orig_base
                    .get(..saved_base_len.0)
                    .ok_or(WalkError::Library)?;
                let flow = super::dispatch::DispatchStage { svc: self.svc }.exec_ops(run, cont_pc);
                run.step.base_ancestors = cur_base;
                run.step.extra_ancestors.truncate(ne.0);
                let restore_res = match self.svc.state.anc_save.get(save_start..) {
                    Some(restored) => {
                        run.step.extra_ancestors.extend_from_slice(restored);
                        Ok(())
                    }
                    None => Err(WalkError::Library),
                };
                self.svc.state.truncate_anc_save(save_start);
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
        top: usize,
        cont_pc: Count,
        anc_delta: AncDelta,
        restore_ckb: CollectKeysBase,
        saved_anc_counts: Count,
    ) -> Result<MatchFlow, WalkError> {
        let saved_end_pc = self
            .svc
            .state
            .cont_end_pc
            .get(top)
            .copied()
            .ok_or(WalkError::Library)?;
        let updated = EndFrame::Stream {
            cont_pc,
            anc_delta,
            cand_hit: Flag::Raised,
            restore_ckb,
            saved_anc_counts,
        };
        let saved_ckb = self.svc.state.collect_keys_base;
        if !matches!(restore_ckb, CollectKeysBase::Inactive) {
            self.svc.state.collect_keys_base = restore_ckb;
        }
        let saved_filter = if self
            .svc
            .state
            .key_stack
            .last()
            .is_some_and(|filter| filter.depth.0 == top)
        {
            self.svc.state.key_stack.pop()
        } else {
            None
        };
        let cand_counts_pos = self.svc.state.save_anc_counts();
        self.svc.state.load_anc_counts_snapshot(saved_anc_counts)?;
        self.svc.state.cont_depth = Count(top);
        let res = self.run_stream_with_anc_delta(run, cont_pc, anc_delta);
        let restore_res = self.svc.state.restore_anc_counts(cand_counts_pos);
        self.svc.state.collect_keys_base = saved_ckb;
        if let Some(filter) = saved_filter {
            self.svc.state.key_stack.push(filter);
        }
        let frame_restore = match self.svc.state.conts.get_mut(top) {
            Some(frame_slot) => {
                *frame_slot = updated;
                Ok(())
            }
            None => Err(WalkError::Library),
        };
        let end_restore = match self.svc.state.cont_end_pc.get_mut(top) {
            Some(end_slot) => {
                *end_slot = saved_end_pc;
                Ok(())
            }
            None => Err(WalkError::Library),
        };
        self.svc.state.cont_depth = Count(top + 1);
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
            .svc
            .state
            .slots
            .get(base_slot_len.0..)
            .and_then(|slice| slice.iter().find(|entry| entry.slot == sibling).copied())
            && let MatchKeyProbe::Present(key_hash) =
                keyed_extract::eval_key_hash(self.svc, run.step.source, bound, property)?
        {
            match target {
                KeyCacheTarget::Sibling => {
                    let Some(index_slot) = self.svc.state.sibling_index.slots.get(kslot.0) else {
                        return Err(WalkError::Library);
                    };
                    if index_slot.build_gen != build_gen {
                        return Err(WalkError::Library);
                    }
                    keyed_extract::record_key_hash(
                        &mut self.svc.state.sibling_index,
                        kslot.0,
                        key_hash,
                        idx,
                    )?;
                }
                KeyCacheTarget::Descendant => {
                    let Some(index_slot) = self.svc.state.desc_index.slots.get(kslot.0) else {
                        return Err(WalkError::Library);
                    };
                    if index_slot.build_gen != build_gen {
                        return Err(WalkError::Library);
                    }
                    self.svc.state.desc_index.record_pending_desc_key(
                        kslot.0,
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
        let top = self
            .svc
            .state
            .cont_depth
            .0
            .checked_sub(1)
            .ok_or(WalkError::Library)?;
        if verify_active_key_filter(self.svc, run, top)? == Flag::Lowered {
            return Ok(MatchFlow::Continue);
        }
        let frame = self
            .svc
            .state
            .conts
            .get(top)
            .copied()
            .ok_or(WalkError::Library)?;
        match frame {
            EndFrame::Emit => Ok(MatchFlow::Continue),
            EndFrame::Probe { .. } => {
                let frame_slot = self
                    .svc
                    .state
                    .conts
                    .get_mut(top)
                    .ok_or(WalkError::Library)?;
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
                let frame_slot = self
                    .svc
                    .state
                    .conts
                    .get_mut(top)
                    .ok_or(WalkError::Library)?;
                *frame_slot = EndFrame::Collect {
                    base_slot_len,
                    cand_hit: Flag::Raised,
                };
                let captured = self
                    .svc
                    .state
                    .slots
                    .get(base_slot_len.0..)
                    .ok_or(WalkError::Library)?;
                self.svc.state.snap_slots.extend_from_slice(captured);
                self.svc.state.snap_ends.push(SnapEnd {
                    slots_end: Count(self.svc.state.snap_slots.len()),
                    anc_end: Count(self.svc.state.anc_pool.len()),
                });
                Ok(MatchFlow::Continue)
            }
            EndFrame::CollectKeys { .. } => self.record_collected_key(run, frame),
        }
    }
}
