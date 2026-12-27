//! Hot opcode dispatch loop (`exec_ops`) for the flat register VM matcher.

use super::super::constants::UNRESOLVED_FI;
use super::super::interface::MatcherServicePort;
use super::super::types::{
    Cand, CollectKeysBase, JoinIdx, KeyNum, MatchFlow, NodeStep, RegIdx, SubLen, TimeStamp, VmRun,
};
use super::{MatcherSessionService, checks, local, session_end_sub};
use crate::direct_match::concepts::vm_ir::ops::VmOp;
use crate::direct_match::concepts::vm_ir::schema::{AncScope, AxisExec, InlineKinds};
use crate::direct_match::schema::internal::{AncKindsRef, SlotAncKinds};
use crate::direct_match::schema::{
    ClauseId, CompiledClause, MatcherTiming, SourceBytes, StructuralHit,
};
use instrumentation::Instruments as _;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::OperatorTag;
use ryo_language::{Count, FieldCode, Flag};

mod axes;

/// Dispatch transition returned by inline opcode helpers back to `exec_ops`.
enum OpStep {
    /// Advance program counter by one instruction.
    Next,
    /// Jump directly to target program counter `pc`.
    Jump(usize),
    /// Return immediately from `exec_ops` with `MatchFlow`.
    Return(MatchFlow),
}

/// Bundled inline `VmOp::FieldNode` fields for `exec_field_node_fast`.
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

/// Bundled inline `VmOp::ParentNode` fields for `exec_parent_node_fast`.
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

/// Clear all per-invocation VM scratch stacks after an abnormal error exit.
#[cold]
#[inline(never)]
fn clear_vm_scratch_on_err<Owner, T>(session_svc: &mut MatcherSessionService<'_, Owner, T>)
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    session_svc.state.slots.clear();
    session_svc.state.cont_depth = Count(0);
    session_svc.state.snap_slots.clear();
    session_svc.state.snap_ends.clear();
    session_svc.state.key_stack.clear();
    session_svc.state.collect_keys_base = CollectKeysBase::Inactive;
    session_svc.state.anc_save.clear();
    session_svc.state.anc_pool.clear();
}

/// Reset per-invocation VM state and execute `clause.vm` against `root_cand`.
#[inline]
pub(super) fn run_vm<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    step: &mut NodeStep<'_, T::Node>,
    cid: ClauseId,
    root_cand: Cand<T::Node>,
    clause: &CompiledClause,
    hits: &mut Vec<StructuralHit<T::Node>>,
) -> Result<(), WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    session_svc.state.set_reg(Count(0), root_cand);
    if !session_svc.state.slots.is_empty() {
        session_svc.state.slots.clear();
    }
    session_svc.state.cont_depth = Count(0);
    debug_assert_eq!(
        session_svc.state.snap_slots.len(),
        0,
        "snap_slots must be balanced across VM runs"
    );
    debug_assert_eq!(
        session_svc.state.snap_ends.len(),
        0,
        "snap_ends must be balanced across VM runs"
    );
    debug_assert_eq!(
        session_svc.state.key_stack.len(),
        0,
        "key_stack must be balanced across VM runs"
    );
    debug_assert_eq!(
        session_svc.state.anc_save.len(),
        0,
        "anc_save must be balanced across VM runs"
    );
    debug_assert_eq!(
        session_svc.state.anc_pool.len(),
        0,
        "anc_pool must be cleared after VM runs"
    );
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
    let res = exec_ops(session_svc, &mut run, Count(0));
    if !clause.anc_count_slots.is_empty() && !session_svc.state.anc_pool.is_empty() {
        session_svc.state.anc_pool.clear();
    }
    match res {
        Ok(MatchFlow::Continue | MatchFlow::Stop) => Ok(()),
        Err(err) => {
            clear_vm_scratch_on_err(session_svc);
            Err(err)
        }
    }
}

/// Static ZST clock adapter eliminating per-opcode timing branches from `exec_ops`.
pub(super) trait LocalOpClock {
    /// Capture a start timestamp before executing a local or axis opcode.
    fn stamp<Owner, T>(
        session_svc: &MatcherSessionService<'_, Owner, T>,
        step: &NodeStep<'_, T::Node>,
    ) -> TimeStamp
    where
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort;

    /// Accumulate elapsed local-predicate nanoseconds after executing a local fact check.
    fn record<Owner, T>(
        session_svc: &MatcherSessionService<'_, Owner, T>,
        started: TimeStamp,
        step: &mut NodeStep<'_, T::Node>,
    ) where
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort;

    /// Accumulate elapsed child-axis nanoseconds.
    fn record_child<Owner, T>(
        session_svc: &MatcherSessionService<'_, Owner, T>,
        started: TimeStamp,
        step: &mut NodeStep<'_, T::Node>,
    ) where
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort;

    /// Accumulate elapsed ancestor-axis nanoseconds.
    fn record_anc<Owner, T>(
        session_svc: &MatcherSessionService<'_, Owner, T>,
        started: TimeStamp,
        step: &mut NodeStep<'_, T::Node>,
    ) where
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort;

    /// Accumulate elapsed descendant-axis nanoseconds.
    fn record_desc<Owner, T>(
        session_svc: &MatcherSessionService<'_, Owner, T>,
        started: TimeStamp,
        step: &mut NodeStep<'_, T::Node>,
    ) where
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort;

    /// Accumulate elapsed unkeyed sibling-axis nanoseconds.
    fn record_sib<Owner, T>(
        session_svc: &MatcherSessionService<'_, Owner, T>,
        started: TimeStamp,
        step: &mut NodeStep<'_, T::Node>,
    ) where
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort;

    /// Accumulate elapsed keyed sibling-axis nanoseconds.
    fn record_keyed_sib<Owner, T>(
        session_svc: &MatcherSessionService<'_, Owner, T>,
        started: TimeStamp,
        step: &mut NodeStep<'_, T::Node>,
    ) where
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort;
}

/// Zero-overhead clock adapter used during quiet (non-profiled) matching.
struct QuietLocalClock;

impl LocalOpClock for QuietLocalClock {
    #[inline]
    fn stamp<Owner, T>(
        _: &MatcherSessionService<'_, Owner, T>,
        _: &NodeStep<'_, T::Node>,
    ) -> TimeStamp
    where
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort,
    {
        TimeStamp::Unobserved
    }

    #[inline]
    fn record<Owner, T>(
        _: &MatcherSessionService<'_, Owner, T>,
        _: TimeStamp,
        _: &mut NodeStep<'_, T::Node>,
    ) where
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort,
    {
    }

    #[inline]
    fn record_child<Owner, T>(
        _: &MatcherSessionService<'_, Owner, T>,
        _: TimeStamp,
        _: &mut NodeStep<'_, T::Node>,
    ) where
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort,
    {
    }

    #[inline]
    fn record_anc<Owner, T>(
        _: &MatcherSessionService<'_, Owner, T>,
        _: TimeStamp,
        _: &mut NodeStep<'_, T::Node>,
    ) where
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort,
    {
    }

    #[inline]
    fn record_desc<Owner, T>(
        _: &MatcherSessionService<'_, Owner, T>,
        _: TimeStamp,
        _: &mut NodeStep<'_, T::Node>,
    ) where
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort,
    {
    }

    #[inline]
    fn record_sib<Owner, T>(
        _: &MatcherSessionService<'_, Owner, T>,
        _: TimeStamp,
        _: &mut NodeStep<'_, T::Node>,
    ) where
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort,
    {
    }

    #[inline]
    fn record_keyed_sib<Owner, T>(
        _: &MatcherSessionService<'_, Owner, T>,
        _: TimeStamp,
        _: &mut NodeStep<'_, T::Node>,
    ) where
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort,
    {
    }
}

/// Active nanosecond clock adapter used during profiled matching.
struct ProfiledLocalClock;

impl LocalOpClock for ProfiledLocalClock {
    #[inline]
    fn stamp<Owner, T>(
        session_svc: &MatcherSessionService<'_, Owner, T>,
        step: &NodeStep<'_, T::Node>,
    ) -> TimeStamp
    where
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort,
    {
        session_svc.stamp(step)
    }

    #[inline]
    fn record<Owner, T>(
        session_svc: &MatcherSessionService<'_, Owner, T>,
        started: TimeStamp,
        step: &mut NodeStep<'_, T::Node>,
    ) where
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort,
    {
        checks::record_local_ns(session_svc, started, step);
    }

    #[inline]
    fn record_child<Owner, T>(
        session_svc: &MatcherSessionService<'_, Owner, T>,
        started: TimeStamp,
        step: &mut NodeStep<'_, T::Node>,
    ) where
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort,
    {
        if let (TimeStamp::Recorded(start), MatcherTiming::Active(tm)) = (started, &mut step.timing)
        {
            tm.child_ns += session_svc.instruments.now_ns().saturating_sub(start.0);
        }
    }

    #[inline]
    fn record_anc<Owner, T>(
        session_svc: &MatcherSessionService<'_, Owner, T>,
        started: TimeStamp,
        step: &mut NodeStep<'_, T::Node>,
    ) where
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort,
    {
        if let (TimeStamp::Recorded(start), MatcherTiming::Active(tm)) = (started, &mut step.timing)
        {
            tm.anc_ns += session_svc.instruments.now_ns().saturating_sub(start.0);
        }
    }

    #[inline]
    fn record_desc<Owner, T>(
        session_svc: &MatcherSessionService<'_, Owner, T>,
        started: TimeStamp,
        step: &mut NodeStep<'_, T::Node>,
    ) where
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort,
    {
        if let (TimeStamp::Recorded(start), MatcherTiming::Active(tm)) = (started, &mut step.timing)
        {
            tm.desc_ns += session_svc.instruments.now_ns().saturating_sub(start.0);
        }
    }

    #[inline]
    fn record_sib<Owner, T>(
        session_svc: &MatcherSessionService<'_, Owner, T>,
        started: TimeStamp,
        step: &mut NodeStep<'_, T::Node>,
    ) where
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort,
    {
        if let (TimeStamp::Recorded(start), MatcherTiming::Active(tm)) = (started, &mut step.timing)
        {
            tm.sib_ns += session_svc.instruments.now_ns().saturating_sub(start.0);
        }
    }

    #[inline]
    fn record_keyed_sib<Owner, T>(
        session_svc: &MatcherSessionService<'_, Owner, T>,
        started: TimeStamp,
        step: &mut NodeStep<'_, T::Node>,
    ) where
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort,
    {
        if let (TimeStamp::Recorded(start), MatcherTiming::Active(tm)) = (started, &mut step.timing)
        {
            tm.keyed_sib_ns += session_svc.instruments.now_ns().saturating_sub(start.0);
        }
    }
}

/// Execute local fact-checking opcodes (`CheckFactNum`, `CheckFactBytes`, `CheckFact`).
#[inline]
fn exec_fact_check<C, Owner, T>(
    session_svc: &MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    op: &VmOp,
) -> Result<Flag, WalkError>
where
    C: LocalOpClock,
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let started = C::stamp(session_svc, run.step);
    let ok = match op {
        VmOp::CheckFactNum {
            reg,
            prop,
            op: cmp,
            expected,
        } => {
            let val = checks::read_fact(session_svc, session_svc.state.reg(RegIdx(*reg))?, *prop)?;
            local::check_fact_num(&val, *cmp, KeyNum(*expected))
        }
        VmOp::CheckFactBytes {
            reg,
            prop,
            op: cmp,
            expected,
        } => {
            let cand = session_svc.state.reg(RegIdx(*reg))?;
            if let Cand::Node { node, .. } = cand
                && local::is_borrowed_text_fact(*prop) == Flag::Raised
            {
                session_svc
                    .tree
                    .with_fact_bytes(node, *prop, |bytes| {
                        local::apply_ord(*cmp, bytes.cmp(expected.as_ref()))
                    })?
                    .unwrap_or(Flag::Lowered)
            } else {
                let val = checks::read_fact(session_svc, cand, *prop)?;
                local::check_fact_bytes(&val, *cmp, SourceBytes(expected.as_ref()))
            }
        }
        VmOp::CheckFact { reg, test } => {
            let cand = session_svc.state.reg(RegIdx(*reg))?;
            if let Cand::Node { node, .. } = cand
                && local::is_borrowed_text_fact(test.property) == Flag::Raised
            {
                session_svc
                    .tree
                    .with_fact_bytes(node, test.property, |bytes| {
                        local::check_fact_test_bytes(bytes, test)
                    })?
                    .unwrap_or(Flag::Lowered)
            } else {
                let val = checks::read_fact(session_svc, cand, test.property)?;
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
    C::record(session_svc, started, run.step);
    Ok(ok)
}

/// Emit a completed structural hit from the current slot bindings and ancestor pool.
#[inline]
fn exec_emit<Owner, T>(
    session_svc: &MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
) -> MatchFlow
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let anc_kinds = if session_svc.state.anc_pool.is_empty() {
        Vec::new()
    } else {
        session_svc
            .state
            .slots
            .iter()
            .filter_map(|bound| match bound.anc_ref {
                AncKindsRef::Pool(idx) => usize::try_from(idx)
                    .ok()
                    .and_then(|pos| session_svc.state.anc_pool.get(pos))
                    .map(|kinds| SlotAncKinds {
                        slot: bound.slot,
                        kinds: kinds.clone(),
                    }),
                AncKindsRef::None => None,
            })
            .collect()
    };
    run.hits.push(StructuralHit {
        clause: run.cid,
        bindings: session_svc.state.slots.clone(),
        anc_kinds,
    });
    MatchFlow::Continue
}

/// Execute local non-axis predicate and capture opcodes inline.
#[inline]
fn exec_local_op<C, Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    pc: usize,
    op: &VmOp,
) -> Result<OpStep, WalkError>
where
    C: LocalOpClock,
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let passed = match op {
        VmOp::CheckPrefix { reg, prefix } => {
            let bytes =
                local::slice_of(run.step.source, session_svc.state.reg(RegIdx(*reg))?.span())?;
            if bytes.0.starts_with(prefix.as_ref()) {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
        VmOp::ExcludePrefix { reg, prefix } => {
            let bytes =
                local::slice_of(run.step.source, session_svc.state.reg(RegIdx(*reg))?.span())?;
            if bytes.0.starts_with(prefix.as_ref()) {
                Flag::Lowered
            } else {
                Flag::Raised
            }
        }
        VmOp::CheckFactNum { .. } | VmOp::CheckFactBytes { .. } | VmOp::CheckFact { .. } => {
            exec_fact_check::<C, _, _>(session_svc, run, op)?
        }
        VmOp::CheckFactOr { reg, tests } => {
            checks::check_fact_or_cold(session_svc, run, RegIdx(*reg), tests)?
        }
        VmOp::CheckFieldIndex { reg, test } => {
            let cand = session_svc.state.reg(RegIdx(*reg))?;
            let field_idx = match cand {
                Cand::Node { fi, .. } if fi == UNRESOLVED_FI => {
                    checks::resolve_field_index(session_svc, run, cand)
                }
                Cand::Node { fi, .. } | Cand::Token { fi, .. } => fi,
            };
            local::apply_ord(test.operator, field_idx.0.cmp(&test.expected.0))
        }
        VmOp::CheckTag { reg, tags } => {
            let tag = match session_svc.state.reg(RegIdx(*reg))? {
                Cand::Node { facts, .. } => facts.tag,
                Cand::Token { .. } => OperatorTag::Absent,
            };
            if matches!(tag, OperatorTag::Kind(tag_kind) if tags.contains(&tag_kind)) {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
        VmOp::CheckOp { reg, data } => checks::check_op_cold(session_svc, run, RegIdx(*reg), data)?,
        VmOp::CheckSource { reg, data } => {
            checks::check_source_cold(session_svc, run, RegIdx(*reg), data)?
        }
        VmOp::CheckLine {
            reg,
            line_head,
            exact,
        } => checks::check_line_cold(session_svc, run, RegIdx(*reg), *line_head, *exact)?,
        VmOp::CheckRegex { reg, data } => {
            checks::check_regex_cold(session_svc, run, RegIdx(*reg), data)?
        }
        VmOp::CheckJoin { self_reg, join_idx } => {
            checks::check_join_cold(session_svc, run, RegIdx(*self_reg), JoinIdx(*join_idx))?
        }
        VmOp::CheckTupleSet(check) => checks::check_tuple_set(session_svc, run, check)?,
        VmOp::CaptureWhole { reg, slot } => {
            let cand = session_svc.state.reg(RegIdx(*reg))?;
            let mut bound = local::make_bound_slot(*slot, cand);
            if run.uses_index == Flag::Raised && bound.field_index == UNRESOLVED_FI {
                bound.field_index = checks::resolve_field_index(session_svc, run, cand);
            }
            if !run.anc_count_slots.is_empty() && run.anc_count_slots.contains(slot) {
                bound.anc_ref = checks::capture_anc_kinds(session_svc, run.step, cand);
            }
            session_svc.state.slots.push(bound);
            Flag::Raised
        }
        VmOp::CapturePattern { reg, slot, pattern } => {
            let cand = session_svc.state.reg(RegIdx(*reg))?;
            let flow = checks::exec_capture(session_svc, run, Count(pc), cand, *slot, pattern)?;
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

/// Execute flat register VM opcodes starting at `start_pc` under static clock adapter `C`.
fn exec_ops_with<C, Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    start_pc: Count,
) -> Result<MatchFlow, WalkError>
where
    C: LocalOpClock,
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let mut pc = start_pc.0;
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
            | VmOp::CapturePattern { .. } => exec_local_op::<C, _, _>(session_svc, run, pc, op)?,
            VmOp::FieldNode {
                src,
                dst,
                field,
                kinds,
                sub_len,
                exec,
                anc,
            } => axes::exec_field_node::<C, _, _>(
                session_svc,
                run,
                pc,
                FieldNodeOp {
                    src: RegIdx(*src),
                    dst: RegIdx(*dst),
                    field: *field,
                    kinds: *kinds,
                    sub_len: SubLen(*sub_len),
                    exec: *exec,
                    anc: *anc,
                },
            )?,
            VmOp::ParentNode {
                src,
                dst,
                kinds,
                sub_len,
                exec,
                anc,
            } => axes::exec_parent_node::<C, _, _>(
                session_svc,
                run,
                pc,
                ParentNodeOp {
                    src: RegIdx(*src),
                    dst: RegIdx(*dst),
                    kinds: *kinds,
                    sub_len: SubLen(*sub_len),
                    exec: *exec,
                    anc: *anc,
                },
            )?,
            VmOp::FieldNodeMulti(_)
            | VmOp::ParentNodeMulti(_)
            | VmOp::NearestNode(_)
            | VmOp::AncestorNode(_)
            | VmOp::SemanticEdge(_)
            | VmOp::ChildAxis(_)
            | VmOp::DescendantAxis(_)
            | VmOp::SiblingAxis(_) => OpStep::Return(axes::exec_general_axis::<C, _, _>(
                session_svc,
                run,
                pc,
                op,
            )?),
            VmOp::EndSub => {
                let depth = session_svc.state.cont_depth.0;
                if let Some(prev) = depth.checked_sub(1)
                    && session_svc
                        .state
                        .cont_end_pc
                        .get(prev)
                        .is_some_and(|end_pc| usize::from(end_pc.0) == pc)
                {
                    OpStep::Return(session_end_sub::exec_end_sub(session_svc, run)?)
                } else {
                    OpStep::Next
                }
            }
            VmOp::Emit => OpStep::Return(exec_emit(session_svc, run)),
        };
        match step {
            OpStep::Next => pc += 1,
            OpStep::Jump(target_pc) => pc = target_pc,
            OpStep::Return(flow) => return Ok(flow),
        }
    }
    Ok(MatchFlow::Continue)
}

/// Execute flat register VM opcodes starting at `start_pc`.
#[inline]
pub(super) fn exec_ops<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    start_pc: Count,
) -> Result<MatchFlow, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    if local::timing_is_active(&run.step.timing) == Flag::Raised {
        exec_ops_with::<ProfiledLocalClock, _, _>(session_svc, run, start_pc)
    } else {
        exec_ops_with::<QuietLocalClock, _, _>(session_svc, run, start_pc)
    }
}
