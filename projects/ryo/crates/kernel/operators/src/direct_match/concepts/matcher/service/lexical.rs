//! Lexical-only VM opcode dispatch and scratch reclamation for rejected files.

use super::super::constants::UNRESOLVED_FI;
use super::super::interface::MatcherServicePort;
use super::super::schema::{JoinIdx, MatchFlow, RegIdx};
use super::super::types::{Cand, TokenRootAnchor, VmMatchTarget, VmRun};
use super::{MatcherLexicalSessionService, OpStep, local};
use crate::direct_match::concepts::matched_hits::schema::{HitHeader, SlabLen, SlabStart};
use crate::direct_match::concepts::program_ir::schema::{
    DirectBoundNode, TokenRootPresence, TokenRootVm,
};
use crate::direct_match::concepts::vm_ir::schema::{ClauseId, LexicalNoNode};
use crate::direct_match::concepts::vm_ops::schema::VmOp;
use crate::direct_match::schema::CompiledClause;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::schema::NodeFacts;
use ryo_language::{Count, Flag, SyntaxProperty};
use std::mem;

impl<Owner, L> MatcherLexicalSessionService<'_, Owner, L>
where
    Owner: MatcherServicePort,
    L: LexicalFileServicePort,
{
    /// Reclaim lifetime-free lexical buffers back into `self.scratch_home`, preserving all AST scratch.
    pub(super) fn reclaim_lexical_scratch(&mut self) {
        let home = &mut *self.scratch_home;
        let state = &mut self.state;
        mem::swap(&mut home.root_tokens, &mut state.root_tokens);
        mem::swap(&mut home.toks_buf, &mut state.toks_buf);
        mem::swap(&mut home.snap_ends, &mut state.snap_ends);
        mem::swap(&mut home.tuple_buf, &mut state.tuple_buf);
        home.clear_and_cap_lexical_vectors();
    }

    /// Match one file or line root span against `clause.vm`.
    #[inline]
    pub(super) fn exec_lexical_root(
        &mut self,
        target: &mut VmMatchTarget<'_, '_, LexicalNoNode>,
        cid: ClauseId,
        facts: NodeFacts,
        clause: &CompiledClause,
    ) -> Result<(), WalkError> {
        let root_cand = Cand::Node {
            node: LexicalNoNode,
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
        self.state.set_reg(Count(0), root_cand);
        self.state.truncate_slots(Count(0));
        self.state.cont_depth = Count(0);
        let res = self.exec_lexical_ops(&mut run, Count(0));
        self.state.truncate_slots(Count(0));
        match res {
            Ok(MatchFlow::Continue | MatchFlow::Stop) => Ok(()),
            Err(err) => {
                self.state.clear_vm_scratch_on_err();
                Err(err)
            }
        }
    }

    /// Match one lexical token root anchor against `clause`.
    #[inline]
    pub(super) fn exec_lexical_token_root(
        &mut self,
        target: &mut VmMatchTarget<'_, '_, LexicalNoNode>,
        cid: ClauseId,
        anchor: TokenRootAnchor<LexicalNoNode>,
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
        self.state.set_reg(Count(0), root_cand);
        self.state.truncate_slots(Count(0));
        self.state.cont_depth = Count(0);
        let res = self.exec_lexical_ops(&mut run, Count(0));
        self.state.truncate_slots(Count(0));
        match res {
            Ok(MatchFlow::Continue | MatchFlow::Stop) => Ok(()),
            Err(err) => {
                self.state.clear_vm_scratch_on_err();
                Err(err)
            }
        }
    }

    /// Read a lexical token fact for `cand`, returning `Absent` for synthetic file/line roots.
    #[inline]
    pub(super) fn read_lexical_cand_fact(
        &self,
        cand: Cand<LexicalNoNode>,
        prop: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        match cand {
            Cand::Token { token, .. } => self.lexical.token_fact(token, prop),
            Cand::Node { .. } => Ok(SyntaxValue::Absent),
        }
    }

    /// Read a lexical token fact for a bound slot.
    #[inline]
    pub(super) fn read_lexical_bound_fact(
        &self,
        node: DirectBoundNode<LexicalNoNode>,
        prop: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        match node {
            DirectBoundNode::Token { token, .. } => self.lexical.token_fact(token, prop),
            DirectBoundNode::Node(_) | DirectBoundNode::Leaf => Ok(SyntaxValue::Absent),
        }
    }

    /// Emit one lexical hit directly into `run.hits`.
    fn exec_lexical_emit(
        &self,
        run: &mut VmRun<'_, '_, LexicalNoNode>,
    ) -> Result<MatchFlow, WalkError> {
        let slots = self.state.slots.as_slice();
        let Ok(bindings_start) = u32::try_from(run.hits.bindings.len()) else {
            return Err(WalkError::Library);
        };
        let Ok(bindings_len) = u16::try_from(slots.len()) else {
            return Err(WalkError::Library);
        };
        let Ok(anc_start) = u32::try_from(run.hits.anc_counts.len()) else {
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
            anc_len: SlabLen(0),
        });
        Ok(MatchFlow::Continue)
    }

    /// Execute one local non-axis lexical VM opcode, failing loudly on any non-local or AST-only op.
    fn exec_lexical_local_op(
        &mut self,
        run: &mut VmRun<'_, '_, LexicalNoNode>,
        op: &VmOp,
    ) -> Result<Flag, WalkError> {
        match op {
            VmOp::CheckPrefix { reg, prefix } => {
                let bytes = local::slice_of(run.step.source, self.state.reg(RegIdx(*reg))?.span())?;
                Ok(if bytes.0.starts_with(prefix) {
                    Flag::Raised
                } else {
                    Flag::Lowered
                })
            }
            VmOp::ExcludePrefix { reg, prefix } => {
                let bytes = local::slice_of(run.step.source, self.state.reg(RegIdx(*reg))?.span())?;
                Ok(if bytes.0.starts_with(prefix) {
                    Flag::Lowered
                } else {
                    Flag::Raised
                })
            }
            VmOp::CheckSource { reg, data } => self.check_lexical_source(run, RegIdx(*reg), data),
            VmOp::CheckLine {
                reg,
                line_head,
                exact,
            } => self.check_lexical_line(run, RegIdx(*reg), *line_head, *exact),
            VmOp::CheckRegex { reg, data } => self.check_lexical_regex(run, RegIdx(*reg), data),
            VmOp::CheckFact { reg, test } => {
                let val =
                    self.read_lexical_cand_fact(self.state.reg(RegIdx(*reg))?, test.property)?;
                Ok(local::check_fact_test(&val, test))
            }
            VmOp::CheckFactOr { reg, tests } => self.check_lexical_fact_or(RegIdx(*reg), tests),
            VmOp::CheckJoin { self_reg, join_idx } => {
                self.check_lexical_join(run, RegIdx(*self_reg), JoinIdx(*join_idx))
            }
            VmOp::CheckTupleSet(check) => self.check_lexical_tuple_set(run, check),
            VmOp::CaptureWhole { reg, slot } => {
                let cand = self.state.reg(RegIdx(*reg))?;
                self.state.slots.push(local::make_bound_slot(*slot, cand));
                Ok(Flag::Raised)
            }
            VmOp::CapturePattern { .. }
            | VmOp::DescendantAxis(_)
            | VmOp::EndSub
            | VmOp::Emit
            | VmOp::CheckFieldIndex { .. }
            | VmOp::CheckTag { .. }
            | VmOp::CheckOp { .. }
            | VmOp::FieldNode { .. }
            | VmOp::ParentNode { .. }
            | VmOp::FieldNodeMulti(_)
            | VmOp::ParentNodeMulti(_)
            | VmOp::NearestNode(_)
            | VmOp::AncestorNode(_)
            | VmOp::SemanticEdge(_)
            | VmOp::ChildAxis(_)
            | VmOp::SiblingAxis(_) => Err(WalkError::Library),
        }
    }

    /// Execute syntax-independent VM opcodes starting at `start_pc`, failing loudly on AST-only ops.
    pub(super) fn exec_lexical_ops(
        &mut self,
        run: &mut VmRun<'_, '_, LexicalNoNode>,
        start_pc: Count,
    ) -> Result<MatchFlow, WalkError> {
        let mut pc = start_pc.0;
        let mut should_emit = Flag::Lowered;
        while let Some(op) = run.prog.ops.get(pc) {
            let step = match op {
                VmOp::CheckPrefix { .. }
                | VmOp::ExcludePrefix { .. }
                | VmOp::CheckSource { .. }
                | VmOp::CheckLine { .. }
                | VmOp::CheckRegex { .. }
                | VmOp::CheckFact { .. }
                | VmOp::CheckFactOr { .. }
                | VmOp::CheckJoin { .. }
                | VmOp::CheckTupleSet(_)
                | VmOp::CaptureWhole { .. } => {
                    if self.exec_lexical_local_op(run, op)? == Flag::Lowered {
                        OpStep::Return(MatchFlow::Continue)
                    } else {
                        OpStep::Next
                    }
                }
                VmOp::CapturePattern { reg, slot, pattern } => {
                    let cand = self.state.reg(RegIdx(*reg))?;
                    let flow = self.exec_lexical_capture(run, Count(pc), cand, *slot, pattern)?;
                    OpStep::Return(flow)
                }
                VmOp::DescendantAxis(spec) => {
                    let flow = self.exec_lexical_descendant(run, Count(pc), spec)?;
                    OpStep::Return(flow)
                }
                VmOp::EndSub => {
                    let depth = self.state.cont_depth.0;
                    let closes_top = depth.checked_sub(1).is_some_and(|prev| {
                        self.state
                            .cont_end_pc
                            .get(prev)
                            .is_some_and(|end_pc| usize::from(end_pc.0) == pc)
                    });
                    if closes_top {
                        OpStep::Return(self.exec_lexical_end_sub(run)?)
                    } else {
                        OpStep::Next
                    }
                }
                VmOp::Emit => {
                    should_emit = Flag::Raised;
                    break;
                }
                VmOp::CheckFieldIndex { .. }
                | VmOp::CheckTag { .. }
                | VmOp::CheckOp { .. }
                | VmOp::FieldNode { .. }
                | VmOp::ParentNode { .. }
                | VmOp::FieldNodeMulti(_)
                | VmOp::ParentNodeMulti(_)
                | VmOp::NearestNode(_)
                | VmOp::AncestorNode(_)
                | VmOp::SemanticEdge(_)
                | VmOp::ChildAxis(_)
                | VmOp::SiblingAxis(_) => return Err(WalkError::Library),
            };
            match step {
                OpStep::Next => pc += 1,
                OpStep::Jump(target_pc) => pc = target_pc.0,
                OpStep::Return(flow) => return Ok(flow),
            }
        }
        if should_emit == Flag::Raised {
            self.exec_lexical_emit(run)
        } else {
            Ok(MatchFlow::Continue)
        }
    }
}
