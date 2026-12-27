//! Inline axis dispatch helpers split out of `dispatch.rs` to keep every file compact.

use super::super::super::constants::UNRESOLVED_FI;
use super::super::super::interface::MatcherServicePort;
use super::super::super::types::{
    AncAxisQuery, AncMode, AxisEval, Cand, CollectKeysBase, MatchFlow, RegIdx, SubLen, VmRun,
};
use super::super::{MatcherSessionService, axes, local};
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

/// Borrowed execution stage for `dispatch/axes.rs`.
pub(super) struct DispatchAxesStage<'m, S> {
    /// Borrowed matcher session service.
    pub(super) svc: &'m mut S,
}

impl<Owner, T> DispatchAxesStage<'_, MatcherSessionService<'_, Owner, T>>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    /// Dispatch any axis `VmOp` (`FieldNode`, `ParentNode`, or general axis) under static clock `C`.
    #[inline]
    pub(super) fn exec_vm_axis_op<C>(
        &mut self,
        run: &mut VmRun<'_, '_, T::Node>,
        pc: usize,
        op: &VmOp,
    ) -> Result<OpStep, WalkError>
    where
        C: LocalOpClock,
    {
        match op {
            VmOp::FieldNode {
                src,
                dst,
                field,
                kinds,
                sub_len,
                exec,
                anc,
            } => self.exec_field_node_op::<C>(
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
            ),
            VmOp::ParentNode {
                src,
                dst,
                kinds,
                sub_len,
                exec,
                anc,
            } => self.exec_parent_node_op::<C>(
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
            ),
            VmOp::FieldNodeMulti(_)
            | VmOp::ParentNodeMulti(_)
            | VmOp::NearestNode(_)
            | VmOp::AncestorNode(_)
            | VmOp::SemanticEdge(_)
            | VmOp::ChildAxis(_)
            | VmOp::DescendantAxis(_)
            | VmOp::SiblingAxis(_) => {
                Ok(OpStep::Return(self.exec_general_axis_op::<C>(run, pc, op)?))
            }
            VmOp::CaptureWhole { .. }
            | VmOp::CapturePattern { .. }
            | VmOp::CheckPrefix { .. }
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
            | VmOp::EndSub
            | VmOp::Emit => Err(WalkError::Library),
        }
    }

    /// Execute `VmOp::FieldNode` through the single canonical resolved field-axis executor.
    #[inline]
    fn exec_field_node_op<C>(
        &mut self,
        run: &mut VmRun<'_, '_, T::Node>,
        pc: usize,
        op: FieldNodeOp,
    ) -> Result<OpStep, WalkError>
    where
        C: LocalOpClock,
    {
        let started = C::stamp(self.svc, run.step);
        let cont_pc = pc + usize::from(op.sub_len.0);
        if matches!(self.svc.state.collect_keys_base, CollectKeysBase::Active(_))
            && is_collect_keys_skipped_exec(op.exec) == Flag::Raised
        {
            return Ok(OpStep::Jump(cont_pc));
        }
        let owner = self.svc.state.reg(op.src)?;
        let Cand::Node {
            node: owner_node,
            facts: owner_facts,
            ..
        } = owner
        else {
            C::record_child(self.svc, started, run.step);
            return Ok(zero_cand_step(op.exec, cont_pc));
        };
        let resolved = self.svc.tree.field_child(owner_node, op.field);
        match resolved {
            FieldChild::Absent => {
                C::record_child(self.svc, started, run.step);
                return Ok(zero_cand_step(op.exec, cont_pc));
            }
            FieldChild::Single(child) => {
                let child_kind = self.svc.tree.node_kind(child);
                if local::inline_kinds_matches(op.kinds, child_kind) == Flag::Lowered {
                    C::record_child(self.svc, started, run.step);
                    return Ok(zero_cand_step(op.exec, cont_pc));
                }
                if op.sub_len.0 == 2 {
                    debug_assert!(
                        matches!(run.prog.ops.get(pc + 1), Some(VmOp::EndSub)),
                        "sub_len == 2 must close immediately with EndSub"
                    );
                    C::record_child(self.svc, started, run.step);
                    return Ok(one_cand_empty_sub_step(op.exec, cont_pc));
                }
                if op.anc == AncScope::None
                    && (op.exec == AxisExec::StreamExists
                        || (op.exec == AxisExec::StreamFirst
                            && matches!(
                                self.svc.state.collect_keys_base,
                                CollectKeysBase::Inactive
                            )))
                {
                    let child_facts = self.svc.tree.node(child);
                    self.svc.state.set_reg(
                        Count(usize::from(op.dst.0)),
                        Cand::Node {
                            node: child,
                            facts: child_facts,
                            fi: Count(0),
                        },
                    );
                    C::record_child(self.svc, started, run.step);
                    return Ok(OpStep::Next);
                }
            }
            FieldChild::Multiple => {}
        }
        let sess = super::super::session::SessionStage { svc: self.svc }.begin_axis(
            op.dst,
            Count(pc),
            op.sub_len,
            op.exec,
        );
        let mut axis = AxisEval { run, sess };
        let flow = axes::AxesStage { svc: self.svc }.exec_field_node_resolved(
            &mut axis,
            axes::FieldNodeResolved {
                owner_node,
                owner_kind: owner_facts.kind,
                field: op.field,
                resolved,
                kinds: KindSpec::Inline(op.kinds),
                anc: op.anc,
            },
        )?;
        C::record_child(self.svc, started, axis.run.step);
        Ok(OpStep::Return(flow))
    }

    /// Execute `VmOp::ParentNode` through the single canonical ancestor-axis executor.
    #[inline]
    pub(super) fn exec_parent_node_op<C>(
        &mut self,
        run: &mut VmRun<'_, '_, T::Node>,
        pc: usize,
        op: ParentNodeOp,
    ) -> Result<OpStep, WalkError>
    where
        C: LocalOpClock,
    {
        let started = C::stamp(self.svc, run.step);
        let cont_pc = pc + usize::from(op.sub_len.0);
        if matches!(self.svc.state.collect_keys_base, CollectKeysBase::Active(_))
            && is_collect_keys_skipped_exec(op.exec) == Flag::Raised
        {
            return Ok(OpStep::Jump(cont_pc));
        }
        let owner = self.svc.state.reg(op.src)?;
        let ImmediateParent::Found(par) =
            immediate_parent_frame(owner, run.step.extra_ancestors, run.step.base_ancestors)
        else {
            C::record_anc(self.svc, started, run.step);
            return Ok(zero_cand_step(op.exec, cont_pc));
        };
        if local::inline_kinds_matches(op.kinds, par.kind) == Flag::Lowered {
            C::record_anc(self.svc, started, run.step);
            return Ok(zero_cand_step(op.exec, cont_pc));
        }
        if op.sub_len.0 == 2 {
            debug_assert!(
                matches!(run.prog.ops.get(pc + 1), Some(VmOp::EndSub)),
                "sub_len == 2 must close immediately with EndSub"
            );
            C::record_anc(self.svc, started, run.step);
            return Ok(one_cand_empty_sub_step(op.exec, cont_pc));
        }
        if op.anc == AncScope::None
            && (op.exec == AxisExec::StreamExists
                || (op.exec == AxisExec::StreamFirst
                    && matches!(self.svc.state.collect_keys_base, CollectKeysBase::Inactive)))
        {
            let par_facts = self.svc.tree.node(par.node);
            self.svc.state.set_reg(
                Count(usize::from(op.dst.0)),
                Cand::Node {
                    node: par.node,
                    facts: par_facts,
                    fi: UNRESOLVED_FI,
                },
            );
            C::record_anc(self.svc, started, run.step);
            return Ok(OpStep::Next);
        }
        let sess = super::super::session::SessionStage { svc: self.svc }.begin_axis(
            op.dst,
            Count(pc),
            op.sub_len,
            op.exec,
        );
        let mut axis = AxisEval { run, sess };
        let flow = super::super::axes_ancestors::AxesAncestorsStage { svc: self.svc }
            .exec_anc_axis(
                &mut axis,
                owner,
                AncAxisQuery {
                    kinds: KindSpec::Inline(op.kinds),
                    stops: &[],
                    mode: AncMode::Parent,
                    anc: op.anc,
                    memo_id: EdgeId(0),
                },
            )?;
        C::record_anc(self.svc, started, axis.run.step);
        Ok(OpStep::Return(flow))
    }

    /// Execute ancestor-family axis opcodes (`ParentNodeMulti`, `NearestNode`, `AncestorNode`).
    #[inline]
    fn exec_anc_axis_op<C>(
        &mut self,
        run: &mut VmRun<'_, '_, T::Node>,
        pc: usize,
        op: &VmOp,
    ) -> Result<MatchFlow, WalkError>
    where
        C: LocalOpClock,
    {
        let started = C::stamp(self.svc, run.step);
        let flow = match op {
            VmOp::ParentNodeMulti(data) => {
                let owner = self.svc.state.reg(RegIdx(data.src))?;
                let sess = super::super::session::SessionStage { svc: self.svc }.begin_axis(
                    RegIdx(data.dst),
                    Count(pc),
                    SubLen(data.sub_len),
                    data.exec,
                );
                let mut axis = AxisEval { run, sess };
                let res = super::super::axes_ancestors::AxesAncestorsStage { svc: self.svc }
                    .exec_anc_axis(
                        &mut axis,
                        owner,
                        AncAxisQuery {
                            kinds: KindSpec::General(&data.kinds),
                            stops: &[],
                            mode: AncMode::Parent,
                            anc: data.anc,
                            memo_id: data.memo_id,
                        },
                    )?;
                C::record_anc(self.svc, started, axis.run.step);
                return Ok(res);
            }
            VmOp::NearestNode(data) | VmOp::AncestorNode(data) => {
                let mode = if matches!(op, VmOp::NearestNode(_)) {
                    AncMode::Nearest
                } else {
                    AncMode::Ancestor
                };
                let owner = self.svc.state.reg(RegIdx(data.src))?;
                let sess = super::super::session::SessionStage { svc: self.svc }.begin_axis(
                    RegIdx(data.dst),
                    Count(pc),
                    SubLen(data.sub_len),
                    data.exec,
                );
                let mut axis = AxisEval { run, sess };
                let res = super::super::axes_ancestors::AxesAncestorsStage { svc: self.svc }
                    .exec_anc_axis(
                        &mut axis,
                        owner,
                        AncAxisQuery {
                            kinds: KindSpec::General(&data.kinds),
                            stops: &data.stops,
                            mode,
                            anc: data.anc,
                            memo_id: data.memo_id,
                        },
                    )?;
                C::record_anc(self.svc, started, axis.run.step);
                return Ok(res);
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
        C::record_anc(self.svc, started, run.step);
        Ok(flow)
    }

    /// Execute `VmOp::SiblingAxis` with keyed vs unkeyed timing attribution.
    #[inline]
    fn exec_sibling_axis_op<C>(
        &mut self,
        run: &mut VmRun<'_, '_, T::Node>,
        pc: usize,
        data: &crate::direct_match::concepts::vm_ir::ops::SibAxisData,
    ) -> Result<MatchFlow, WalkError>
    where
        C: LocalOpClock,
    {
        let started = C::stamp(self.svc, run.step);
        let owner = self.svc.state.reg(RegIdx(data.src))?;
        let sess = super::super::session::SessionStage { svc: self.svc }.begin_axis(
            RegIdx(data.dst),
            Count(pc),
            SubLen(data.sub_len),
            data.exec,
        );
        let mut axis = AxisEval { run, sess };
        let flow = super::super::sibling::SiblingStage { svc: self.svc }
            .exec_sibling_axis(&mut axis, owner, data)?;
        if matches!(
            data.nav,
            Navigation::After | Navigation::Before | Navigation::Field(_) | Navigation::Child
        ) && !matches!(data.key_mode, SibKeyMode::Unkeyed)
        {
            C::record_keyed_sib(self.svc, started, axis.run.step);
        } else {
            C::record_sib(self.svc, started, axis.run.step);
        }
        Ok(flow)
    }

    /// Execute general multi-candidate axis opcodes and attribute axis timing.
    #[inline]
    pub(super) fn exec_general_axis_op<C>(
        &mut self,
        run: &mut VmRun<'_, '_, T::Node>,
        pc: usize,
        op: &VmOp,
    ) -> Result<MatchFlow, WalkError>
    where
        C: LocalOpClock,
    {
        if let CollectKeysAxisSkip::SkipTo(cont_pc) = collect_keys_general_skip(
            self.svc.state.collect_keys_base,
            &self.svc.state.slots,
            pc,
            op,
        ) {
            return super::super::dispatch::DispatchStage { svc: self.svc }.exec_ops(run, cont_pc);
        }
        match op {
            VmOp::FieldNodeMulti(data) => {
                let started = C::stamp(self.svc, run.step);
                let owner = self.svc.state.reg(RegIdx(data.src))?;
                let sess = super::super::session::SessionStage { svc: self.svc }.begin_axis(
                    RegIdx(data.dst),
                    Count(pc),
                    SubLen(data.sub_len),
                    data.exec,
                );
                let mut axis = AxisEval { run, sess };
                let flow = axes::AxesStage { svc: self.svc }.exec_field_node(
                    &mut axis,
                    owner,
                    data.field,
                    KindSpec::General(&data.kinds),
                    data.anc,
                )?;
                C::record_child(self.svc, started, axis.run.step);
                Ok(flow)
            }
            VmOp::ParentNodeMulti(_) | VmOp::NearestNode(_) | VmOp::AncestorNode(_) => {
                self.exec_anc_axis_op::<C>(run, pc, op)
            }
            VmOp::SemanticEdge(data) => {
                let started = C::stamp(self.svc, run.step);
                let owner = self.svc.state.reg(RegIdx(data.src))?;
                let sess = super::super::session::SessionStage { svc: self.svc }.begin_axis(
                    RegIdx(data.dst),
                    Count(pc),
                    SubLen(data.sub_len),
                    data.exec,
                );
                let mut axis = AxisEval { run, sess };
                let flow =
                    axes::AxesStage { svc: self.svc }.exec_semantic_edge(&mut axis, owner, data)?;
                C::record_child(self.svc, started, axis.run.step);
                Ok(flow)
            }
            VmOp::ChildAxis(data) => {
                let started = C::stamp(self.svc, run.step);
                let owner = self.svc.state.reg(RegIdx(data.src))?;
                let sess = super::super::session::SessionStage { svc: self.svc }.begin_axis(
                    RegIdx(data.dst),
                    Count(pc),
                    SubLen(data.sub_len),
                    data.exec,
                );
                let mut axis = AxisEval { run, sess };
                let flow = super::super::axes_child::AxesChildStage { svc: self.svc }
                    .exec_child_axis(&mut axis, owner, data)?;
                C::record_child(self.svc, started, axis.run.step);
                Ok(flow)
            }
            VmOp::DescendantAxis(data) => {
                let started = C::stamp(self.svc, run.step);
                let owner = self.svc.state.reg(RegIdx(data.src))?;
                let sess = super::super::session::SessionStage { svc: self.svc }.begin_axis(
                    RegIdx(data.dst),
                    Count(pc),
                    SubLen(data.sub_len),
                    data.exec,
                );
                let mut axis = AxisEval { run, sess };
                let flow = super::super::descendant::DescendantStage { svc: self.svc }
                    .exec_desc_axis(&mut axis, owner, data)?;
                C::record_desc(self.svc, started, axis.run.step);
                Ok(flow)
            }
            VmOp::SiblingAxis(data) => self.exec_sibling_axis_op::<C>(run, pc, data),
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
}
