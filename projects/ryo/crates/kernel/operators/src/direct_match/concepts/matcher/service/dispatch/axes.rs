//! Inline axis dispatch helpers split out of `dispatch.rs` to keep every file compact.

use super::super::super::interface::MatcherServicePort;
use super::super::super::types::{
    AncAxisQuery, AncMode, MatchFlow, NodeStep, RegIdx, SubLen, TimeStamp, VmRun,
};
use super::super::{
    MatcherSessionService, axes, axes_ancestors, axes_child, descendant, session, sibling,
};
use super::{FieldNodeOp, OpStep, ParentNodeOp};
use crate::direct_match::concepts::vm_ir::ops::VmOp;
use crate::direct_match::concepts::vm_ir::schema::{EdgeId, KindSpec, SibKeyMode};
use crate::direct_match::schema::MatcherTiming;
use instrumentation::Instruments as _;
use ryo_language::Count;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_plan::pattern_plan::types::Navigation;

/// Accumulate elapsed child-axis nanoseconds when timing is active.
#[inline]
fn add_child_ns<Owner, T>(
    session_svc: &MatcherSessionService<'_, Owner, T>,
    started: TimeStamp,
    step: &mut NodeStep<'_, T::Node>,
) where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    if let (TimeStamp::Recorded(start), MatcherTiming::Active(tm)) = (started, &mut step.timing) {
        tm.child_ns += session_svc.instruments.now_ns().saturating_sub(start.0);
    }
}

/// Accumulate elapsed ancestor-axis nanoseconds when timing is active.
#[inline]
fn add_anc_ns<Owner, T>(
    session_svc: &MatcherSessionService<'_, Owner, T>,
    started: TimeStamp,
    step: &mut NodeStep<'_, T::Node>,
) where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    if let (TimeStamp::Recorded(start), MatcherTiming::Active(tm)) = (started, &mut step.timing) {
        tm.anc_ns += session_svc.instruments.now_ns().saturating_sub(start.0);
    }
}

/// Execute `VmOp::FieldNode` through the single canonical resolved field-axis executor.
#[inline]
pub(super) fn exec_field_node<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    pc: usize,
    op: FieldNodeOp,
) -> Result<OpStep, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let started = session_svc.stamp(run.step);
    let owner = session_svc.state.reg(op.src)?;
    let sess = session::begin_axis(session_svc, op.dst, Count(pc), op.sub_len, op.exec);
    let flow = axes::exec_field_node(
        session_svc,
        run,
        owner,
        op.field,
        KindSpec::Inline(op.kinds),
        op.anc,
        sess,
    )?;
    add_child_ns(session_svc, started, run.step);
    Ok(OpStep::Return(flow))
}

/// Execute `VmOp::ParentNode` through the single canonical ancestor-axis executor.
#[inline]
pub(super) fn exec_parent_node<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    pc: usize,
    op: ParentNodeOp,
) -> Result<OpStep, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let started = session_svc.stamp(run.step);
    let owner = session_svc.state.reg(op.src)?;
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
    add_anc_ns(session_svc, started, run.step);
    Ok(OpStep::Return(flow))
}

/// Execute ancestor-family axis opcodes (`ParentNodeMulti`, `NearestNode`, `AncestorNode`).
#[inline]
fn exec_anc_axis_op<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    pc: usize,
    op: &VmOp,
) -> Result<MatchFlow, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let started = session_svc.stamp(run.step);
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
    add_anc_ns(session_svc, started, run.step);
    Ok(flow)
}

/// Execute `VmOp::SiblingAxis` with keyed vs unkeyed timing attribution.
#[inline]
fn exec_sibling_axis_op<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    pc: usize,
    data: &crate::direct_match::concepts::vm_ir::ops::SibAxisData,
) -> Result<MatchFlow, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let started = session_svc.stamp(run.step);
    let owner = session_svc.state.reg(RegIdx(data.src))?;
    let sess = session::begin_axis(
        session_svc,
        RegIdx(data.dst),
        Count(pc),
        SubLen(data.sub_len),
        data.exec,
    );
    let flow = sibling::exec_sibling_axis(session_svc, run, owner, data, sess)?;
    if let (TimeStamp::Recorded(start), MatcherTiming::Active(tm)) = (started, &mut run.step.timing)
    {
        let elapsed = session_svc.instruments.now_ns().saturating_sub(start.0);
        if matches!(
            data.nav,
            Navigation::After | Navigation::Before | Navigation::Field(_) | Navigation::Child
        ) && !matches!(data.key_mode, SibKeyMode::Unkeyed)
        {
            tm.keyed_sib_ns += elapsed;
        } else {
            tm.sib_ns += elapsed;
        }
    }
    Ok(flow)
}

/// Execute general multi-candidate axis opcodes and attribute axis timing.
#[inline]
pub(super) fn exec_general_axis<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    pc: usize,
    op: &VmOp,
) -> Result<MatchFlow, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    match op {
        VmOp::FieldNodeMulti(data) => {
            let started = session_svc.stamp(run.step);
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
            add_child_ns(session_svc, started, run.step);
            Ok(flow)
        }
        VmOp::ParentNodeMulti(_) | VmOp::NearestNode(_) | VmOp::AncestorNode(_) => {
            exec_anc_axis_op(session_svc, run, pc, op)
        }
        VmOp::SemanticEdge(data) => {
            let started = session_svc.stamp(run.step);
            let owner = session_svc.state.reg(RegIdx(data.src))?;
            let sess = session::begin_axis(
                session_svc,
                RegIdx(data.dst),
                Count(pc),
                SubLen(data.sub_len),
                data.exec,
            );
            let flow = axes::exec_semantic_edge(session_svc, run, owner, data, sess)?;
            add_child_ns(session_svc, started, run.step);
            Ok(flow)
        }
        VmOp::ChildAxis(data) => {
            let started = session_svc.stamp(run.step);
            let owner = session_svc.state.reg(RegIdx(data.src))?;
            let sess = session::begin_axis(
                session_svc,
                RegIdx(data.dst),
                Count(pc),
                SubLen(data.sub_len),
                data.exec,
            );
            let flow = axes_child::exec_child_axis(session_svc, run, owner, data, sess)?;
            add_child_ns(session_svc, started, run.step);
            Ok(flow)
        }
        VmOp::DescendantAxis(data) => {
            let started = session_svc.stamp(run.step);
            let owner = session_svc.state.reg(RegIdx(data.src))?;
            let sess = session::begin_axis(
                session_svc,
                RegIdx(data.dst),
                Count(pc),
                SubLen(data.sub_len),
                data.exec,
            );
            let flow = descendant::exec_desc_axis(session_svc, run, owner, data, sess)?;
            if let (TimeStamp::Recorded(start), MatcherTiming::Active(tm)) =
                (started, &mut run.step.timing)
            {
                tm.desc_ns += session_svc.instruments.now_ns().saturating_sub(start.0);
            }
            Ok(flow)
        }
        VmOp::SiblingAxis(data) => exec_sibling_axis_op(session_svc, run, pc, data),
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
