//! `EndSub` continuation handler for sealed VM sub-blocks.

use super::MatcherSessionService;
use super::keyed_extract;
use super::super::interface::MatcherServicePort;
use super::super::types::{
    AncDelta, EdgeKeyOwned, EndFrame, MatchFlow, MatchKeyProbe, SlotLookup, VmRun,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::{Count, Flag};

impl<Owner: MatcherServicePort, T: SyntaxTreeServicePort> MatcherSessionService<'_, Owner, T> {
    pub(super) fn exec_end_sub(
        &mut self,
        run: &mut VmRun<'_, '_, T::Node>,
    ) -> Result<MatchFlow, WalkError> {
        let top = self.state.cont_depth.0 - 1;
        if let Some(kf) = self.state.key_stack.last()
            && kf.depth.0 == top
        {
            let sibling = kf.sibling;
            let property = kf.property;
            let ok = if kf.wanted == EdgeKeyOwned::Wild {
                true
            } else if let SlotLookup::Found(sb) = self.state.find_slot(sibling) {
                match self.eval_key(run.step.source, sb, property)? {
                    MatchKeyProbe::Present(k) => {
                        let wanted = &self.state.key_stack.last().map(|x| &x.wanted);
                        matches!(wanted, Some(w) if k == **w || k == EdgeKeyOwned::Wild)
                    }
                    MatchKeyProbe::Absent => false,
                }
            } else {
                false
            };
            if !ok {
                return Ok(MatchFlow::Continue);
            }
        }
        match self.state.conts[top] {
            EndFrame::Emit => Ok(MatchFlow::Continue),
            EndFrame::Probe { .. } => {
                self.state.conts[top] = EndFrame::Probe { hit: Flag::Raised };
                Ok(MatchFlow::Stop)
            }
            EndFrame::Stream {
                cont_pc, anc_delta, ..
            } => {
                let saved_end_pc = self.state.cont_end_pc[top];
                let updated = EndFrame::Stream {
                    cont_pc,
                    anc_delta,
                    cand_hit: Flag::Raised,
                };
                self.state.cont_depth = Count(top);
                let res = match anc_delta {
                    AncDelta::Unchanged => self.exec_ops(run, cont_pc),
                    AncDelta::Pushed { saved_extra_len } => {
                        let save_start = self.state.anc_save.len();
                        self.state
                            .anc_save
                            .extend_from_slice(&run.step.extra_ancestors[saved_extra_len.0..]);
                        run.step.extra_ancestors.truncate(saved_extra_len.0);
                        let r = self.exec_ops(run, cont_pc);
                        run.step
                            .extra_ancestors
                            .extend_from_slice(&self.state.anc_save[save_start..]);
                        self.state.anc_save.truncate(save_start);
                        r
                    }
                    AncDelta::Truncated {
                        saved_base_len,
                        ne,
                        tail_start,
                        tail_len,
                    } => {
                        let cur_base = run.step.base_ancestors;
                        let save_start = self.state.anc_save.len();
                        self.state
                            .anc_save
                            .extend_from_slice(&run.step.extra_ancestors[ne.0..]);
                        run.step.extra_ancestors.truncate(ne.0);
                        run.step.extra_ancestors.extend_from_slice(
                            &self.state.anc_save[tail_start.0..tail_start.0 + tail_len.0],
                        );
                        run.step.base_ancestors = &run.orig_base[..saved_base_len.0];
                        let r = self.exec_ops(run, cont_pc);
                        run.step.base_ancestors = cur_base;
                        run.step.extra_ancestors.truncate(ne.0);
                        run.step
                            .extra_ancestors
                            .extend_from_slice(&self.state.anc_save[save_start..]);
                        self.state.anc_save.truncate(save_start);
                        r
                    }
                };
                self.state.conts[top] = updated;
                self.state.cont_end_pc[top] = saved_end_pc;
                self.state.cont_depth = Count(top + 1);
                res
            }
            EndFrame::Collect { base_slot_len, .. } => {
                self.state.conts[top] = EndFrame::Collect {
                    base_slot_len,
                    cand_hit: Flag::Raised,
                };
                self.state
                    .snap_slots
                    .extend_from_slice(&self.state.slots[base_slot_len.0..]);
                self.state
                    .snap_ends
                    .push(Count(self.state.snap_slots.len()));
                Ok(MatchFlow::Continue)
            }
            EndFrame::CollectKeys {
                base_slot_len,
                sibling,
                property,
                idx,
            } => {
                if let Some(sb) = self.state.slots[base_slot_len.0..]
                    .iter()
                    .find(|s| s.slot == sibling)
                    .copied()
                    && let MatchKeyProbe::Present(kh) =
                        self.eval_key_hash(run.step.source, sb, property)?
                {
                    let kslot = self.state.sibling_index.active.0;
                    keyed_extract::record_key_hash(
                        &mut self.state.sibling_index.slots[kslot],
                        kh,
                        idx,
                    );
                }
                Ok(MatchFlow::Continue)
            }
        }
    }
}
