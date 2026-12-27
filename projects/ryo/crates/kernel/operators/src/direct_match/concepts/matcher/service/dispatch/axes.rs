//! Inline axis dispatch helpers split out of `dispatch.rs` to keep every file compact.

use super::super::super::constants::UNRESOLVED_FI;
use super::super::super::interface::MatcherServicePort;
use super::super::super::types::{
    AncAxisQuery, AncMode, Cand, CollectKeysBase, MatchFlow, RegIdx, SubLen, VmRun,
};
use super::super::{
    MatcherSessionService, axes, axes_ancestors, axes_child, descendant, local, session, sibling,
};
use super::clock::LocalOpClock;
use super::{FieldNodeOp, OpStep, ParentNodeOp};
use crate::direct_match::concepts::vm_ir::ops::VmOp;
use crate::direct_match::concepts::vm_ir::schema::{
    AncScope, AxisExec, EdgeId, KindSpec, SibKeyMode,
};
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::FieldChild;
use ryo_language::{Count, Flag};
use ryo_plan::pattern_plan::types::Navigation;

/// Closed result of resolving the immediate parent frame of a VM candidate.
enum ImmediateParent<Node> {
    /// Candidate has no enclosing parent frame.
    Absent,
    /// Immediate enclosing ancestor frame.
    Found(AncestorFrame<Node>),
}

/// Return `Flag::Raised` if `exec` is a non-binding cardinality probe skipped during cacheable `CollectKeys`.
#[inline]
const fn is_collect_keys_skipped_exec(exec: AxisExec) -> Flag {
    if matches!(
        exec,
        AxisExec::ProbeAbsent | AxisExec::ProbeCount(_) | AxisExec::ProbeMoreThan(_)
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Return `Flag::Raised` if `owner` is an outer slot not bound inside `slots[base..]`.
#[inline]
fn owner_slot_is_outer<Node>(
    slots: &[crate::direct_match::schema::BoundSlot<Node>],
    base: Count,
    owner: Count,
) -> Flag {
    if slots
        .get(base.0..)
        .is_some_and(|inner| inner.iter().any(|bound| bound.slot == owner))
    {
        Flag::Lowered
    } else {
        Flag::Raised
    }
}

/// Skip outcome for a general axis instruction during cacheable `CollectKeys`.
enum CollectKeysAxisSkip {
    /// Execute the axis normally.
    Run,
    /// Skip this axis and resume at `cont_pc`.
    SkipTo(Count),
}

/// Check whether a general axis opcode should be skipped during cacheable `CollectKeys`.
#[inline]
fn collect_keys_general_skip<Node>(
    collect_keys_base: CollectKeysBase,
    slots: &[crate::direct_match::schema::BoundSlot<Node>],
    pc: usize,
    op: &VmOp,
) -> CollectKeysAxisSkip {
    let CollectKeysBase::Active(base) = collect_keys_base else {
        return CollectKeysAxisSkip::Run;
    };
    let (skip, sub_len) = match op {
        VmOp::FieldNodeMulti(data)
        | VmOp::ParentNodeMulti(data)
        | VmOp::NearestNode(data)
        | VmOp::AncestorNode(data) => (is_collect_keys_skipped_exec(data.exec), data.sub_len),
        VmOp::SemanticEdge(data) => (is_collect_keys_skipped_exec(data.exec), data.sub_len),
        VmOp::ChildAxis(data) => (is_collect_keys_skipped_exec(data.exec), data.sub_len),
        VmOp::DescendantAxis(data) => {
            let skip_exec = is_collect_keys_skipped_exec(data.exec);
            let skip_key = match data.key_mode {
                SibKeyMode::KeyedRoot { owner, .. } | SibKeyMode::KeyedNested { owner, .. } => {
                    owner_slot_is_outer(slots, base, owner)
                }
                SibKeyMode::Unkeyed => Flag::Lowered,
            };
            let skip = if skip_exec == Flag::Raised || skip_key == Flag::Raised {
                Flag::Raised
            } else {
                Flag::Lowered
            };
            (skip, data.sub_len)
        }
        VmOp::SiblingAxis(data) => {
            let skip_exec = is_collect_keys_skipped_exec(data.exec);
            let skip_key = match data.key_mode {
                SibKeyMode::KeyedRoot { owner, .. } | SibKeyMode::KeyedNested { owner, .. } => {
                    owner_slot_is_outer(slots, base, owner)
                }
                SibKeyMode::Unkeyed => Flag::Lowered,
            };
            let skip = if skip_exec == Flag::Raised || skip_key == Flag::Raised {
                Flag::Raised
            } else {
                Flag::Lowered
            };
            (skip, data.sub_len)
        }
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
        | VmOp::CapturePattern { .. }
        | VmOp::FieldNode { .. }
        | VmOp::ParentNode { .. }
        | VmOp::EndSub
        | VmOp::Emit => (Flag::Lowered, 0_u16),
    };
    if skip == Flag::Raised {
        CollectKeysAxisSkip::SkipTo(Count(pc + usize::from(sub_len)))
    } else {
        CollectKeysAxisSkip::Run
    }
}

/// Resolve the zero-candidate outcome for `exec` without allocating an `AxisSession`.
#[inline]
const fn zero_cand_step(exec: AxisExec, cont_pc: usize) -> OpStep {
    match exec {
        AxisExec::ProbeAbsent | AxisExec::ProbeCount(0) | AxisExec::CollectCount(0) => {
            OpStep::Jump(cont_pc)
        }
        AxisExec::ProbeExists
        | AxisExec::ProbeCount(_)
        | AxisExec::ProbeMoreThan(_)
        | AxisExec::StreamExists
        | AxisExec::StreamFirst
        | AxisExec::CollectLast
        | AxisExec::CollectCount(_)
        | AxisExec::CollectMoreThan(_) => OpStep::Return(MatchFlow::Continue),
    }
}

/// Resolve the single-candidate outcome for an empty (`[AxisOp, EndSub]`) sub-block without reading `node()`.
#[inline]
const fn one_cand_empty_sub_step(exec: AxisExec, cont_pc: usize) -> OpStep {
    match exec {
        AxisExec::ProbeExists
        | AxisExec::ProbeCount(1)
        | AxisExec::ProbeMoreThan(0)
        | AxisExec::StreamExists
        | AxisExec::StreamFirst
        | AxisExec::CollectLast
        | AxisExec::CollectCount(1)
        | AxisExec::CollectMoreThan(0) => OpStep::Jump(cont_pc),
        AxisExec::ProbeAbsent
        | AxisExec::ProbeCount(_)
        | AxisExec::ProbeMoreThan(_)
        | AxisExec::CollectCount(_)
        | AxisExec::CollectMoreThan(_) => OpStep::Return(MatchFlow::Continue),
    }
}

/// Resolve the immediate enclosing parent frame for `owner` without touching `AxisSession`.
#[inline]
fn immediate_parent_frame<Node>(
    owner: Cand<Node>,
    extra: &[AncestorFrame<Node>],
    base: &[AncestorFrame<Node>],
) -> ImmediateParent<Node>
where
    Node: Copy + PartialEq,
{
    if let Cand::Token {
        owner: owner_frame, ..
    } = owner
        && extra
            .last()
            .or_else(|| base.last())
            .is_none_or(|last| last.node != owner_frame.node)
    {
        return ImmediateParent::Found(owner_frame);
    }
    match extra.last().or_else(|| base.last()).copied() {
        Some(frame) => ImmediateParent::Found(frame),
        None => ImmediateParent::Absent,
    }
}

/// Execute `VmOp::FieldNode` through the single canonical resolved field-axis executor.
#[inline]
pub(super) fn exec_field_node<C, Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    pc: usize,
    op: FieldNodeOp,
) -> Result<OpStep, WalkError>
where
    C: LocalOpClock,
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let started = C::stamp(session_svc, run.step);
    let cont_pc = pc + usize::from(op.sub_len.0);
    if matches!(
        session_svc.state.collect_keys_base,
        CollectKeysBase::Active(_)
    ) && is_collect_keys_skipped_exec(op.exec) == Flag::Raised
    {
        return Ok(OpStep::Jump(cont_pc));
    }
    let owner = session_svc.state.reg(op.src)?;
    let Cand::Node {
        node: owner_node,
        facts: owner_facts,
        ..
    } = owner
    else {
        C::record_child(session_svc, started, run.step);
        return Ok(zero_cand_step(op.exec, cont_pc));
    };
    let resolved = session_svc.tree.field_child(owner_node, op.field);
    match resolved {
        FieldChild::Absent => {
            C::record_child(session_svc, started, run.step);
            Ok(zero_cand_step(op.exec, cont_pc))
        }
        FieldChild::Single(child) => {
            let child_kind = session_svc.tree.node_kind(child);
            if local::inline_kinds_matches(op.kinds, child_kind) == Flag::Lowered {
                C::record_child(session_svc, started, run.step);
                return Ok(zero_cand_step(op.exec, cont_pc));
            }
            if op.sub_len.0 == 2 {
                debug_assert!(
                    matches!(run.prog.ops.get(pc + 1), Some(VmOp::EndSub)),
                    "sub_len == 2 must close immediately with EndSub"
                );
                C::record_child(session_svc, started, run.step);
                return Ok(one_cand_empty_sub_step(op.exec, cont_pc));
            }
            if op.anc == AncScope::None
                && (op.exec == AxisExec::StreamExists
                    || (op.exec == AxisExec::StreamFirst
                        && matches!(
                            session_svc.state.collect_keys_base,
                            CollectKeysBase::Inactive
                        )))
            {
                let child_facts = session_svc.tree.node(child);
                session_svc.state.set_reg(
                    Count(usize::from(op.dst.0)),
                    Cand::Node {
                        node: child,
                        facts: child_facts,
                        fi: Count(0),
                    },
                );
                C::record_child(session_svc, started, run.step);
                return Ok(OpStep::Next);
            }
            let sess = session::begin_axis(session_svc, op.dst, Count(pc), op.sub_len, op.exec);
            let flow = axes::exec_field_node_resolved(
                session_svc,
                run,
                axes::FieldNodeResolved {
                    owner_node,
                    owner_kind: owner_facts.kind,
                    field: op.field,
                    resolved: FieldChild::Single(child),
                    kinds: KindSpec::Inline(op.kinds),
                    anc: op.anc,
                },
                sess,
            )?;
            C::record_child(session_svc, started, run.step);
            Ok(OpStep::Return(flow))
        }
        FieldChild::Multiple => {
            let sess = session::begin_axis(session_svc, op.dst, Count(pc), op.sub_len, op.exec);
            let flow = axes::exec_field_node_resolved(
                session_svc,
                run,
                axes::FieldNodeResolved {
                    owner_node,
                    owner_kind: owner_facts.kind,
                    field: op.field,
                    resolved: FieldChild::Multiple,
                    kinds: KindSpec::Inline(op.kinds),
                    anc: op.anc,
                },
                sess,
            )?;
            C::record_child(session_svc, started, run.step);
            Ok(OpStep::Return(flow))
        }
    }
}

/// Execute `VmOp::ParentNode` through the single canonical ancestor-axis executor.
#[inline]
pub(super) fn exec_parent_node<C, Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    pc: usize,
    op: ParentNodeOp,
) -> Result<OpStep, WalkError>
where
    C: LocalOpClock,
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let started = C::stamp(session_svc, run.step);
    let cont_pc = pc + usize::from(op.sub_len.0);
    if matches!(
        session_svc.state.collect_keys_base,
        CollectKeysBase::Active(_)
    ) && is_collect_keys_skipped_exec(op.exec) == Flag::Raised
    {
        return Ok(OpStep::Jump(cont_pc));
    }
    let owner = session_svc.state.reg(op.src)?;
    let ImmediateParent::Found(par) =
        immediate_parent_frame(owner, run.step.extra_ancestors, run.step.base_ancestors)
    else {
        C::record_anc(session_svc, started, run.step);
        return Ok(zero_cand_step(op.exec, cont_pc));
    };
    if local::inline_kinds_matches(op.kinds, par.kind) == Flag::Lowered {
        C::record_anc(session_svc, started, run.step);
        return Ok(zero_cand_step(op.exec, cont_pc));
    }
    if op.sub_len.0 == 2 {
        debug_assert!(
            matches!(run.prog.ops.get(pc + 1), Some(VmOp::EndSub)),
            "sub_len == 2 must close immediately with EndSub"
        );
        C::record_anc(session_svc, started, run.step);
        return Ok(one_cand_empty_sub_step(op.exec, cont_pc));
    }
    if op.anc == AncScope::None
        && (op.exec == AxisExec::StreamExists
            || (op.exec == AxisExec::StreamFirst
                && matches!(
                    session_svc.state.collect_keys_base,
                    CollectKeysBase::Inactive
                )))
    {
        let par_facts = session_svc.tree.node(par.node);
        session_svc.state.set_reg(
            Count(usize::from(op.dst.0)),
            Cand::Node {
                node: par.node,
                facts: par_facts,
                fi: UNRESOLVED_FI,
            },
        );
        C::record_anc(session_svc, started, run.step);
        return Ok(OpStep::Next);
    }
    let sess = session::begin_axis(session_svc, op.dst, Count(pc), op.sub_len, op.exec);
    let flow = axes_ancestors::exec_anc_axis(
        session_svc,
        run,
        owner,
        AncAxisQuery {
            kinds: KindSpec::Inline(op.kinds),
            stops: &[],
            mode: AncMode::Parent,
            anc: op.anc,
            memo_id: EdgeId(0),
        },
        sess,
    )?;
    C::record_anc(session_svc, started, run.step);
    Ok(OpStep::Return(flow))
}

/// Execute ancestor-family axis opcodes (`ParentNodeMulti`, `NearestNode`, `AncestorNode`).
#[inline]
fn exec_anc_axis_op<C, Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    pc: usize,
    op: &VmOp,
) -> Result<MatchFlow, WalkError>
where
    C: LocalOpClock,
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let started = C::stamp(session_svc, run.step);
    let flow = match op {
        VmOp::ParentNodeMulti(data) => {
            let owner = session_svc.state.reg(RegIdx(data.src))?;
            let sess = session::begin_axis(
                session_svc,
                RegIdx(data.dst),
                Count(pc),
                SubLen(data.sub_len),
                data.exec,
            );
            axes_ancestors::exec_anc_axis(
                session_svc,
                run,
                owner,
                AncAxisQuery {
                    kinds: KindSpec::General(&data.kinds),
                    stops: &[],
                    mode: AncMode::Parent,
                    anc: data.anc,
                    memo_id: data.memo_id,
                },
                sess,
            )?
        }
        VmOp::NearestNode(data) | VmOp::AncestorNode(data) => {
            let mode = if matches!(op, VmOp::NearestNode(_)) {
                AncMode::Nearest
            } else {
                AncMode::Ancestor
            };
            let owner = session_svc.state.reg(RegIdx(data.src))?;
            let sess = session::begin_axis(
                session_svc,
                RegIdx(data.dst),
                Count(pc),
                SubLen(data.sub_len),
                data.exec,
            );
            axes_ancestors::exec_anc_axis(
                session_svc,
                run,
                owner,
                AncAxisQuery {
                    kinds: KindSpec::General(&data.kinds),
                    stops: &data.stops,
                    mode,
                    anc: data.anc,
                    memo_id: data.memo_id,
                },
                sess,
            )?
        }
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
        | VmOp::CapturePattern { .. }
        | VmOp::FieldNode { .. }
        | VmOp::FieldNodeMulti(_)
        | VmOp::ParentNode { .. }
        | VmOp::SemanticEdge(_)
        | VmOp::ChildAxis(_)
        | VmOp::DescendantAxis(_)
        | VmOp::SiblingAxis(_)
        | VmOp::EndSub
        | VmOp::Emit => MatchFlow::Continue,
    };
    C::record_anc(session_svc, started, run.step);
    Ok(flow)
}

/// Execute `VmOp::SiblingAxis` with keyed vs unkeyed timing attribution.
#[inline]
fn exec_sibling_axis_op<C, Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    pc: usize,
    data: &crate::direct_match::concepts::vm_ir::ops::SibAxisData,
) -> Result<MatchFlow, WalkError>
where
    C: LocalOpClock,
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let started = C::stamp(session_svc, run.step);
    let owner = session_svc.state.reg(RegIdx(data.src))?;
    let sess = session::begin_axis(
        session_svc,
        RegIdx(data.dst),
        Count(pc),
        SubLen(data.sub_len),
        data.exec,
    );
    let flow = sibling::exec_sibling_axis(session_svc, run, owner, data, sess)?;
    if matches!(
        data.nav,
        Navigation::After | Navigation::Before | Navigation::Field(_) | Navigation::Child
    ) && !matches!(data.key_mode, SibKeyMode::Unkeyed)
    {
        C::record_keyed_sib(session_svc, started, run.step);
    } else {
        C::record_sib(session_svc, started, run.step);
    }
    Ok(flow)
}

/// Execute general multi-candidate axis opcodes and attribute axis timing.
#[inline]
pub(super) fn exec_general_axis<C, Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    pc: usize,
    op: &VmOp,
) -> Result<MatchFlow, WalkError>
where
    C: LocalOpClock,
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    if let CollectKeysAxisSkip::SkipTo(cont_pc) = collect_keys_general_skip(
        session_svc.state.collect_keys_base,
        &session_svc.state.slots,
        pc,
        op,
    ) {
        return super::exec_ops(session_svc, run, cont_pc);
    }
    match op {
        VmOp::FieldNodeMulti(data) => {
            let started = C::stamp(session_svc, run.step);
            let owner = session_svc.state.reg(RegIdx(data.src))?;
            let sess = session::begin_axis(
                session_svc,
                RegIdx(data.dst),
                Count(pc),
                SubLen(data.sub_len),
                data.exec,
            );
            let flow = axes::exec_field_node(
                session_svc,
                run,
                owner,
                data.field,
                KindSpec::General(&data.kinds),
                data.anc,
                sess,
            )?;
            C::record_child(session_svc, started, run.step);
            Ok(flow)
        }
        VmOp::ParentNodeMulti(_) | VmOp::NearestNode(_) | VmOp::AncestorNode(_) => {
            exec_anc_axis_op::<C, _, _>(session_svc, run, pc, op)
        }
        VmOp::SemanticEdge(data) => {
            let started = C::stamp(session_svc, run.step);
            let owner = session_svc.state.reg(RegIdx(data.src))?;
            let sess = session::begin_axis(
                session_svc,
                RegIdx(data.dst),
                Count(pc),
                SubLen(data.sub_len),
                data.exec,
            );
            let flow = axes::exec_semantic_edge(session_svc, run, owner, data, sess)?;
            C::record_child(session_svc, started, run.step);
            Ok(flow)
        }
        VmOp::ChildAxis(data) => {
            let started = C::stamp(session_svc, run.step);
            let owner = session_svc.state.reg(RegIdx(data.src))?;
            let sess = session::begin_axis(
                session_svc,
                RegIdx(data.dst),
                Count(pc),
                SubLen(data.sub_len),
                data.exec,
            );
            let flow = axes_child::exec_child_axis(session_svc, run, owner, data, sess)?;
            C::record_child(session_svc, started, run.step);
            Ok(flow)
        }
        VmOp::DescendantAxis(data) => {
            let started = C::stamp(session_svc, run.step);
            let owner = session_svc.state.reg(RegIdx(data.src))?;
            let sess = session::begin_axis(
                session_svc,
                RegIdx(data.dst),
                Count(pc),
                SubLen(data.sub_len),
                data.exec,
            );
            let flow = descendant::exec_desc_axis(session_svc, run, owner, data, sess)?;
            C::record_desc(session_svc, started, run.step);
            Ok(flow)
        }
        VmOp::SiblingAxis(data) => exec_sibling_axis_op::<C, _, _>(session_svc, run, pc, data),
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
        | VmOp::CapturePattern { .. }
        | VmOp::FieldNode { .. }
        | VmOp::ParentNode { .. }
        | VmOp::EndSub
        | VmOp::Emit => Ok(MatchFlow::Continue),
    }
}
