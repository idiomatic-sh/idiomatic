//! Hot opcode dispatch loop (`exec_ops`) for the flat register VM matcher.

use super::MatcherSessionService;
use super::local;
use super::super::constants::UNRESOLVED_FI;
use super::super::interface::MatcherServicePort;
use instrumentation::Instruments as _;
use super::super::types::{
    AncMode, Cand, FastFieldStep, JoinIdx, KeyNum, MatchFlow, NodeStep, RegIdx, SubLen, TimeStamp,
    VmRun,
};
use crate::direct_match::concepts::vm_ir::schema::{
    AncScope, AxisExec, InlineKinds, KindSpec, SibKeyMode, VmOp,
};
use crate::direct_match::schema::{
    AncKindsRef, ClauseId, CompiledClause, MatcherTiming, SlotAncKinds, SourceBytes, StructuralHit,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{FieldChild, OperatorTag};
use ryo_language::{Count, FieldCode, Flag};
use ryo_plan::pattern_plan::types::Navigation;

impl<Owner: MatcherServicePort, T: SyntaxTreeServicePort> MatcherSessionService<'_, Owner, T> {
    #[inline]
    pub(super) fn run_vm(
        &mut self,
        step: &mut NodeStep<'_, T::Node>,
        cid: ClauseId,
        root_cand: Cand<T::Node>,
        clause: &CompiledClause,
        hits: &mut Vec<StructuralHit<T::Node>>,
    ) -> Result<(), WalkError> {
        self.state.regs.clear();
        self.state.regs.push(root_cand);
        self.state.slots.clear();
        self.state.cont_depth = Count(0);
        self.state.snap_slots.clear();
        self.state.snap_ends.clear();
        self.state.key_stack.clear();
        self.state.anc_save.clear();
        self.state.anc_pool.clear();
        let orig_base = step.base_ancestors;
        let mut run = VmRun {
            step,
            orig_base,
            prog: &clause.vm,
            cid,
            uses_index: clause.uses_index,
            anc_count_slots: &clause.anc_count_slots,
            hits,
        };
        match self.exec_ops(&mut run, Count(0))? {
            MatchFlow::Continue | MatchFlow::Stop => {}
        }
        Ok(())
    }

    #[inline]
    fn try_field_node_fast(
        &mut self,
        owner: Cand<T::Node>,
        dst: RegIdx,
        field: FieldCode,
        kinds: InlineKinds,
        sub_len: SubLen,
        exec: AxisExec,
        pc: &mut Count,
    ) -> FastFieldStep {
        let Cand::Node { node: on, .. } = owner else {
            return FastFieldStep::Fallthrough;
        };
        match self.tree.field_child(on, field) {
            FieldChild::Absent => {
                if exec == AxisExec::ProbeAbsent {
                    pc.0 += usize::from(sub_len.0);
                    return FastFieldStep::Advance;
                }
                FastFieldStep::ReturnContinue
            }
            FieldChild::Single(ch) => {
                if !matches!(
                    exec,
                    AxisExec::ProbeExists | AxisExec::StreamExists | AxisExec::StreamFirst
                ) {
                    return FastFieldStep::Fallthrough;
                }
                let cf = self.tree.node(ch);
                if local::inline_kinds_matches(kinds, cf.kind) == Flag::Lowered {
                    return FastFieldStep::ReturnContinue;
                }
                self.state.set_reg(
                    Count(usize::from(dst.0)),
                    Cand::Node {
                        node: ch,
                        facts: cf,
                        fi: Count(0),
                    },
                );
                pc.0 += 1;
                FastFieldStep::Advance
            }
            FieldChild::Multiple => FastFieldStep::Fallthrough,
        }
    }

    pub(super) fn exec_ops(
        &mut self,
        run: &mut VmRun<'_, '_, T::Node>,
        start_pc: Count,
    ) -> Result<MatchFlow, WalkError> {
        let mut pc = start_pc.0;
        while let Some(op) = run.prog.ops.get(pc) {
            match op {
                VmOp::CheckPrefix { reg, prefix } => {
                    let b = local::slice_of(
                        run.step.source,
                        self.state.regs[usize::from(*reg)].span(),
                    )?;
                    if !b.0.starts_with(prefix.as_ref()) {
                        return Ok(MatchFlow::Continue);
                    }
                }
                VmOp::ExcludePrefix { reg, prefix } => {
                    let b = local::slice_of(
                        run.step.source,
                        self.state.regs[usize::from(*reg)].span(),
                    )?;
                    if b.0.starts_with(prefix.as_ref()) {
                        return Ok(MatchFlow::Continue);
                    }
                }
                VmOp::CheckFactNum {
                    reg,
                    prop,
                    op,
                    expected,
                } => {
                    let t0 = self.stamp(run.step);
                    let val = self.read_fact(self.state.regs[usize::from(*reg)], *prop)?;
                    let ok = local::check_fact_num(val, *op, KeyNum(*expected));
                    self.record_local_ns(t0, run.step);
                    if ok == Flag::Lowered {
                        return Ok(MatchFlow::Continue);
                    }
                }
                VmOp::CheckFactBytes {
                    reg,
                    prop,
                    op,
                    expected,
                } => {
                    let t0 = self.stamp(run.step);
                    let val = self.read_fact(self.state.regs[usize::from(*reg)], *prop)?;
                    let ok = local::check_fact_bytes(
                        val,
                        *op,
                        SourceBytes(expected.as_ref()),
                    );
                    self.record_local_ns(t0, run.step);
                    if ok == Flag::Lowered {
                        return Ok(MatchFlow::Continue);
                    }
                }
                VmOp::CheckFact { reg, test } => {
                    let t0 = self.stamp(run.step);
                    let val =
                        self.read_fact(self.state.regs[usize::from(*reg)], test.property)?;
                    let ok = local::check_fact_test(val, test);
                    self.record_local_ns(t0, run.step);
                    if ok == Flag::Lowered {
                        return Ok(MatchFlow::Continue);
                    }
                }
                VmOp::CheckFactOr { reg, tests } => {
                    if self.check_fact_or_cold(run, RegIdx(*reg), tests)? == Flag::Lowered {
                        return Ok(MatchFlow::Continue);
                    }
                }
                VmOp::CheckFieldIndex { reg, test } => {
                    let cand = self.state.regs[usize::from(*reg)];
                    let fi = match cand {
                        Cand::Node { fi, .. } if fi == UNRESOLVED_FI => {
                            self.resolve_field_index(run, cand)
                        }
                        Cand::Node { fi, .. } | Cand::Token { fi, .. } => fi,
                    };
                    if local::apply_ord(test.operator, fi.0.cmp(&test.expected.0)) == Flag::Lowered
                    {
                        return Ok(MatchFlow::Continue);
                    }
                }
                VmOp::CheckTag { reg, tags } => {
                    let tag = match self.state.regs[usize::from(*reg)] {
                        Cand::Node { facts, .. } => facts.tag,
                        Cand::Token { .. } => OperatorTag::Absent,
                    };
                    if !matches!(tag, OperatorTag::Kind(tk) if tags.contains(&tk)) {
                        return Ok(MatchFlow::Continue);
                    }
                }
                VmOp::CheckOp { reg, data } => {
                    if self.check_op_cold(run, RegIdx(*reg), data)? == Flag::Lowered {
                        return Ok(MatchFlow::Continue);
                    }
                }
                VmOp::CheckSource { reg, data } => {
                    if self.check_source_cold(run, RegIdx(*reg), data)? == Flag::Lowered {
                        return Ok(MatchFlow::Continue);
                    }
                }
                VmOp::CheckLine {
                    reg,
                    line_head,
                    exact,
                } => {
                    if self.check_line_cold(run, RegIdx(*reg), *line_head, *exact)?
                        == Flag::Lowered
                    {
                        return Ok(MatchFlow::Continue);
                    }
                }
                VmOp::CheckRegex { reg, data } => {
                    if self.check_regex_cold(run, RegIdx(*reg), data)? == Flag::Lowered {
                        return Ok(MatchFlow::Continue);
                    }
                }
                VmOp::CheckJoin { self_reg, join_idx } => {
                    if self.check_join_cold(run, RegIdx(*self_reg), JoinIdx(*join_idx))?
                        == Flag::Lowered
                    {
                        return Ok(MatchFlow::Continue);
                    }
                }
                VmOp::CaptureWhole { reg, slot } => {
                    let cand = self.state.regs[usize::from(*reg)];
                    let mut bound = local::make_bound_slot(*slot, cand);
                    if run.uses_index == Flag::Raised && bound.field_index == UNRESOLVED_FI {
                        bound.field_index = self.resolve_field_index(run, cand);
                    }
                    if !run.anc_count_slots.is_empty() && run.anc_count_slots.contains(slot) {
                        bound.anc_ref = self.capture_anc_kinds(run.step, cand);
                    }
                    self.state.slots.push(bound);
                }
                VmOp::CapturePattern { reg, slot, pattern } => {
                    let cand = self.state.regs[usize::from(*reg)];
                    return self.exec_capture(run, Count(pc), cand, *slot, pattern);
                }
                VmOp::FieldNode {
                    src,
                    dst,
                    field,
                    kinds,
                    sub_len,
                    exec,
                    anc,
                } => {
                    let owner = self.state.regs[usize::from(*src)];
                    if *anc == AncScope::None
                        && local::timing_is_active(&run.step.timing) == Flag::Lowered
                    {
                        let mut cur_pc = Count(pc);
                        let step = self.try_field_node_fast(
                            owner,
                            RegIdx(*dst),
                            *field,
                            *kinds,
                            SubLen(*sub_len),
                            *exec,
                            &mut cur_pc,
                        );
                        pc = cur_pc.0;
                        match step {
                            FastFieldStep::ReturnContinue => return Ok(MatchFlow::Continue),
                            FastFieldStep::Advance => continue,
                            FastFieldStep::Fallthrough => {}
                        }
                    }
                    return self.exec_field_node_slow(
                        run,
                        Count(pc),
                        owner,
                        RegIdx(*dst),
                        *field,
                        *kinds,
                        SubLen(*sub_len),
                        *exec,
                        *anc,
                    );
                }
                VmOp::FieldNodeMulti(d) => {
                    let t0 = self.stamp(run.step);
                    let owner = self.state.regs[usize::from(d.src)];
                    let sess = self.begin_axis(RegIdx(d.dst), Count(pc), SubLen(d.sub_len), d.exec);
                    let flow = self.exec_field_node(
                        run,
                        owner,
                        d.field,
                        KindSpec::General(&d.kinds),
                        d.anc,
                        sess,
                    )?;
                    if let (TimeStamp::Recorded(s), MatcherTiming::Active(tm)) =
                        (t0, &mut run.step.timing)
                    {
                        tm.child_ns += self.instruments.now_ns().saturating_sub(s.0);
                    }
                    return Ok(flow);
                }
                VmOp::ParentNode {
                    src,
                    dst,
                    kinds,
                    sub_len,
                    exec,
                    anc,
                } => {
                    let owner = self.state.regs[usize::from(*src)];
                    if *anc == AncScope::None
                        && local::timing_is_active(&run.step.timing) == Flag::Lowered
                        && matches!(owner, Cand::Node { .. })
                        && matches!(
                            *exec,
                            AxisExec::ProbeExists | AxisExec::StreamExists | AxisExec::StreamFirst
                        )
                    {
                        let Some(p) = run
                            .step
                            .extra_ancestors
                            .last()
                            .or_else(|| run.step.base_ancestors.last())
                            .copied()
                        else {
                            return Ok(MatchFlow::Continue);
                        };
                        if local::inline_kinds_matches(*kinds, p.facts.kind) == Flag::Lowered {
                            return Ok(MatchFlow::Continue);
                        }
                        self.state.set_reg(
                            Count(usize::from(*dst)),
                            Cand::Node {
                                node: p.node,
                                facts: p.facts,
                                fi: UNRESOLVED_FI,
                            },
                        );
                        pc += 1;
                        continue;
                    }
                    return self.exec_parent_node_slow(
                        run,
                        Count(pc),
                        owner,
                        RegIdx(*dst),
                        *kinds,
                        SubLen(*sub_len),
                        *exec,
                        *anc,
                    );
                }
                VmOp::ParentNodeMulti(d) => {
                    let t0 = self.stamp(run.step);
                    let owner = self.state.regs[usize::from(d.src)];
                    let sess = self.begin_axis(RegIdx(d.dst), Count(pc), SubLen(d.sub_len), d.exec);
                    let flow = self.exec_anc_axis(
                        run,
                        owner,
                        KindSpec::General(&d.kinds),
                        &[],
                        AncMode::Parent,
                        d.anc,
                        sess,
                    )?;
                    if let (TimeStamp::Recorded(s), MatcherTiming::Active(tm)) =
                        (t0, &mut run.step.timing)
                    {
                        tm.anc_ns += self.instruments.now_ns().saturating_sub(s.0);
                    }
                    return Ok(flow);
                }
                VmOp::NearestNode(d) | VmOp::AncestorNode(d) => {
                    let mode = if matches!(op, VmOp::NearestNode(_)) {
                        AncMode::Nearest
                    } else {
                        AncMode::Ancestor
                    };
                    let t0 = self.stamp(run.step);
                    let owner = self.state.regs[usize::from(d.src)];
                    let sess = self.begin_axis(RegIdx(d.dst), Count(pc), SubLen(d.sub_len), d.exec);
                    let flow = self.exec_anc_axis(
                        run,
                        owner,
                        KindSpec::General(&d.kinds),
                        &d.stops,
                        mode,
                        d.anc,
                        sess,
                    )?;
                    if let (TimeStamp::Recorded(s), MatcherTiming::Active(tm)) =
                        (t0, &mut run.step.timing)
                    {
                        tm.anc_ns += self.instruments.now_ns().saturating_sub(s.0);
                    }
                    return Ok(flow);
                }
                VmOp::SemanticEdge(d) => {
                    let t0 = self.stamp(run.step);
                    let owner = self.state.regs[usize::from(d.src)];
                    let sess = self.begin_axis(RegIdx(d.dst), Count(pc), SubLen(d.sub_len), d.exec);
                    let flow = self.exec_semantic_edge(run, owner, d, sess)?;
                    if let (TimeStamp::Recorded(s), MatcherTiming::Active(tm)) =
                        (t0, &mut run.step.timing)
                    {
                        tm.child_ns += self.instruments.now_ns().saturating_sub(s.0);
                    }
                    return Ok(flow);
                }
                VmOp::ChildAxis(d) => {
                    let t0 = self.stamp(run.step);
                    let owner = self.state.regs[usize::from(d.src)];
                    let sess = self.begin_axis(RegIdx(d.dst), Count(pc), SubLen(d.sub_len), d.exec);
                    let flow = self.exec_child_axis(run, owner, d, sess)?;
                    if let (TimeStamp::Recorded(s), MatcherTiming::Active(tm)) =
                        (t0, &mut run.step.timing)
                    {
                        tm.child_ns += self.instruments.now_ns().saturating_sub(s.0);
                    }
                    return Ok(flow);
                }
                VmOp::DescendantAxis(d) => {
                    let t0 = self.stamp(run.step);
                    let owner = self.state.regs[usize::from(d.src)];
                    let sess = self.begin_axis(RegIdx(d.dst), Count(pc), SubLen(d.sub_len), d.exec);
                    let flow = self.exec_desc_axis(run, owner, d, sess)?;
                    if let (TimeStamp::Recorded(s), MatcherTiming::Active(tm)) =
                        (t0, &mut run.step.timing)
                    {
                        tm.desc_ns += self.instruments.now_ns().saturating_sub(s.0);
                    }
                    return Ok(flow);
                }
                VmOp::SiblingAxis(d) => {
                    let t0 = self.stamp(run.step);
                    let owner = self.state.regs[usize::from(d.src)];
                    let sess = self.begin_axis(RegIdx(d.dst), Count(pc), SubLen(d.sub_len), d.exec);
                    let flow = self.exec_sibling_axis(run, owner, d, sess)?;
                    if let (TimeStamp::Recorded(s), MatcherTiming::Active(tm)) =
                        (t0, &mut run.step.timing)
                    {
                        let dt = self.instruments.now_ns().saturating_sub(s.0);
                        if matches!(
                            d.nav,
                            Navigation::After
                                | Navigation::Before
                                | Navigation::Field(_)
                                | Navigation::Child
                        ) && !matches!(d.key_mode, SibKeyMode::Unkeyed)
                        {
                            tm.keyed_sib_ns += dt;
                        } else {
                            tm.sib_ns += dt;
                        }
                    }
                    return Ok(flow);
                }
                VmOp::EndSub => {
                    let depth = self.state.cont_depth.0;
                    if depth > 0 && usize::from(self.state.cont_end_pc[depth - 1].0) == pc {
                        return self.exec_end_sub(run);
                    }
                }
                VmOp::Emit => {
                    let anc_kinds = if self.state.anc_pool.is_empty() {
                        Vec::new()
                    } else {
                        self.state
                            .slots
                            .iter()
                            .filter_map(|b| match b.anc_ref {
                                AncKindsRef::Pool(idx) => self
                                    .state
                                    .anc_pool
                                    .get(idx as usize)
                                    .map(|ks| SlotAncKinds {
                                        slot: b.slot,
                                        kinds: ks.clone(),
                                    }),
                                AncKindsRef::None => None,
                            })
                            .collect()
                    };
                    run.hits.push(StructuralHit {
                        clause: run.cid,
                        bindings: self.state.slots.clone(),
                        anc_kinds,
                    });
                    return Ok(MatchFlow::Continue);
                }
            }
            pc += 1;
        }
        Ok(MatchFlow::Continue)
    }
}
