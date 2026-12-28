//! Hot opcode dispatch loop (`exec_ops`) for the flat register VM matcher.

use super::super::constants::UNRESOLVED_FI;
use super::super::interface::MatcherServicePort;
use super::super::types::{Cand, JoinIdx, KeyNum, MatchFlow, RegIdx, SubLen, VmRun};
use super::{MatcherSessionService, checks, local};
use crate::direct_match::concepts::vm_ir::ops::VmOp;
use crate::direct_match::concepts::vm_ir::schema::{AncScope, AxisExec, InlineKinds};
use crate::direct_match::schema::{MatcherObserver, SourceBytes};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::OperatorTag;
use ryo_language::{Count, FieldCode, Flag};

mod axes;
mod clock;

/// Dispatch transition returned by inline opcode helpers back to `exec_ops`.
enum OpStep {
    /// Advance program counter by one instruction.
    Next,
    /// Jump directly to target program counter `pc`.
    Jump(usize),
    /// Return immediately from `exec_ops` with `MatchFlow`.
    Return(MatchFlow),
}

/// Bundled inline `VmOp::FieldNode` fields for `exec_field_node`.
#[derive(Clone, Copy)]
struct FieldNodeOp {
    /// Source owner register.
    src: RegIdx,
    /// Destination child register.
    dst: RegIdx,
    /// Target AST field code.
    field: FieldCode,
    /// Inline kind filter.
    kinds: InlineKinds,
    /// Sub-block instruction count.
    sub_len: SubLen,
    /// Quantifier execution strategy.
    exec: AxisExec,
    /// Ancestor tracking policy.
    anc: AncScope,
}

/// Bundled inline `VmOp::ParentNode` fields for `exec_parent_node`.
#[derive(Clone, Copy)]
struct ParentNodeOp {
    /// Source candidate register.
    src: RegIdx,
    /// Destination parent register.
    dst: RegIdx,
    /// Inline kind filter.
    kinds: InlineKinds,
    /// Sub-block instruction count.
    sub_len: SubLen,
    /// Quantifier execution strategy.
    exec: AxisExec,
    /// Ancestor tracking policy.
    anc: AncScope,
}

/// Borrowed execution stage for `dispatch.rs`.
pub(super) struct DispatchStage<'m, S> {
    /// Borrowed matcher session service.
    pub(super) svc: &'m mut S,
}

impl<Owner, T, O> DispatchStage<'_, MatcherSessionService<'_, Owner, T, O>>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
    O: MatcherObserver,
{
    /// Reset per-invocation VM state and execute `run.prog` against `root_cand`.
    #[inline]
    pub(super) fn run_vm(
        &mut self,
        run: &mut VmRun<'_, '_, T::Node>,
        root_cand: Cand<T::Node>,
    ) -> Result<(), WalkError> {
        self.svc.state.set_reg(Count(0), root_cand);
        self.svc.state.truncate_slots(0);
        self.svc.state.cont_depth = Count(0);
        debug_assert_eq!(
            self.svc.state.snap_slots.len(),
            0,
            "snap_slots must be balanced across VM runs"
        );
        debug_assert_eq!(
            self.svc.state.snap_ends.len(),
            0,
            "snap_ends must be balanced across VM runs"
        );
        debug_assert_eq!(
            self.svc.state.key_stack.len(),
            0,
            "key_stack must be balanced across VM runs"
        );
        debug_assert_eq!(
            self.svc.state.anc_save.len(),
            0,
            "anc_save must be balanced across VM runs"
        );
        debug_assert_eq!(
            self.svc.state.anc_pool.len(),
            0,
            "anc_pool must be cleared after VM runs"
        );
        debug_assert_eq!(
            self.svc.state.anc_query_save.len(),
            0,
            "anc_query_save must be balanced across VM runs"
        );
        if !run.anc_count_queries.is_empty() {
            self.svc.state.init_anc_counts_from_base(
                run.anc_count_queries,
                run.step.base_ancestors,
                run.step.base_anc_counts,
                run.step.extra_ancestors,
            )?;
        } else if !self.svc.state.anc_query_counts.is_empty() {
            self.svc.state.clear_anc_run_buffers();
        } else {
            // Query has no ancestor-count predicates and counter buffer is already empty.
        }
        let res = self.exec_ops(run, Count(0));
        if !run.anc_count_queries.is_empty() {
            self.svc.state.clear_anc_run_buffers();
        }
        match res {
            Ok(MatchFlow::Continue | MatchFlow::Stop) => Ok(()),
            Err(err) => {
                self.svc.state.clear_vm_scratch_on_err();
                Err(err)
            }
        }
    }

    /// Execute `run.prog` starting at pre-seeded `start_pc` (with registers and slots already populated).
    #[inline]
    pub(super) fn run_vm_at(
        &mut self,
        run: &mut VmRun<'_, '_, T::Node>,
        start_pc: Count,
    ) -> Result<(), WalkError> {
        self.svc.state.cont_depth = Count(0);
        if !run.anc_count_queries.is_empty() {
            self.svc.state.init_anc_counts_from_base(
                run.anc_count_queries,
                run.step.base_ancestors,
                run.step.base_anc_counts,
                run.step.extra_ancestors,
            )?;
        } else if !self.svc.state.anc_query_counts.is_empty() {
            self.svc.state.clear_anc_run_buffers();
        } else {
            // Query has no ancestor-count predicates and counter buffer is already empty.
        }
        let res = self.exec_ops(run, start_pc);
        if !run.anc_count_queries.is_empty() {
            self.svc.state.clear_anc_run_buffers();
        }
        self.svc.state.truncate_slots(0);
        match res {
            Ok(MatchFlow::Continue | MatchFlow::Stop) => Ok(()),
            Err(err) => {
                self.svc.state.clear_vm_scratch_on_err();
                Err(err)
            }
        }
    }

    /// Execute local fact-checking opcodes (`CheckFactNum`, `CheckFactBytes`, `CheckFact`).
    #[inline]
    fn exec_fact_check(&mut self, op: &VmOp) -> Result<Flag, WalkError> {
        let started = clock::stamp(self.svc);
        let ok = match op {
            VmOp::CheckFactNum {
                reg,
                prop,
                op: cmp,
                expected,
            } => {
                let val = checks::read_fact(self.svc, self.svc.state.reg(RegIdx(*reg))?, *prop)?;
                local::check_fact_num(&val, *cmp, KeyNum(*expected))
            }
            VmOp::CheckFactBytes {
                reg,
                prop,
                op: cmp,
                expected,
            } => {
                let cand = self.svc.state.reg(RegIdx(*reg))?;
                if let Cand::Node { node, .. } = cand
                    && local::is_borrowed_bytes_cmp(*prop, *cmp, expected.as_ref()) == Flag::Raised
                {
                    self.svc
                        .tree
                        .with_fact_bytes(node, *prop, |bytes| {
                            local::apply_ord(*cmp, bytes.cmp(expected.as_ref()))
                        })?
                        .unwrap_or(Flag::Lowered)
                } else {
                    let val = checks::read_fact(self.svc, cand, *prop)?;
                    local::check_fact_bytes(&val, *cmp, SourceBytes(expected.as_ref()))
                }
            }
            VmOp::CheckFact { reg, test } => {
                let cand = self.svc.state.reg(RegIdx(*reg))?;
                if let Cand::Node { node, .. } = cand
                    && local::is_borrowed_fact_test(test) == Flag::Raised
                {
                    self.svc
                        .tree
                        .with_fact_bytes(node, test.property, |bytes| {
                            local::check_fact_test_bytes(bytes, test)
                        })?
                        .unwrap_or(Flag::Lowered)
                } else {
                    let val = checks::read_fact(self.svc, cand, test.property)?;
                    local::check_fact_test(&val, test)
                }
            }
            VmOp::CheckPrefix { .. }
            | VmOp::ExcludePrefix { .. }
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
            | VmOp::CapturePattern { .. }
            | VmOp::FieldNode { .. }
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
            | VmOp::Emit => Flag::Lowered,
        };
        clock::record(self.svc, started);
        Ok(ok)
    }

    /// Emit a completed structural hit directly into the flat `HitSlab` (zero per-hit heap allocations).
    #[inline]
    fn exec_emit(&self, run: &mut VmRun<'_, '_, T::Node>) -> Result<MatchFlow, WalkError> {
        run.hits
            .push_from_pool(run.cid, &self.svc.state.slots, &self.svc.state.anc_pool)?;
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
        let cand = self.svc.state.reg(reg)?;
        let mut bound = local::make_bound_slot(slot, cand);
        if run.uses_index == Flag::Raised && bound.field_index == UNRESOLVED_FI {
            bound.field_index =
                checks::ChecksStage { svc: self.svc }.resolve_field_index(run, cand);
        }
        if !run.anc_count_queries.is_empty()
            && checks::slot_needs_anc_count(run.anc_count_queries, slot) == Flag::Raised
        {
            bound.anc_ref = checks::ChecksStage { svc: self.svc }.capture_anc_kinds(
                run.step,
                cand,
                slot,
                run.anc_count_queries,
            )?;
        }
        self.svc.state.slots.push(bound);
        Ok(Flag::Raised)
    }

    /// Check whether `reg`'s raw source bytes match (`want = Raised`) or exclude (`want = Lowered`) `prefix`.
    #[inline]
    fn exec_prefix(
        &self,
        run: &VmRun<'_, '_, T::Node>,
        reg: u8,
        prefix: &[u8],
        want: Flag,
    ) -> Result<Flag, WalkError> {
        let bytes = local::slice_of(run.step.source, self.svc.state.reg(RegIdx(reg))?.span())?;
        let matches = if bytes.0.starts_with(prefix) {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        Ok(if matches == want {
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
        pc: usize,
        op: &VmOp,
    ) -> Result<OpStep, WalkError> {
        let passed =
            match op {
                VmOp::CheckPrefix { reg, prefix } => {
                    self.exec_prefix(run, *reg, prefix, Flag::Raised)?
                }
                VmOp::ExcludePrefix { reg, prefix } => {
                    self.exec_prefix(run, *reg, prefix, Flag::Lowered)?
                }
                VmOp::CheckFactNum { .. }
                | VmOp::CheckFactBytes { .. }
                | VmOp::CheckFact { .. } => self.exec_fact_check(op)?,
                VmOp::CheckFactOr { reg, tests } => {
                    checks::ChecksStage { svc: self.svc }.check_fact_or_cold(RegIdx(*reg), tests)?
                }
                VmOp::CheckFieldIndex { reg, test } => {
                    let cand = self.svc.state.reg(RegIdx(*reg))?;
                    let field_idx = match cand {
                        Cand::Node { fi, .. } if fi == UNRESOLVED_FI => {
                            checks::ChecksStage { svc: self.svc }.resolve_field_index(run, cand)
                        }
                        Cand::Node { fi, .. } | Cand::Token { fi, .. } => fi,
                    };
                    local::apply_ord(test.operator, field_idx.0.cmp(&test.expected.0))
                }
                VmOp::CheckTag { reg, tags } => {
                    let tag = match self.svc.state.reg(RegIdx(*reg))? {
                        Cand::Node { facts, .. } => facts.tag,
                        Cand::Token { .. } => OperatorTag::Absent,
                    };
                    if matches!(tag, OperatorTag::Kind(tag_kind) if tags.contains(&tag_kind)) {
                        Flag::Raised
                    } else {
                        Flag::Lowered
                    }
                }
                VmOp::CheckOp { reg, data } => {
                    checks::ChecksStage { svc: self.svc }.check_op_cold(run, RegIdx(*reg), data)?
                }
                VmOp::CheckSource { reg, data } => checks::ChecksStage { svc: self.svc }
                    .check_source_cold(run, RegIdx(*reg), data)?,
                VmOp::CheckLine {
                    reg,
                    line_head,
                    exact,
                } => checks::ChecksStage { svc: self.svc }.check_line_cold(
                    run,
                    RegIdx(*reg),
                    *line_head,
                    *exact,
                )?,
                VmOp::CheckRegex { reg, data } => checks::ChecksStage { svc: self.svc }
                    .check_regex_cold(run, RegIdx(*reg), data)?,
                VmOp::CheckJoin { self_reg, join_idx } => checks::ChecksStage { svc: self.svc }
                    .check_join_cold(run, RegIdx(*self_reg), JoinIdx(*join_idx))?,
                VmOp::CheckTupleSet(check) => {
                    checks::ChecksStage { svc: self.svc }.check_tuple_set(run, check)?
                }
                VmOp::CaptureWhole { reg, slot } => {
                    self.exec_capture_whole(run, RegIdx(*reg), *slot)?
                }
                VmOp::CapturePattern { reg, slot, pattern } => {
                    let cand = self.svc.state.reg(RegIdx(*reg))?;
                    let flow = checks::ChecksStage { svc: self.svc }.exec_capture(
                        run,
                        Count(pc),
                        cand,
                        *slot,
                        pattern,
                    )?;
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
                | VmOp::CheckFactNum { .. }
                | VmOp::CheckFactBytes { .. }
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
                | VmOp::CapturePattern { .. } => self.exec_local_op(run, pc, op)?,
                VmOp::FieldNode { .. }
                | VmOp::ParentNode { .. }
                | VmOp::FieldNodeMulti(_)
                | VmOp::ParentNodeMulti(_)
                | VmOp::NearestNode(_)
                | VmOp::AncestorNode(_)
                | VmOp::SemanticEdge(_)
                | VmOp::ChildAxis(_)
                | VmOp::DescendantAxis(_)
                | VmOp::SiblingAxis(_) => {
                    axes::DispatchAxesStage { svc: self.svc }.exec_vm_axis_op(run, pc, op)?
                }
                VmOp::EndSub => {
                    let depth = self.svc.state.cont_depth.0;
                    let closes_top = depth.checked_sub(1).is_some_and(|prev| {
                        self.svc
                            .state
                            .cont_end_pc
                            .get(prev)
                            .is_some_and(|end_pc| usize::from(end_pc.0) == pc)
                    });
                    if closes_top {
                        let flow = super::session_end_sub::SessionEndSubStage { svc: self.svc }
                            .exec_end_sub(run)?;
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
                OpStep::Jump(target_pc) => pc = target_pc,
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
