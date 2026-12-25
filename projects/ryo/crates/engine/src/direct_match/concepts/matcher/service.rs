//! Zero-alloc flat register bytecode matcher session and hot opcode dispatch loop.

mod axes;
mod checks;
mod descendant;
mod keyed;
mod local;
mod session;
mod sibling;

use super::interface::{MatcherServicePort, MatcherSessionServicePort};
use super::types::{Cand, MatcherState, NodeStep, RootTokenCache};
use crate::direct_match::schema::{
    AncScope, AxisExec, ClauseId, CompiledClause, InlineKinds, SibKeyMode, StructuralHit, VmOp,
    VmProgram,
};
use crate::direct_walk::schema::AncestorFrame;
use axes::AncMode;
use checks::{
    UNRESOLVED_FI, check_fact_or_cold, check_join_cold, check_line_cold, check_op_cold,
    check_regex_cold, check_source_cold, exec_capture, record_local_ns, resolve_field_index,
};
use instrumentation::Instruments;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{
    FieldChild, NodeFacts, OperatorTag, SyntaxToken,
};
use ryo_language::{Count, FieldCode, Flag};
use ryo_plan::pattern_plan::types::Navigation;
use session::{AxisSession, exec_end_sub};

pub(super) struct MatcherService<I> {
    instruments: I,
}

impl<I: Instruments> MatcherService<I> {
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> MatcherServicePort for MatcherService<I> {
    type Session<'a, T: SyntaxTreeServicePort + 'a>
        = MatcherSession<'a, T, I>
    where
        Self: 'a;

    fn open<'a, T: SyntaxTreeServicePort + 'a>(&'a self, tree: &'a T) -> Self::Session<'a, T> {
        MatcherSession {
            tree,
            instruments: &self.instruments,
            state: MatcherState::default(),
        }
    }
}

pub(super) struct MatcherSession<'a, T: SyntaxTreeServicePort, I: Instruments> {
    tree: &'a T,
    instruments: &'a I,
    state: MatcherState<T::Node>,
}

impl<T: SyntaxTreeServicePort, I: Instruments> MatcherSessionServicePort<T::Node>
    for MatcherSession<'_, T, I>
{
    fn begin_node(&mut self, node: T::Node, cache: RootTokenCache) {
        self.state.root_node = Some(node);
        self.state.root_tokens_valid = Flag::Lowered;
        self.state.cache_root_tokens = cache;
    }

    fn match_root(
        &mut self,
        step: &mut NodeStep<'_, T::Node>,
        cid: ClauseId,
        node: T::Node,
        facts: NodeFacts,
        clause: &CompiledClause,
        hits: &mut Vec<StructuralHit<T::Node>>,
    ) -> Result<(), WalkError> {
        let root_cand = Cand::Node {
            node,
            facts,
            fi: UNRESOLVED_FI,
        };
        run_vm(
            self.tree,
            self.instruments,
            &mut self.state,
            step,
            cid,
            root_cand,
            clause,
            hits,
        )
    }

    fn match_token_root(
        &mut self,
        step: &mut NodeStep<'_, T::Node>,
        cid: ClauseId,
        owner: AncestorFrame<T::Node>,
        token: SyntaxToken,
        fi: Count,
        clause: &CompiledClause,
        hits: &mut Vec<StructuralHit<T::Node>>,
    ) -> Result<(), WalkError> {
        let root_cand = Cand::Token {
            owner,
            token,
            fi,
            pos: fi,
        };
        run_vm(
            self.tree,
            self.instruments,
            &mut self.state,
            step,
            cid,
            root_cand,
            clause,
            hits,
        )
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Flow {
    Continue,
    Stop,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum AxisStep {
    More,
    Done,
    Abort,
    PropagateStop,
}

pub(super) struct VmCtx<'a, 'b, T: SyntaxTreeServicePort, I: Instruments> {
    pub(super) tree: &'a T,
    pub(super) instruments: &'a I,
    pub(super) state: &'a mut MatcherState<T::Node>,
    pub(super) step: &'a mut NodeStep<'b, T::Node>,
    pub(super) orig_base: &'b [AncestorFrame<T::Node>],
    pub(super) prog: &'a VmProgram,
    pub(super) cid: ClauseId,
    pub(super) uses_index: Flag,
    pub(super) hits: &'a mut Vec<StructuralHit<T::Node>>,
}

#[inline]
fn run_vm<T: SyntaxTreeServicePort, I: Instruments>(
    tree: &T,
    instruments: &I,
    state: &mut MatcherState<T::Node>,
    step: &mut NodeStep<'_, T::Node>,
    cid: ClauseId,
    root_cand: Cand<T::Node>,
    clause: &CompiledClause,
    hits: &mut Vec<StructuralHit<T::Node>>,
) -> Result<(), WalkError> {
    state.regs.clear();
    state.regs.push(root_cand);
    state.slots.clear();
    state.cont_depth = 0;
    state.snap_slots.clear();
    state.snap_ends.clear();
    state.key_stack.clear();
    state.anc_save.clear();
    let orig_base = step.base_ancestors;
    let mut ctx = VmCtx {
        tree,
        instruments,
        state,
        step,
        orig_base,
        prog: &clause.vm,
        cid,
        uses_index: clause.uses_index,
        hits,
    };
    let _ = exec_ops(&mut ctx, 0)?;
    Ok(())
}

pub(super) fn exec_ops<T: SyntaxTreeServicePort, I: Instruments>(
    ctx: &mut VmCtx<'_, '_, T, I>,
    mut pc: usize,
) -> Result<Flow, WalkError> {
    while let Some(op) = ctx.prog.ops.get(pc) {
        match op {
            VmOp::CheckPrefix { reg, prefix } => {
                let b = local::slice_of(ctx.step.source, ctx.state.regs[usize::from(*reg)].span())?;
                if !b.starts_with(prefix.as_ref()) {
                    return Ok(Flow::Continue);
                }
            }
            VmOp::ExcludePrefix { reg, prefix } => {
                let b = local::slice_of(ctx.step.source, ctx.state.regs[usize::from(*reg)].span())?;
                if b.starts_with(prefix.as_ref()) {
                    return Ok(Flow::Continue);
                }
            }
            VmOp::CheckFactNum {
                reg,
                prop,
                op,
                expected,
            } => {
                let t0 = ctx.step.timing.is_some().then(|| ctx.instruments.now_ns());
                let val = local::read_fact(ctx.tree, ctx.state.regs[usize::from(*reg)], *prop)?;
                let ok = local::check_fact_num(val, *op, *expected);
                record_local_ns(t0, ctx.instruments, ctx.step);
                if !ok {
                    return Ok(Flow::Continue);
                }
            }
            VmOp::CheckFactBytes {
                reg,
                prop,
                op,
                expected,
            } => {
                let t0 = ctx.step.timing.is_some().then(|| ctx.instruments.now_ns());
                let val = local::read_fact(ctx.tree, ctx.state.regs[usize::from(*reg)], *prop)?;
                let ok = local::check_fact_bytes(val, *op, expected.as_ref());
                record_local_ns(t0, ctx.instruments, ctx.step);
                if !ok {
                    return Ok(Flow::Continue);
                }
            }
            VmOp::CheckFact { reg, test } => {
                let t0 = ctx.step.timing.is_some().then(|| ctx.instruments.now_ns());
                let val =
                    local::read_fact(ctx.tree, ctx.state.regs[usize::from(*reg)], test.property)?;
                let ok = local::check_fact_test(val, test);
                record_local_ns(t0, ctx.instruments, ctx.step);
                if !ok {
                    return Ok(Flow::Continue);
                }
            }
            VmOp::CheckFactOr { reg, tests } => {
                if !check_fact_or_cold(ctx, *reg, tests)? {
                    return Ok(Flow::Continue);
                }
            }
            VmOp::CheckFieldIndex { reg, test } => {
                let cand = ctx.state.regs[usize::from(*reg)];
                let fi = match cand {
                    Cand::Node { fi, .. } if fi == UNRESOLVED_FI => resolve_field_index(ctx, cand),
                    Cand::Node { fi, .. } | Cand::Token { fi, .. } => fi,
                };
                if !local::apply_ord(test.operator, fi.0.cmp(&test.expected.0)) {
                    return Ok(Flow::Continue);
                }
            }
            VmOp::CheckTag { reg, tags } => {
                let tag = match ctx.state.regs[usize::from(*reg)] {
                    Cand::Node { facts, .. } => facts.tag,
                    Cand::Token { .. } => OperatorTag::Absent,
                };
                if !matches!(tag, OperatorTag::Kind(tk) if tags.contains(&tk)) {
                    return Ok(Flow::Continue);
                }
            }
            VmOp::CheckOp { reg, data } => {
                if !check_op_cold(ctx, *reg, data)? {
                    return Ok(Flow::Continue);
                }
            }
            VmOp::CheckSource { reg, data } => {
                if !check_source_cold(ctx, *reg, data)? {
                    return Ok(Flow::Continue);
                }
            }
            VmOp::CheckLine {
                reg,
                line_head,
                exact,
            } => {
                if !check_line_cold(ctx, *reg, *line_head, *exact)? {
                    return Ok(Flow::Continue);
                }
            }
            VmOp::CheckRegex { reg, data } => {
                if !check_regex_cold(ctx, *reg, data)? {
                    return Ok(Flow::Continue);
                }
            }
            VmOp::CheckJoin { self_reg, join_idx } => {
                if !check_join_cold(ctx, *self_reg, *join_idx)? {
                    return Ok(Flow::Continue);
                }
            }
            VmOp::CaptureWhole { reg, slot } => {
                let cand = ctx.state.regs[usize::from(*reg)];
                let mut bound = local::make_bound_slot(*slot, cand);
                if ctx.uses_index == Flag::Raised && bound.field_index == UNRESOLVED_FI {
                    bound.field_index = resolve_field_index(ctx, cand);
                }
                ctx.state.slots.push(bound);
            }
            VmOp::CapturePattern { reg, slot, pattern } => {
                let cand = ctx.state.regs[usize::from(*reg)];
                return exec_capture(ctx, pc, cand, *slot, pattern);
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
                let owner = ctx.state.regs[usize::from(*src)];
                if *anc == AncScope::None
                    && ctx.step.timing.is_none()
                    && let Cand::Node { node: on, .. } = owner
                {
                    match ctx.tree.field_child(on, *field) {
                        FieldChild::Absent => {
                            if *exec == AxisExec::ProbeAbsent {
                                pc += usize::from(*sub_len);
                                continue;
                            }
                            return Ok(Flow::Continue);
                        }
                        FieldChild::Single(ch) => {
                            let cf = ctx.tree.node(ch);
                            if matches!(
                                *exec,
                                AxisExec::ProbeExists
                                    | AxisExec::StreamExists
                                    | AxisExec::StreamFirst
                            ) {
                                if !kinds.matches(cf.kind) {
                                    return Ok(Flow::Continue);
                                }
                                ctx.state.set_reg(
                                    usize::from(*dst),
                                    Cand::Node {
                                        node: ch,
                                        facts: cf,
                                        fi: Count(0),
                                    },
                                );
                                pc += 1;
                                continue;
                            }
                        }
                        FieldChild::Multiple => {}
                    }
                }
                return exec_field_node_slow(
                    ctx, pc, owner, *dst, *field, *kinds, *sub_len, *exec, *anc,
                );
            }
            VmOp::FieldNodeMulti(d) => {
                let t0 = ctx.step.timing.is_some().then(|| ctx.instruments.now_ns());
                let owner = ctx.state.regs[usize::from(d.src)];
                let sess = AxisSession::begin(d.dst, pc, d.sub_len, d.exec, ctx.state);
                let flow = axes::exec_field_node(ctx, owner, d.field, &d.kinds, d.anc, sess)?;
                if let (Some(s), Some(tm)) = (t0, ctx.step.timing.as_deref_mut()) {
                    tm.child_ns += ctx.instruments.now_ns().saturating_sub(s);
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
                let owner = ctx.state.regs[usize::from(*src)];
                if *anc == AncScope::None
                    && ctx.step.timing.is_none()
                    && matches!(owner, Cand::Node { .. })
                    && matches!(
                        *exec,
                        AxisExec::ProbeExists | AxisExec::StreamExists | AxisExec::StreamFirst
                    )
                {
                    let Some(p) = ctx
                        .step
                        .extra_ancestors
                        .last()
                        .or_else(|| ctx.step.base_ancestors.last())
                        .copied()
                    else {
                        return Ok(Flow::Continue);
                    };
                    if !kinds.matches(p.facts.kind) {
                        return Ok(Flow::Continue);
                    }
                    ctx.state.set_reg(
                        usize::from(*dst),
                        Cand::Node {
                            node: p.node,
                            facts: p.facts,
                            fi: UNRESOLVED_FI,
                        },
                    );
                    pc += 1;
                    continue;
                }
                return exec_parent_node_slow(ctx, pc, owner, *dst, *kinds, *sub_len, *exec, *anc);
            }
            VmOp::ParentNodeMulti(d) => {
                let t0 = ctx.step.timing.is_some().then(|| ctx.instruments.now_ns());
                let owner = ctx.state.regs[usize::from(d.src)];
                let sess = AxisSession::begin(d.dst, pc, d.sub_len, d.exec, ctx.state);
                let flow =
                    axes::exec_anc_axis(ctx, owner, &d.kinds, &[], AncMode::Parent, d.anc, sess)?;
                if let (Some(s), Some(tm)) = (t0, ctx.step.timing.as_deref_mut()) {
                    tm.anc_ns += ctx.instruments.now_ns().saturating_sub(s);
                }
                return Ok(flow);
            }
            VmOp::NearestNode(d) => {
                let t0 = ctx.step.timing.is_some().then(|| ctx.instruments.now_ns());
                let owner = ctx.state.regs[usize::from(d.src)];
                let sess = AxisSession::begin(d.dst, pc, d.sub_len, d.exec, ctx.state);
                let flow = axes::exec_anc_axis(
                    ctx,
                    owner,
                    &d.kinds,
                    &d.stops,
                    AncMode::Nearest,
                    d.anc,
                    sess,
                )?;
                if let (Some(s), Some(tm)) = (t0, ctx.step.timing.as_deref_mut()) {
                    tm.anc_ns += ctx.instruments.now_ns().saturating_sub(s);
                }
                return Ok(flow);
            }
            VmOp::AncestorNode(d) => {
                let t0 = ctx.step.timing.is_some().then(|| ctx.instruments.now_ns());
                let owner = ctx.state.regs[usize::from(d.src)];
                let sess = AxisSession::begin(d.dst, pc, d.sub_len, d.exec, ctx.state);
                let flow = axes::exec_anc_axis(
                    ctx,
                    owner,
                    &d.kinds,
                    &d.stops,
                    AncMode::Ancestor,
                    d.anc,
                    sess,
                )?;
                if let (Some(s), Some(tm)) = (t0, ctx.step.timing.as_deref_mut()) {
                    tm.anc_ns += ctx.instruments.now_ns().saturating_sub(s);
                }
                return Ok(flow);
            }
            VmOp::ChildAxis(d) => {
                let t0 = ctx.step.timing.is_some().then(|| ctx.instruments.now_ns());
                let owner = ctx.state.regs[usize::from(d.src)];
                let sess = AxisSession::begin(d.dst, pc, d.sub_len, d.exec, ctx.state);
                let flow = axes::exec_child_axis(ctx, owner, d, sess)?;
                if let (Some(s), Some(tm)) = (t0, ctx.step.timing.as_deref_mut()) {
                    tm.child_ns += ctx.instruments.now_ns().saturating_sub(s);
                }
                return Ok(flow);
            }
            VmOp::DescendantAxis(d) => {
                let t0 = ctx.step.timing.is_some().then(|| ctx.instruments.now_ns());
                let owner = ctx.state.regs[usize::from(d.src)];
                let sess = AxisSession::begin(d.dst, pc, d.sub_len, d.exec, ctx.state);
                let flow = descendant::exec_desc_axis(ctx, owner, d, sess)?;
                if let (Some(s), Some(tm)) = (t0, ctx.step.timing.as_deref_mut()) {
                    tm.desc_ns += ctx.instruments.now_ns().saturating_sub(s);
                }
                return Ok(flow);
            }
            VmOp::SiblingAxis(d) => {
                let t0 = ctx.step.timing.is_some().then(|| ctx.instruments.now_ns());
                let owner = ctx.state.regs[usize::from(d.src)];
                let sess = AxisSession::begin(d.dst, pc, d.sub_len, d.exec, ctx.state);
                let flow = sibling::exec_sibling_axis(ctx, owner, d, sess)?;
                if let (Some(s), Some(tm)) = (t0, ctx.step.timing.as_deref_mut()) {
                    let dt = ctx.instruments.now_ns().saturating_sub(s);
                    if matches!(d.nav, Navigation::After | Navigation::Before)
                        && !matches!(d.key_mode, SibKeyMode::Unkeyed)
                    {
                        tm.keyed_sib_ns += dt;
                    } else {
                        tm.sib_ns += dt;
                    }
                }
                return Ok(flow);
            }
            VmOp::EndSub => {
                let depth = ctx.state.cont_depth;
                if depth > 0 && usize::from(ctx.state.cont_end_pc[depth - 1]) == pc {
                    return exec_end_sub(ctx);
                }
            }
            VmOp::Emit => {
                ctx.hits.push(StructuralHit {
                    clause: ctx.cid,
                    bindings: ctx.state.slots.clone(),
                });
                return Ok(Flow::Continue);
            }
        }
        pc += 1;
    }
    Ok(Flow::Continue)
}

#[cold]
#[inline(never)]
fn exec_field_node_slow<T: SyntaxTreeServicePort, I: Instruments>(
    ctx: &mut VmCtx<'_, '_, T, I>,
    pc: usize,
    owner: Cand<T::Node>,
    dst: u8,
    field: FieldCode,
    kinds: InlineKinds,
    sub_len: u16,
    exec: AxisExec,
    anc: AncScope,
) -> Result<Flow, WalkError> {
    let t0 = ctx.step.timing.is_some().then(|| ctx.instruments.now_ns());
    let sess = AxisSession::begin(dst, pc, sub_len, exec, ctx.state);
    let flow = axes::exec_field_node(ctx, owner, field, kinds, anc, sess)?;
    if let (Some(s), Some(tm)) = (t0, ctx.step.timing.as_deref_mut()) {
        tm.child_ns += ctx.instruments.now_ns().saturating_sub(s);
    }
    Ok(flow)
}

#[cold]
#[inline(never)]
fn exec_parent_node_slow<T: SyntaxTreeServicePort, I: Instruments>(
    ctx: &mut VmCtx<'_, '_, T, I>,
    pc: usize,
    owner: Cand<T::Node>,
    dst: u8,
    kinds: InlineKinds,
    sub_len: u16,
    exec: AxisExec,
    anc: AncScope,
) -> Result<Flow, WalkError> {
    let t0 = ctx.step.timing.is_some().then(|| ctx.instruments.now_ns());
    let sess = AxisSession::begin(dst, pc, sub_len, exec, ctx.state);
    let flow = axes::exec_anc_axis(ctx, owner, kinds, &[], AncMode::Parent, anc, sess)?;
    if let (Some(s), Some(tm)) = (t0, ctx.step.timing.as_deref_mut()) {
        tm.anc_ns += ctx.instruments.now_ns().saturating_sub(s);
    }
    Ok(flow)
}
