//! Hot opcode dispatch loop (`exec_ops`) for the flat register VM matcher.

use super::super::constants::UNRESOLVED_FI;
use super::super::interface::MatcherServicePort;
use super::super::schema::{JoinIdx, MatchFlow, RegIdx};
use super::super::types::{Cand, TokenRootAnchor, VmMatchTarget, VmRun};
use super::{MatcherSessionService, OpStep, checks, local};
use crate::direct_match::concepts::decision_dag::interface::DagResumeHit;
use crate::direct_match::concepts::matched_hits::schema::{HitHeader, SlabLen, SlabStart};
use crate::direct_match::concepts::program_ir::schema::{
    AncKindsRef, TokenRootPresence, TokenRootVm,
};
use crate::direct_match::concepts::vm_ir::schema::{ClauseId, SourceBytes};
use crate::direct_match::concepts::vm_ops::schema::VmOp;
use crate::direct_match::concepts::vm_trie::schema::MAX_DAG_RESUME_NODES;
use crate::direct_match::schema::{CompiledClause, DirectProgram};
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{NodeFacts, OperatorTag};
use ryo_language::{Count, Flag};

impl<Owner, T> MatcherSessionService<'_, Owner, T>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    /// Match one AST node root against `clause`.
    #[inline]
    pub(super) fn exec_root(
        &mut self,
        target: &mut VmMatchTarget<'_, '_, T::Node>,
        cid: ClauseId,
        node: T::Node,
        facts: NodeFacts,
        clause: &CompiledClause,
    ) -> Result<(), WalkError> {
        let root_cand = Cand::Node {
            node,
            facts,
            fi: UNRESOLVED_FI,
        };
        let orig_base = target.step.base_ancestors;
        let mut run = VmRun {
            step: target.step,
            orig_base,
            prog: &clause.vm,
            cid,
            indexed_slots: &clause.indexed_slots,
            anc_count_queries: &clause.anc_count_queries,
            hits: target.hits,
        };
        self.run_vm(&mut run, root_cand)
    }

    /// Match one lexical token root anchor against `clause`.
    #[inline]
    pub(super) fn exec_token_root(
        &mut self,
        target: &mut VmMatchTarget<'_, '_, T::Node>,
        cid: ClauseId,
        anchor: TokenRootAnchor<T::Node>,
        clause: &CompiledClause,
    ) -> Result<(), WalkError> {
        let root_cand = Cand::Token {
            owner: anchor.owner,
            token: anchor.token,
            fi: anchor.field_index,
            pos: anchor.field_index,
        };
        let prog = match &clause.token_root {
            TokenRootPresence::Token(meta) => match &meta.vm {
                TokenRootVm::ClauseVm => &clause.vm,
                TokenRootVm::Dedicated(vm) => vm.as_ref(),
            },
            TokenRootPresence::NodeOnly => &clause.vm,
        };
        let orig_base = target.step.base_ancestors;
        let mut run = VmRun {
            step: target.step,
            orig_base,
            prog,
            cid,
            indexed_slots: &clause.indexed_slots,
            anc_count_queries: &clause.anc_count_queries,
            hits: target.hits,
        };
        self.run_vm(&mut run, root_cand)
    }

    /// Resume VM execution from a pre-seeded `DagResumeHit` prefix handoff.
    #[inline]
    pub(super) fn exec_root_resume(
        &mut self,
        target: &mut VmMatchTarget<'_, '_, T::Node>,
        program: &DirectProgram,
        resume: &DagResumeHit<T::Node>,
        root: T::Node,
        root_facts: NodeFacts,
        clause: &CompiledClause,
    ) -> Result<(), WalkError> {
        let Some(spec) = program.body.resume_specs.get(usize::from(resume.spec_id.0)) else {
            return Err(WalkError::Library);
        };
        let count = usize::from(resume.node_len.0);
        let nodes = resume.nodes.get(..count).ok_or(WalkError::Library)?;
        let mut pc = usize::from(spec.resume_pc);
        while let Some(VmOp::CheckFact { reg, test }) = clause.vm.ops.get(pc)
            && local::borrows_fact(test) == Flag::Raised
        {
            let Ok(idx) = spec.regs.binary_search_by_key(reg, |bind| bind.reg) else {
                return Err(WalkError::Library);
            };
            let node = spec
                .regs
                .get(idx)
                .and_then(|bind| nodes.get(usize::from(bind.node_idx)))
                .ok_or(WalkError::Library)?;
            if self.test_borrowed(*node, test)? == Flag::Lowered {
                return Ok(());
            }
            pc += 1;
        }
        let mut facts_buf = [root_facts; MAX_DAG_RESUME_NODES];
        for (&node, dst) in nodes.iter().zip(&mut facts_buf) {
            if node != root {
                *dst = self.tree.node(node);
            }
        }
        self.state.truncate_slots(Count(0));
        for bind in &spec.regs {
            let nidx = usize::from(bind.node_idx);
            let (Some(&node), Some(&facts)) = (nodes.get(nidx), facts_buf.get(nidx)) else {
                return Err(WalkError::Library);
            };
            self.state.set_reg(
                Count(usize::from(bind.reg)),
                Cand::Node {
                    node,
                    facts,
                    fi: UNRESOLVED_FI,
                },
            );
        }
        for bind in &spec.slots {
            let nidx = usize::from(bind.node_idx);
            let (Some(&node), Some(&facts)) = (nodes.get(nidx), facts_buf.get(nidx)) else {
                return Err(WalkError::Library);
            };
            self.state.slots.push(local::make_bound_slot(
                Count(usize::from(bind.slot)),
                Cand::Node {
                    node,
                    facts,
                    fi: UNRESOLVED_FI,
                },
            ));
        }
        let saved_extra = target.step.extra_ancestors.len();
        for &anc_idx in &spec.extra_anc_nodes {
            let nidx = usize::from(anc_idx);
            let (Some(&node), Some(&facts)) = (nodes.get(nidx), facts_buf.get(nidx)) else {
                target.step.extra_ancestors.truncate(saved_extra);
                return Err(WalkError::Library);
            };
            target.step.extra_ancestors.push(AncestorFrame {
                node,
                kind: facts.kind,
            });
        }
        let orig_base = target.step.base_ancestors;
        let mut run = VmRun {
            step: target.step,
            orig_base,
            prog: &clause.vm,
            cid: resume.cid,
            indexed_slots: &clause.indexed_slots,
            anc_count_queries: &clause.anc_count_queries,
            hits: target.hits,
        };
        let res = self.run_vm_at(&mut run, Count(pc));
        run.step.extra_ancestors.truncate(saved_extra);
        res
    }

    /// Reset per-invocation VM state and execute `run.prog` against `root_cand`.
    #[inline]
    pub(super) fn run_vm(
        &mut self,
        run: &mut VmRun<'_, '_, T::Node>,
        root_cand: Cand<T::Node>,
    ) -> Result<(), WalkError> {
        self.state.set_reg(Count(0), root_cand);
        self.state.truncate_slots(Count(0));
        debug_assert_eq!(
            self.state.snap_slots.len(),
            0,
            "snap_slots must be balanced across VM runs"
        );
        debug_assert_eq!(
            self.state.snap_ends.len(),
            0,
            "snap_ends must be balanced across VM runs"
        );
        debug_assert_eq!(
            self.state.key_stack.len(),
            0,
            "key_stack must be balanced across VM runs"
        );
        debug_assert_eq!(
            self.state.anc_save.len(),
            0,
            "anc_save must be balanced across VM runs"
        );
        debug_assert_eq!(
            self.state.anc_pool.len(),
            0,
            "anc_pool must be cleared after VM runs"
        );
        debug_assert_eq!(
            self.state.anc_query_save.len(),
            0,
            "anc_query_save must be balanced across VM runs"
        );
        self.run_vm_at(run, Count(0))
    }

    /// Execute `run.prog` starting at pre-seeded `start_pc` (with registers and slots already populated).
    #[inline]
    pub(super) fn run_vm_at(
        &mut self,
        run: &mut VmRun<'_, '_, T::Node>,
        start_pc: Count,
    ) -> Result<(), WalkError> {
        self.state.cont_depth = Count(0);
        if !run.anc_count_queries.is_empty() {
            self.state.init_anc_counts_from_base(
                run.anc_count_queries,
                run.step.base_ancestors,
                run.step.base_anc_counts,
                run.step.extra_ancestors,
            )?;
        } else if !self.state.anc_query_counts.is_empty() {
            self.state.clear_anc_run_buffers();
        } else {
            // Query has no ancestor-count predicates and counter buffer is already empty.
        }
        let res = self.exec_ops(run, start_pc);
        if !run.anc_count_queries.is_empty() {
            self.state.clear_anc_run_buffers();
        }
        self.state.truncate_slots(Count(0));
        match res {
            Ok(MatchFlow::Continue | MatchFlow::Stop) => Ok(()),
            Err(err) => {
                self.state.clear_vm_scratch_on_err();
                Err(err)
            }
        }
    }

    /// Emit a completed structural hit directly into `MatchedHits` (zero per-hit heap allocations).
    #[inline]
    fn exec_emit(&self, run: &mut VmRun<'_, '_, T::Node>) -> Result<MatchFlow, WalkError> {
        let slots = self.state.slots.as_slice();
        let anc_pool = &self.state.anc_pool;
        let Ok(bindings_start) = u32::try_from(run.hits.bindings.len()) else {
            return Err(WalkError::Library);
        };
        let Ok(bindings_len) = u16::try_from(slots.len()) else {
            return Err(WalkError::Library);
        };
        let anc_start_usize = run.hits.anc_counts.len();
        let Ok(anc_start) = u32::try_from(anc_start_usize) else {
            return Err(WalkError::Library);
        };
        for bound in slots {
            if let AncKindsRef::Range { start, len } = bound.anc_ref {
                let Ok(lo) = usize::try_from(start) else {
                    return Err(WalkError::Library);
                };
                let hi = lo.checked_add(usize::from(len)).ok_or(WalkError::Library)?;
                let slice = anc_pool.get(lo..hi).ok_or(WalkError::Library)?;
                run.hits.anc_counts.extend_from_slice(slice);
            }
        }
        let Ok(anc_len) = u16::try_from(run.hits.anc_counts.len().saturating_sub(anc_start_usize))
        else {
            return Err(WalkError::Library);
        };
        if run.hits.bindings.capacity() == 0 && !slots.is_empty() {
            run.hits.bindings.reserve(slots.len().max(16));
        }
        run.hits.bindings.extend_from_slice(slots);
        run.hits.headers.push(HitHeader {
            clause: run.cid,
            bindings_start: SlabStart(bindings_start),
            bindings_len: SlabLen(bindings_len),
            anc_start: SlabStart(anc_start),
            anc_len: SlabLen(anc_len),
        });
        Ok(MatchFlow::Continue)
    }

    /// Bind a whole candidate from `reg` into capture `slot`, resolving field index and ancestor counts if needed.
    #[inline]
    fn exec_capture_whole(
        &mut self,
        run: &VmRun<'_, '_, T::Node>,
        reg: RegIdx,
        slot: Count,
    ) -> Result<Flag, WalkError> {
        let cand = self.state.reg(reg)?;
        let mut bound = local::make_bound_slot(slot, cand);
        if bound.field_index == UNRESOLVED_FI && run.indexed_slots.binary_search(&slot).is_ok() {
            bound.field_index = self.resolve_field_index(run, cand)?;
        }
        if !run.anc_count_queries.is_empty()
            && checks::slot_needs_anc_count(run.anc_count_queries, slot) == Flag::Raised
        {
            bound.anc_ref = self.capture_anc_kinds(run.step, cand, slot, run.anc_count_queries)?;
        }
        self.state.slots.push(bound);
        Ok(Flag::Raised)
    }

    /// Check whether `reg`'s raw source bytes begin with `prefix`.
    #[inline]
    fn prefix_matches(
        &self,
        run: &VmRun<'_, '_, T::Node>,
        reg: RegIdx,
        prefix: SourceBytes<'_>,
    ) -> Result<Flag, WalkError> {
        let bytes = local::slice_of(run.step.source, self.state.reg(reg)?.span())?;
        Ok(if bytes.0.starts_with(prefix.0) {
            Flag::Raised
        } else {
            Flag::Lowered
        })
    }

    /// Execute local non-axis predicate and capture opcodes inline.
    #[inline]
    fn exec_local_op(
        &mut self,
        run: &mut VmRun<'_, '_, T::Node>,
        pc: Count,
        op: &VmOp,
    ) -> Result<OpStep, WalkError> {
        let passed = match op {
            VmOp::CheckPrefix { reg, prefix } => {
                self.prefix_matches(run, RegIdx(*reg), SourceBytes(prefix))?
            }
            VmOp::ExcludePrefix { reg, prefix } => {
                if self.prefix_matches(run, RegIdx(*reg), SourceBytes(prefix))? == Flag::Lowered {
                    Flag::Raised
                } else {
                    Flag::Lowered
                }
            }
            VmOp::CheckFact { reg, test } => {
                let cand = self.state.reg(RegIdx(*reg))?;
                if let Cand::Node { node, .. } = cand
                    && local::borrows_fact(test) == Flag::Raised
                {
                    self.test_borrowed(node, test)?
                } else {
                    let val = self.read_fact(cand, test.property)?;
                    local::check_fact_test(&val, test)
                }
            }
            VmOp::CheckFactOr { reg, tests } => self.check_fact_or_cold(RegIdx(*reg), tests)?,
            VmOp::CheckFieldIndex { reg, test } => {
                let cand = self.state.reg(RegIdx(*reg))?;
                let field_idx = match cand {
                    Cand::Node { fi, .. } | Cand::Token { fi, .. } if fi == UNRESOLVED_FI => {
                        self.resolve_field_index(run, cand)?
                    }
                    Cand::Node { fi, .. } | Cand::Token { fi, .. } => fi,
                };
                local::apply_ord(test.operator, field_idx.0.cmp(&test.expected.0))
            }
            VmOp::CheckTag { reg, tags } => {
                let tag = match self.state.reg(RegIdx(*reg))? {
                    Cand::Node { facts, .. } => facts.tag,
                    Cand::Token { .. } => OperatorTag::Absent,
                };
                if matches!(tag, OperatorTag::Kind(tag_kind) if tags.contains(&tag_kind)) {
                    Flag::Raised
                } else {
                    Flag::Lowered
                }
            }
            VmOp::CheckOp { reg, data } => self.check_op_cold(run, RegIdx(*reg), data)?,
            VmOp::CheckSource { reg, data } => self.check_source_cold(run, RegIdx(*reg), data)?,
            VmOp::CheckLine {
                reg,
                line_head,
                exact,
            } => self.check_line_cold(run, RegIdx(*reg), *line_head, *exact)?,
            VmOp::CheckRegex { reg, data } => self.check_regex_cold(run, RegIdx(*reg), data)?,
            VmOp::CheckJoin { self_reg, join_idx } => {
                self.check_join_cold(run, RegIdx(*self_reg), JoinIdx(*join_idx))?
            }
            VmOp::CheckTupleSet(check) => self.check_tuple_set(run, check)?,
            VmOp::CaptureWhole { reg, slot } => {
                self.exec_capture_whole(run, RegIdx(*reg), *slot)?
            }
            VmOp::CapturePattern { reg, slot, pattern } => {
                let cand = self.state.reg(RegIdx(*reg))?;
                let flow = self.exec_capture(run, pc, cand, *slot, pattern)?;
                return Ok(OpStep::Return(flow));
            }
            VmOp::FieldNode { .. }
            | VmOp::FieldNodeMulti(_)
            | VmOp::ParentNode { .. }
            | VmOp::ParentNodeMulti(_)
            | VmOp::NearestNode(_)
            | VmOp::AncestorNode(_)
            | VmOp::SemanticEdge(_)
            | VmOp::ChildAxis(_)
            | VmOp::DescendantAxis(_)
            | VmOp::SiblingAxis(_)
            | VmOp::EndSub
            | VmOp::Emit => Flag::Raised,
        };
        if passed == Flag::Lowered {
            Ok(OpStep::Return(MatchFlow::Continue))
        } else {
            Ok(OpStep::Next)
        }
    }

    /// Execute flat register VM opcodes starting at `start_pc`.
    #[inline]
    pub(super) fn exec_ops(
        &mut self,
        run: &mut VmRun<'_, '_, T::Node>,
        start_pc: Count,
    ) -> Result<MatchFlow, WalkError> {
        let mut pc = start_pc.0;
        let mut should_emit = Flag::Lowered;
        while let Some(op) = run.prog.ops.get(pc) {
            let step = match op {
                VmOp::CheckPrefix { .. }
                | VmOp::ExcludePrefix { .. }
                | VmOp::CheckFact { .. }
                | VmOp::CheckFactOr { .. }
                | VmOp::CheckFieldIndex { .. }
                | VmOp::CheckTag { .. }
                | VmOp::CheckOp { .. }
                | VmOp::CheckSource { .. }
                | VmOp::CheckLine { .. }
                | VmOp::CheckRegex { .. }
                | VmOp::CheckJoin { .. }
                | VmOp::CheckTupleSet(_)
                | VmOp::CaptureWhole { .. }
                | VmOp::CapturePattern { .. } => self.exec_local_op(run, Count(pc), op)?,
                VmOp::FieldNode { .. }
                | VmOp::ParentNode { .. }
                | VmOp::FieldNodeMulti(_)
                | VmOp::ParentNodeMulti(_)
                | VmOp::NearestNode(_)
                | VmOp::AncestorNode(_)
                | VmOp::SemanticEdge(_)
                | VmOp::ChildAxis(_)
                | VmOp::DescendantAxis(_)
                | VmOp::SiblingAxis(_) => self.exec_vm_axis_op(run, Count(pc), op)?,
                VmOp::EndSub => {
                    let depth = self.state.cont_depth.0;
                    let closes_top = depth.checked_sub(1).is_some_and(|prev| {
                        self.state
                            .cont_end_pc
                            .get(prev)
                            .is_some_and(|end_pc| usize::from(end_pc.0) == pc)
                    });
                    if closes_top {
                        let flow = self.exec_end_sub(run)?;
                        OpStep::Return(flow)
                    } else {
                        OpStep::Next
                    }
                }
                VmOp::Emit => {
                    should_emit = Flag::Raised;
                    break;
                }
            };
            match step {
                OpStep::Next => pc += 1,
                OpStep::Jump(target_pc) => pc = target_pc.0,
                OpStep::Return(flow) => return Ok(flow),
            }
        }
        if should_emit == Flag::Raised {
            self.exec_emit(run)
        } else {
            Ok(MatchFlow::Continue)
        }
    }
}
