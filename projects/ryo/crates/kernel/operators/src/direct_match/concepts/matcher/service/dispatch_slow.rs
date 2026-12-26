//! Cold axis handlers kept off `exec_ops`'s hot L1i loop.

use super::MatcherSessionService;
use super::super::interface::MatcherServicePort;
use instrumentation::Instruments as _;
use super::super::types::{AncMode, Cand, MatchFlow, RegIdx, SubLen, TimeStamp, VmRun};
use crate::direct_match::concepts::vm_ir::schema::{AncScope, AxisExec, InlineKinds, KindSpec};
use crate::direct_match::schema::MatcherTiming;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::{Count, FieldCode};

impl<Owner: MatcherServicePort, T: SyntaxTreeServicePort> MatcherSessionService<'_, Owner, T> {
    #[cold]
    #[inline(never)]
    pub(super) fn exec_field_node_slow(
        &mut self,
        run: &mut VmRun<'_, '_, T::Node>,
        pc: Count,
        owner: Cand<T::Node>,
        dst: RegIdx,
        field: FieldCode,
        kinds: InlineKinds,
        sub_len: SubLen,
        exec: AxisExec,
        anc: AncScope,
    ) -> Result<MatchFlow, WalkError> {
        let t0 = self.stamp(run.step);
        let sess = self.begin_axis(dst, pc, sub_len, exec);
        let flow =
            self.exec_field_node(run, owner, field, KindSpec::Inline(kinds), anc, sess)?;
        if let (TimeStamp::Recorded(s), MatcherTiming::Active(tm)) = (t0, &mut run.step.timing) {
            tm.child_ns += self.instruments.now_ns().saturating_sub(s.0);
        }
        Ok(flow)
    }

    #[cold]
    #[inline(never)]
    pub(super) fn exec_parent_node_slow(
        &mut self,
        run: &mut VmRun<'_, '_, T::Node>,
        pc: Count,
        owner: Cand<T::Node>,
        dst: RegIdx,
        kinds: InlineKinds,
        sub_len: SubLen,
        exec: AxisExec,
        anc: AncScope,
    ) -> Result<MatchFlow, WalkError> {
        let t0 = self.stamp(run.step);
        let sess = self.begin_axis(dst, pc, sub_len, exec);
        let flow = self.exec_anc_axis(
            run,
            owner,
            KindSpec::Inline(kinds),
            &[],
            AncMode::Parent,
            anc,
            sess,
        )?;
        if let (TimeStamp::Recorded(s), MatcherTiming::Active(tm)) = (t0, &mut run.step.timing) {
            tm.anc_ns += self.instruments.now_ns().saturating_sub(s.0);
        }
        Ok(flow)
    }
}
