//! Inline axis dispatch helpers split out of `dispatch.rs` to keep every file compact.

use super::super::constants::UNRESOLVED_FI;
use super::super::interface::MatcherServicePort;
use super::super::schema::{AncAxisQuery, AncMode, CollectKeysBase, MatchFlow, RegIdx, SubLen};
use super::super::types::{AxisEval, Cand, VmRun};
use super::{
    CollectKeysAxisSkip, FieldNodeOp, FieldNodeResolved, ImmediateParent, MatcherSessionService,
    OpStep, ParentNodeOp, local,
};
use crate::direct_match::concepts::vm_ir::schema::{
    AncScope, AxisExec, EdgeId, KindSpec, SibKeyMode,
};
use crate::direct_match::concepts::vm_ops::schema::{SibAxisData, VmOp};
use crate::direct_match::schema::BoundSlot;
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::FieldChild;
use ryo_language::{Count, Flag};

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
fn owner_slot_is_outer<Node>(slots: &[BoundSlot<Node>], base: Count, owner: Count) -> Flag {
    if slots
        .get(base.0..)
        .is_some_and(|inner| inner.iter().any(|bound| bound.slot == owner))
    {
        Flag::Lowered
    } else {
        Flag::Raised
    }
}

/// Check whether a general axis opcode should be skipped during cacheable `CollectKeys`.
#[inline]
fn collect_keys_general_skip<Node>(
    collect_keys_base: CollectKeysBase,
    slots: &[BoundSlot<Node>],
    pc: Count,
    op: &VmOp,
) -> CollectKeysAxisSkip {
    let CollectKeysBase::Active(base) = collect_keys_base else {
        return CollectKeysAxisSkip::Run;
    };
    match op {
        VmOp::FieldNodeMulti(data)
        | VmOp::ParentNodeMulti(data)
        | VmOp::NearestNode(data)
        | VmOp::AncestorNode(data) => {
            if is_collect_keys_skipped_exec(data.exec) == Flag::Raised {
                CollectKeysAxisSkip::SkipTo(Count(pc.0 + usize::from(data.sub_len)))
            } else {
                CollectKeysAxisSkip::Run
            }
        }
        VmOp::SemanticEdge(data) => {
            if is_collect_keys_skipped_exec(data.exec) == Flag::Raised {
                CollectKeysAxisSkip::SkipTo(Count(pc.0 + usize::from(data.sub_len)))
            } else {
                CollectKeysAxisSkip::Run
            }
        }
        VmOp::ChildAxis(data) => {
            if is_collect_keys_skipped_exec(data.exec) == Flag::Raised {
                CollectKeysAxisSkip::SkipTo(Count(pc.0 + usize::from(data.sub_len)))
            } else {
                CollectKeysAxisSkip::Run
            }
        }
        VmOp::DescendantAxis(data) => {
            let skip_key = match data.key_mode {
                SibKeyMode::KeyedRoot { owner, .. } | SibKeyMode::KeyedNested { owner, .. } => {
                    owner_slot_is_outer(slots, base, owner)
                }
                SibKeyMode::Unkeyed => Flag::Lowered,
            };
            if is_collect_keys_skipped_exec(data.exec) == Flag::Raised || skip_key == Flag::Raised {
                CollectKeysAxisSkip::SkipTo(Count(pc.0 + usize::from(data.sub_len)))
            } else {
                CollectKeysAxisSkip::Run
            }
        }
        VmOp::SiblingAxis(data) => {
            let skip_key = match data.key_mode {
                SibKeyMode::KeyedRoot { owner, .. } | SibKeyMode::KeyedNested { owner, .. } => {
                    owner_slot_is_outer(slots, base, owner)
                }
                SibKeyMode::Unkeyed => Flag::Lowered,
            };
            if is_collect_keys_skipped_exec(data.exec) == Flag::Raised || skip_key == Flag::Raised {
                CollectKeysAxisSkip::SkipTo(Count(pc.0 + usize::from(data.sub_len)))
            } else {
                CollectKeysAxisSkip::Run
            }
        }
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
        | VmOp::CapturePattern { .. }
        | VmOp::FieldNode { .. }
        | VmOp::ParentNode { .. }
        | VmOp::EndSub
        | VmOp::Emit => CollectKeysAxisSkip::Run,
    }
}

/// Resolve the zero-candidate outcome for `exec` without allocating an `AxisSession`.
#[inline]
const fn zero_cand_step(exec: AxisExec, cont_pc: Count) -> OpStep {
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
const fn one_cand_empty_sub_step(exec: AxisExec, cont_pc: Count) -> OpStep {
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

impl<Owner, T> MatcherSessionService<'_, Owner, T>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    /// Dispatch any axis `VmOp` (`FieldNode`, `ParentNode`, or general axis).
    #[inline]
    pub(super) fn exec_vm_axis_op(
        &mut self,
        run: &mut VmRun<'_, '_, T::Node>,
        pc: Count,
        op: &VmOp,
    ) -> Result<OpStep, WalkError> {
        match op {
            VmOp::FieldNode {
                src,
                dst,
                field,
                kinds,
                sub_len,
                exec,
                anc,
            } => self.exec_field_node_op(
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
            } => self.exec_parent_node_op(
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
            | VmOp::SiblingAxis(_) => Ok(OpStep::Return(self.exec_general_axis_op(run, pc, op)?)),
            VmOp::CaptureWhole { .. }
            | VmOp::CapturePattern { .. }
            | VmOp::CheckPrefix { .. }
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
            | VmOp::EndSub
            | VmOp::Emit => Err(WalkError::Library),
        }
    }

    /// Execute `VmOp::FieldNode` through the single canonical resolved field-axis executor.
    #[inline]
    fn exec_field_node_op(
        &mut self,
        run: &mut VmRun<'_, '_, T::Node>,
        pc: Count,
        op: FieldNodeOp,
    ) -> Result<OpStep, WalkError> {
        let cont_pc = Count(pc.0 + usize::from(op.sub_len.0));
        if matches!(self.state.collect_keys_base, CollectKeysBase::Active(_))
            && is_collect_keys_skipped_exec(op.exec) == Flag::Raised
        {
            return Ok(OpStep::Jump(cont_pc));
        }
        let owner = self.state.reg(op.src)?;
        let Cand::Node {
            node: owner_node,
            facts: owner_facts,
            ..
        } = owner
        else {
            return Ok(zero_cand_step(op.exec, cont_pc));
        };
        let resolved = self.tree.field_child(owner_node, op.field);
        match resolved {
            FieldChild::Absent => {
                return Ok(zero_cand_step(op.exec, cont_pc));
            }
            FieldChild::Single(child) => {
                let child_kind = self.tree.node_kind(child);
                if local::inline_kinds_matches(op.kinds, child_kind) == Flag::Lowered {
                    return Ok(zero_cand_step(op.exec, cont_pc));
                }
                if op.sub_len.0 == 2 {
                    debug_assert!(
                        matches!(run.prog.ops.get(pc.0 + 1), Some(VmOp::EndSub)),
                        "sub_len == 2 must close immediately with EndSub"
                    );
                    return Ok(one_cand_empty_sub_step(op.exec, cont_pc));
                }
                if op.anc == AncScope::None
                    && (op.exec == AxisExec::StreamExists
                        || (op.exec == AxisExec::StreamFirst
                            && matches!(self.state.collect_keys_base, CollectKeysBase::Inactive)))
                {
                    let child_facts = self.tree.node(child);
                    self.state.set_reg(
                        Count(usize::from(op.dst.0)),
                        Cand::Node {
                            node: child,
                            facts: child_facts,
                            fi: Count(0),
                        },
                    );
                    return Ok(OpStep::Next);
                }
            }
            FieldChild::Multiple => {}
        }
        let sess = self.begin_axis(op.dst, pc, op.sub_len, op.exec)?;
        let mut axis = AxisEval { run, sess };
        let flow = self.exec_field_node_resolved(
            &mut axis,
            FieldNodeResolved {
                owner_node,
                owner_kind: owner_facts.kind,
                field: op.field,
                resolved,
                kinds: KindSpec::Inline(op.kinds),
                anc: op.anc,
            },
        )?;
        Ok(OpStep::Return(flow))
    }

    /// Execute `VmOp::ParentNode` through the single canonical ancestor-axis executor.
    #[inline]
    fn exec_parent_node_op(
        &mut self,
        run: &mut VmRun<'_, '_, T::Node>,
        pc: Count,
        op: ParentNodeOp,
    ) -> Result<OpStep, WalkError> {
        let cont_pc = Count(pc.0 + usize::from(op.sub_len.0));
        if matches!(self.state.collect_keys_base, CollectKeysBase::Active(_))
            && is_collect_keys_skipped_exec(op.exec) == Flag::Raised
        {
            return Ok(OpStep::Jump(cont_pc));
        }
        let owner = self.state.reg(op.src)?;
        let ImmediateParent::Found(par) =
            immediate_parent_frame(owner, run.step.extra_ancestors, run.step.base_ancestors)
        else {
            return Ok(zero_cand_step(op.exec, cont_pc));
        };
        if local::inline_kinds_matches(op.kinds, par.kind) == Flag::Lowered {
            return Ok(zero_cand_step(op.exec, cont_pc));
        }
        if op.sub_len.0 == 2 {
            debug_assert!(
                matches!(run.prog.ops.get(pc.0 + 1), Some(VmOp::EndSub)),
                "sub_len == 2 must close immediately with EndSub"
            );
            return Ok(one_cand_empty_sub_step(op.exec, cont_pc));
        }
        if op.anc == AncScope::None
            && (op.exec == AxisExec::StreamExists
                || (op.exec == AxisExec::StreamFirst
                    && matches!(self.state.collect_keys_base, CollectKeysBase::Inactive)))
        {
            let par_facts = self.tree.node(par.node);
            self.state.set_reg(
                Count(usize::from(op.dst.0)),
                Cand::Node {
                    node: par.node,
                    facts: par_facts,
                    fi: UNRESOLVED_FI,
                },
            );
            return Ok(OpStep::Next);
        }
        let sess = self.begin_axis(op.dst, pc, op.sub_len, op.exec)?;
        let mut axis = AxisEval { run, sess };
        let flow = self.exec_anc_axis(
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
        Ok(OpStep::Return(flow))
    }

    /// Execute ancestor-family axis opcodes (`ParentNodeMulti`, `NearestNode`, `AncestorNode`).
    #[inline]
    fn exec_anc_axis_op(
        &mut self,
        run: &mut VmRun<'_, '_, T::Node>,
        pc: Count,
        op: &VmOp,
    ) -> Result<MatchFlow, WalkError> {
        match op {
            VmOp::ParentNodeMulti(data) => {
                let owner = self.state.reg(RegIdx(data.src))?;
                let sess =
                    self.begin_axis(RegIdx(data.dst), pc, SubLen(data.sub_len), data.exec)?;
                let mut axis = AxisEval { run, sess };
                self.exec_anc_axis(
                    &mut axis,
                    owner,
                    AncAxisQuery {
                        kinds: KindSpec::General(&data.kinds),
                        stops: &[],
                        mode: AncMode::Parent,
                        anc: data.anc,
                        memo_id: data.memo_id,
                    },
                )
            }
            VmOp::NearestNode(data) | VmOp::AncestorNode(data) => {
                let mode = if matches!(op, VmOp::NearestNode(_)) {
                    AncMode::Nearest
                } else {
                    AncMode::Ancestor
                };
                let owner = self.state.reg(RegIdx(data.src))?;
                let sess =
                    self.begin_axis(RegIdx(data.dst), pc, SubLen(data.sub_len), data.exec)?;
                let mut axis = AxisEval { run, sess };
                self.exec_anc_axis(
                    &mut axis,
                    owner,
                    AncAxisQuery {
                        kinds: KindSpec::General(&data.kinds),
                        stops: &data.stops,
                        mode,
                        anc: data.anc,
                        memo_id: data.memo_id,
                    },
                )
            }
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
            | VmOp::CapturePattern { .. }
            | VmOp::FieldNode { .. }
            | VmOp::FieldNodeMulti(_)
            | VmOp::ParentNode { .. }
            | VmOp::SemanticEdge(_)
            | VmOp::ChildAxis(_)
            | VmOp::DescendantAxis(_)
            | VmOp::SiblingAxis(_)
            | VmOp::EndSub
            | VmOp::Emit => Ok(MatchFlow::Continue),
        }
    }

    /// Execute `VmOp::SiblingAxis`.
    #[inline]
    fn exec_sibling_axis_op(
        &mut self,
        run: &mut VmRun<'_, '_, T::Node>,
        pc: Count,
        data: &SibAxisData,
    ) -> Result<MatchFlow, WalkError> {
        let owner = self.state.reg(RegIdx(data.src))?;
        let sess = self.begin_axis(RegIdx(data.dst), pc, SubLen(data.sub_len), data.exec)?;
        let mut axis = AxisEval { run, sess };
        self.exec_sibling_axis(&mut axis, owner, data)
    }

    /// Execute general multi-candidate axis opcodes.
    #[inline]
    pub(super) fn exec_general_axis_op(
        &mut self,
        run: &mut VmRun<'_, '_, T::Node>,
        pc: Count,
        op: &VmOp,
    ) -> Result<MatchFlow, WalkError> {
        if let CollectKeysAxisSkip::SkipTo(cont_pc) = collect_keys_general_skip(
            self.state.collect_keys_base,
            self.state.slots.as_slice(),
            pc,
            op,
        ) {
            return self.exec_ops(run, cont_pc);
        }
        match op {
            VmOp::FieldNodeMulti(data) => {
                let owner = self.state.reg(RegIdx(data.src))?;
                let sess =
                    self.begin_axis(RegIdx(data.dst), pc, SubLen(data.sub_len), data.exec)?;
                let mut axis = AxisEval { run, sess };
                self.exec_field_node(
                    &mut axis,
                    owner,
                    data.field,
                    KindSpec::General(&data.kinds),
                    data.anc,
                )
            }
            VmOp::ParentNodeMulti(_) | VmOp::NearestNode(_) | VmOp::AncestorNode(_) => {
                self.exec_anc_axis_op(run, pc, op)
            }
            VmOp::SemanticEdge(data) => {
                let owner = self.state.reg(RegIdx(data.src))?;
                let sess =
                    self.begin_axis(RegIdx(data.dst), pc, SubLen(data.sub_len), data.exec)?;
                let mut axis = AxisEval { run, sess };
                self.exec_semantic_edge(&mut axis, owner, data)
            }
            VmOp::ChildAxis(data) => {
                let owner = self.state.reg(RegIdx(data.src))?;
                let sess =
                    self.begin_axis(RegIdx(data.dst), pc, SubLen(data.sub_len), data.exec)?;
                let mut axis = AxisEval { run, sess };
                self.exec_child_axis(&mut axis, owner, data)
            }
            VmOp::DescendantAxis(data) => {
                let owner = self.state.reg(RegIdx(data.src))?;
                let sess =
                    self.begin_axis(RegIdx(data.dst), pc, SubLen(data.sub_len), data.exec)?;
                let mut axis = AxisEval { run, sess };
                self.exec_desc_axis(&mut axis, owner, data)
            }
            VmOp::SiblingAxis(data) => self.exec_sibling_axis_op(run, pc, data),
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
            | VmOp::CapturePattern { .. }
            | VmOp::FieldNode { .. }
            | VmOp::ParentNode { .. }
            | VmOp::EndSub
            | VmOp::Emit => Ok(MatchFlow::Continue),
        }
    }
}
