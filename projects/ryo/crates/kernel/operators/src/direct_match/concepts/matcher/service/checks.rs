//! Out-of-line cold check and sub-span capture handlers kept off `exec_ops`'s hot L1i loop.

use super::MatcherSessionService;
use super::local;
use super::super::constants::UNRESOLVED_FI;
use super::super::interface::MatcherServicePort;
use instrumentation::Instruments as _;
use super::super::types::{
    Cand, CandMeta, JoinIdx, MatchFlow, NodeStep, RegIdx, TimeStamp, VmRun,
};
use crate::direct_match::concepts::vm_ir::schema::{
    AncScope, CapturePattern, CompiledFactTest, LineExact, OpCheckData, OpSpellingFilter,
    RegexCheckData, SlotTarget, SourceCheckData,
};
use crate::direct_match::schema::{
    AncKindsRef, BoundSlot, DirectBoundNode, MatcherTiming, NodeIdentity,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::NodeOperator;
use ryo_language::{Count, Flag, KindBits, Offset, SyntaxProperty};

#[inline]
const fn cand_meta<N: Copy>(cand: Cand<N>) -> CandMeta {
    match cand {
        Cand::Node { facts, fi, .. } => CandMeta {
            span: facts.span,
            id: NodeIdentity {
                start: facts.span.start,
                end: facts.span.end,
                kind: facts.kind,
            },
            fi,
        },
        Cand::Token { token, fi, .. } => CandMeta {
            span: token.span,
            id: NodeIdentity {
                start: token.span.start,
                end: token.span.end,
                kind: token.kind,
            },
            fi,
        },
    }
}

impl<Owner: MatcherServicePort, T: SyntaxTreeServicePort> MatcherSessionService<'_, Owner, T> {
    #[inline]
    pub(super) fn read_bound_fact(
        &self,
        node: DirectBoundNode<T::Node>,
        prop: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        match node {
            DirectBoundNode::Node(n) => self.tree.fact(n, prop),
            DirectBoundNode::Token { owner, token } => self.tree.token_fact(owner, token, prop),
            DirectBoundNode::Leaf => Ok(SyntaxValue::Absent),
        }
    }

    #[inline]
    pub(super) fn read_fact(
        &self,
        cand: Cand<T::Node>,
        prop: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        match cand {
            Cand::Node { node, .. } => self.tree.fact(node, prop),
            Cand::Token { owner, token, .. } => self.tree.token_fact(owner.node, token, prop),
        }
    }

    #[inline(never)]
    pub(super) fn resolve_field_index(
        &mut self,
        run: &VmRun<'_, '_, T::Node>,
        cand: Cand<T::Node>,
    ) -> Count {
        match cand {
            Cand::Token { fi, .. } => fi,
            Cand::Node { fi, .. } if fi != UNRESOLVED_FI => fi,
            Cand::Node { node, facts, .. } => {
                let Some(parent) = run
                    .step
                    .extra_ancestors
                    .last()
                    .or_else(|| run.step.base_ancestors.last())
                    .copied()
                else {
                    return Count(0);
                };
                let nb = self.state.nodes_buf.len();
                self.tree.children(parent.node, &mut self.state.nodes_buf);
                let mut fp = 0_usize;
                for &ch in &self.state.nodes_buf[nb..] {
                    if ch == node {
                        break;
                    }
                    if self.tree.node(ch).field == facts.field {
                        fp += 1;
                    }
                }
                self.state.nodes_buf.truncate(nb);
                Count(fp)
            }
        }
    }

    #[inline]
    pub(super) fn record_local_ns(&self, t0: TimeStamp, step: &mut NodeStep<'_, T::Node>) {
        if let (TimeStamp::Recorded(start), MatcherTiming::Active(tm)) = (t0, &mut step.timing) {
            tm.local_ns += self.instruments.now_ns().saturating_sub(start.0);
        }
    }

    #[inline(never)]
    pub(super) fn check_fact_or_cold(
        &self,
        run: &mut VmRun<'_, '_, T::Node>,
        reg: RegIdx,
        tests: &[CompiledFactTest],
    ) -> Result<Flag, WalkError> {
        let t0 = self.stamp(run.step);
        let cand = self.state.regs[usize::from(reg.0)];
        let mut any = Flag::Lowered;
        for test in tests {
            let val = self.read_fact(cand, test.property)?;
            if local::check_fact_test(val, test) == Flag::Raised {
                any = Flag::Raised;
                break;
            }
        }
        self.record_local_ns(t0, run.step);
        Ok(any)
    }

    #[inline(never)]
    pub(super) fn check_op_cold(
        &self,
        run: &VmRun<'_, '_, T::Node>,
        reg: RegIdx,
        data: &OpCheckData,
    ) -> Result<Flag, WalkError> {
        if matches!(data.allow, OpSpellingFilter::Impossible) {
            return Ok(Flag::Lowered);
        }
        let Cand::Node { node, .. } = self.state.regs[usize::from(reg.0)] else {
            return Ok(Flag::Lowered);
        };
        let NodeOperator::Present { span: osp, .. } = self.tree.operator(node) else {
            return Ok(Flag::Lowered);
        };
        let b = local::slice_of(run.step.source, osp)?;
        if let OpSpellingFilter::OneOf(al) = &data.allow
            && !al.iter().any(|e| e.as_ref() == b.0)
        {
            return Ok(Flag::Lowered);
        }
        Ok(if !data.exclude.iter().any(|f| f.as_ref() == b.0) {
            Flag::Raised
        } else {
            Flag::Lowered
        })
    }

    #[inline(never)]
    pub(super) fn check_source_cold(
        &self,
        run: &VmRun<'_, '_, T::Node>,
        reg: RegIdx,
        data: &SourceCheckData,
    ) -> Result<Flag, WalkError> {
        let b = local::slice_of(run.step.source, self.state.regs[usize::from(reg.0)].span())?;
        Ok(
            if data.allow.iter().all(|g| g.iter().any(|x| x.as_ref() == b.0))
                && !data.exclude.iter().any(|x| x.as_ref() == b.0)
            {
                Flag::Raised
            } else {
                Flag::Lowered
            },
        )
    }

    #[inline(never)]
    pub(super) fn check_line_cold(
        &self,
        run: &mut VmRun<'_, '_, T::Node>,
        reg: RegIdx,
        line_head: AncScope,
        exact: LineExact,
    ) -> Result<Flag, WalkError> {
        let lo = usize::try_from(self.state.regs[usize::from(reg.0)].span().start.0)
            .map_err(|_| WalkError::Library)?;
        let starts = local::ensure_line_starts(run.step.source, run.step.line_starts);
        let line = starts.partition_point(|x| x.0 <= lo);
        if let LineExact::Exact(e) = exact
            && line != e.0
        {
            return Ok(Flag::Lowered);
        }
        if line_head == AncScope::Track {
            let ls = starts.get(line.saturating_sub(1)).map_or(0, |c| c.0);
            if !run
                .step
                .source
                .0
                .get(ls..lo)
                .ok_or(WalkError::Library)?
                .iter()
                .all(|&b| matches!(b, b' ' | b'\t' | b'\x0c'))
            {
                return Ok(Flag::Lowered);
            }
        }
        Ok(Flag::Raised)
    }

    #[inline(never)]
    pub(super) fn check_regex_cold(
        &self,
        run: &VmRun<'_, '_, T::Node>,
        reg: RegIdx,
        data: &RegexCheckData,
    ) -> Result<Flag, WalkError> {
        let b = local::slice_of(run.step.source, self.state.regs[usize::from(reg.0)].span())?;
        Ok(
            if local::needles_ok(&data.needles, b) == Flag::Raised
                && data
                    .matches
                    .iter()
                    .all(|r| local::regex_is_match(r, b) == Flag::Raised)
                && !data
                    .excludes
                    .iter()
                    .any(|r| local::regex_is_match(r, b) == Flag::Raised)
            {
                Flag::Raised
            } else {
                Flag::Lowered
            },
        )
    }

    #[inline(never)]
    pub(super) fn check_join_cold(
        &self,
        run: &mut VmRun<'_, '_, T::Node>,
        self_reg: RegIdx,
        join_idx: JoinIdx,
    ) -> Result<Flag, WalkError> {
        let jt = &run.prog.joins[usize::from(join_idx.0)];
        let cand = self.state.regs[usize::from(self_reg.0)];
        self.check_join(run, cand, jt)
    }

    #[inline(never)]
    pub(super) fn capture_anc_kinds(
        &mut self,
        step: &NodeStep<'_, T::Node>,
        cand: Cand<T::Node>,
    ) -> AncKindsRef {
        let mut kinds: Vec<KindBits> = Vec::with_capacity(
            step.base_ancestors.len() + step.extra_ancestors.len() + 1,
        );
        for frame in step.base_ancestors {
            kinds.push(frame.facts.kind);
        }
        for frame in step.extra_ancestors.iter() {
            kinds.push(frame.facts.kind);
        }
        if let Cand::Token { owner, .. } = cand {
            let last_node = step
                .extra_ancestors
                .last()
                .or_else(|| step.base_ancestors.last())
                .map(|f| f.node);
            if last_node != Some(owner.node) {
                kinds.push(owner.facts.kind);
            }
        }
        let Ok(idx) = u32::try_from(self.state.anc_pool.len()) else {
            return AncKindsRef::None;
        };
        self.state.anc_pool.push(kinds.into_boxed_slice());
        AncKindsRef::Pool(idx)
    }

    pub(super) fn exec_capture(
        &mut self,
        run: &mut VmRun<'_, '_, T::Node>,
        pc: Count,
        cand: Cand<T::Node>,
        slot: SlotTarget,
        pattern: &CapturePattern,
    ) -> Result<MatchFlow, WalkError> {
        let saved = self.state.slots.len();
        let SlotTarget::Slot(sl) = slot else {
            let ok = match pattern {
                CapturePattern::Whole => Flag::Raised,
                CapturePattern::Group(re) => {
                    if re.is_match(local::slice_of(run.step.source, cand.span())?.0) {
                        Flag::Raised
                    } else {
                        Flag::Lowered
                    }
                }
            };
            if ok == Flag::Lowered {
                return Ok(MatchFlow::Continue);
            }
            return self.exec_ops(run, Count(pc.0 + 1));
        };
        let anc_ref = if !run.anc_count_slots.is_empty() && run.anc_count_slots.contains(&sl) {
            self.capture_anc_kinds(run.step, cand)
        } else {
            AncKindsRef::None
        };
        match pattern {
            CapturePattern::Whole => {
                let mut bound = local::make_bound_slot(sl, cand);
                bound.anc_ref = anc_ref;
                self.state.slots.push(bound);
                let flow = self.exec_ops(run, Count(pc.0 + 1))?;
                self.state.slots.truncate(saved);
                Ok(flow)
            }
            CapturePattern::Group(re) => {
                let meta = cand_meta(cand);
                for cap in re.captures_iter(local::slice_of(run.step.source, meta.span)?.0) {
                    let Some(g) = cap.get(1) else {
                        continue;
                    };
                    let cs = Offset(
                        meta.span.start.0
                            + u32::try_from(g.start()).map_err(|_| WalkError::Library)?,
                    );
                    let ce = Offset(
                        meta.span.start.0
                            + u32::try_from(g.end()).map_err(|_| WalkError::Library)?,
                    );
                    self.state.slots.push(BoundSlot {
                        slot: sl,
                        id: meta.id,
                        start: cs,
                        end: ce,
                        field_index: meta.fi,
                        node: DirectBoundNode::Leaf,
                        anc_ref,
                    });
                    let flow = self.exec_ops(run, Count(pc.0 + 1))?;
                    self.state.slots.truncate(saved);
                    if flow == MatchFlow::Stop {
                        return Ok(MatchFlow::Stop);
                    }
                }
                Ok(MatchFlow::Continue)
            }
        }
    }
}
