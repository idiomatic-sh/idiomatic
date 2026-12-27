//! General child/field/token/`through` axis navigation (`exec_child_axis`).

use super::super::interface::MatcherServicePort;
use super::super::types::{
    AncDelta, AxisSession, AxisStep, CachedDirectItem, Cand, MatchFlow, VmRun,
};
use super::{MatcherSessionService, axes, local, session, sibling};
use crate::direct_match::concepts::vm_ir::ops::{
    ChildAxisData, CompiledChildThrough, CompiledWrapperBranch,
};
use crate::direct_match::concepts::vm_ir::schema::{
    AncScope, FieldScope, KindFilter, OpSpellingFilter, SibPosFilter,
};
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{
    FieldChild, NodeFacts, NodeOperator, TokenSelection,
};
use ryo_language::{Count, FieldCode, Flag};
use ryo_plan::pattern_plan::types::{MatchElement, WrapperField};

/// Borrowed `through` traversal context shared across recursive wrapper steps.
#[derive(Clone, Copy)]
struct ThroughCtx<'a> {
    /// Allowed target node kind filter.
    kinds: &'a KindFilter,
    /// Compiled wrapper-unwrapping strategy.
    through: &'a CompiledChildThrough,
    /// Whether ancestors must be pushed while unwrapping wrappers.
    anc: AncScope,
    /// Field ordinal assigned to the top-level child entry.
    field_idx: Count,
}

/// Bundled child node handle and cached facts passed through `through` recursion.
#[derive(Clone, Copy)]
struct ChildNodeItem<Node> {
    /// AST node handle.
    node: Node,
    /// Cached node facts.
    facts: NodeFacts,
}

/// Test whether `actual` satisfies an optional field restriction `scope`.
#[inline]
const fn field_allows(scope: FieldScope, actual: FieldCode) -> Flag {
    match scope {
        FieldScope::Any => Flag::Raised,
        FieldScope::Field(want) => {
            if actual.0 == want.0 {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
    }
}

/// Test whether `node` satisfies a single `through` wrapper branch predicate.
fn wrapper_branch_matches<Owner, T>(
    session_svc: &MatcherSessionService<'_, Owner, T>,
    run: &VmRun<'_, '_, T::Node>,
    node: T::Node,
    facts: NodeFacts,
    branch: &CompiledWrapperBranch,
) -> Result<Flag, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    if !branch.tags.is_empty()
        && !matches!(
            session_svc.tree.operator(node),
            NodeOperator::Present { kind, .. } if branch.tags.contains(&kind)
        )
    {
        return Ok(Flag::Lowered);
    }
    if !matches!(branch.op_spellings, OpSpellingFilter::Any)
        || !branch.exclude_op_spellings.is_empty()
    {
        if matches!(branch.op_spellings, OpSpellingFilter::Impossible) {
            return Ok(Flag::Lowered);
        }
        let NodeOperator::Present { span, .. } = session_svc.tree.operator(node) else {
            return Ok(Flag::Lowered);
        };
        let op_bytes = local::slice_of(run.step.source, span)?;
        if let OpSpellingFilter::OneOf(allowed) = &branch.op_spellings
            && !allowed.iter().any(|entry| entry.as_ref() == op_bytes.0)
        {
            return Ok(Flag::Lowered);
        }
        if branch
            .exclude_op_spellings
            .iter()
            .any(|entry| entry.as_ref() == op_bytes.0)
        {
            return Ok(Flag::Lowered);
        }
    }
    if !branch.source_one_of.is_empty()
        || !branch.exclude_source_one_of.is_empty()
        || !branch.matches.is_empty()
        || !branch.excludes.is_empty()
    {
        let src = local::slice_of(run.step.source, facts.span)?;
        for group in &branch.source_one_of {
            if local::word_list_matches(group, src.0) == Flag::Lowered {
                return Ok(Flag::Lowered);
            }
        }
        if branch
            .exclude_source_one_of
            .iter()
            .any(|item| item.as_ref() == src.0)
            || !branch
                .matches
                .iter()
                .all(|re| local::regex_is_match(re, src) == Flag::Raised)
            || branch
                .excludes
                .iter()
                .any(|re| local::regex_is_match(re, src) == Flag::Raised)
        {
            return Ok(Flag::Lowered);
        }
    }
    for test in &branch.fact_tests {
        let val = session_svc.tree.fact(node, test.property)?;
        if local::check_fact_test(&val, test) == Flag::Lowered {
            return Ok(Flag::Lowered);
        }
    }
    Ok(Flag::Raised)
}

/// Step into the wrapped child(ren) of `item.node` selected by `field`.
fn eval_through_children<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    item: ChildNodeItem<T::Node>,
    field: WrapperField,
    ctx: ThroughCtx<'_>,
    sess: &mut AxisSession,
) -> Result<AxisStep, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let saved_anc = run.step.extra_ancestors.len();
    if ctx.anc == AncScope::Track {
        run.step.extra_ancestors.push(AncestorFrame {
            node: item.node,
            kind: item.facts.kind,
        });
    }
    let node_base = session_svc.state.nodes_buf.len();
    let res = match field {
        WrapperField::Field(field_code) => {
            match session_svc.tree.field_child(item.node, field_code) {
                FieldChild::Absent => Ok(AxisStep::More),
                FieldChild::Single(child) => {
                    let child_facts = session_svc.tree.node(child);
                    eval_through(
                        session_svc,
                        run,
                        ChildNodeItem {
                            node: child,
                            facts: child_facts,
                        },
                        ctx,
                        sess,
                    )
                }
                FieldChild::Multiple => {
                    session_svc.tree.field_children(
                        item.node,
                        field_code,
                        &mut session_svc.state.nodes_buf,
                    );
                    let node_end = session_svc.state.nodes_buf.len();
                    let mut step = Ok(AxisStep::More);
                    for idx in node_base..node_end {
                        let Some(&child) = session_svc.state.nodes_buf.get(idx) else {
                            break;
                        };
                        let child_facts = session_svc.tree.node(child);
                        step = eval_through(
                            session_svc,
                            run,
                            ChildNodeItem {
                                node: child,
                                facts: child_facts,
                            },
                            ctx,
                            sess,
                        );
                        if !matches!(step, Ok(AxisStep::More)) {
                            break;
                        }
                    }
                    step
                }
            }
        }
        WrapperField::Any => {
            session_svc
                .tree
                .children(item.node, &mut session_svc.state.nodes_buf);
            let node_end = session_svc.state.nodes_buf.len();
            let mut step = Ok(AxisStep::More);
            for idx in node_base..node_end {
                let Some(&child) = session_svc.state.nodes_buf.get(idx) else {
                    break;
                };
                let child_facts = session_svc.tree.node(child);
                step = eval_through(
                    session_svc,
                    run,
                    ChildNodeItem {
                        node: child,
                        facts: child_facts,
                    },
                    ctx,
                    sess,
                );
                if !matches!(step, Ok(AxisStep::More)) {
                    break;
                }
            }
            step
        }
    };
    session_svc.state.nodes_buf.truncate(node_base);
    if ctx.anc == AncScope::Track {
        run.step.extra_ancestors.truncate(saved_anc);
    }
    res
}

/// Yield `item` if its kind matches `ctx.kinds` and recursively unwrap matching `through` wrappers.
fn eval_through<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    item: ChildNodeItem<T::Node>,
    ctx: ThroughCtx<'_>,
    sess: &mut AxisSession,
) -> Result<AxisStep, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    if local::kind_filter_matches(ctx.kinds, item.facts.kind) == Flag::Raised {
        let res = session::step_cand(
            session_svc,
            run,
            sess,
            Cand::Node {
                node: item.node,
                facts: item.facts,
                fi: ctx.field_idx,
            },
        )?;
        if res != AxisStep::More {
            return Ok(res);
        }
    }
    match ctx.through {
        CompiledChildThrough::Through(wrapper) if item.facts.kind == wrapper.kind => {
            eval_through_children(
                session_svc,
                run,
                item,
                WrapperField::Field(wrapper.field),
                ctx,
                sess,
            )
        }
        CompiledChildThrough::Direct | CompiledChildThrough::Through(_) => Ok(AxisStep::More),
        CompiledChildThrough::ThroughAny(branches) => {
            for branch in branches {
                if branch.kind != item.facts.kind {
                    continue;
                }
                if wrapper_branch_matches(session_svc, run, item.node, item.facts, branch)?
                    == Flag::Lowered
                {
                    continue;
                }
                let res = eval_through_children(session_svc, run, item, branch.field, ctx, sess)?;
                if res != AxisStep::More {
                    return Ok(res);
                }
            }
            Ok(AxisStep::More)
        }
    }
}

/// Traverse mixed direct child AST nodes and tokens (`MatchElement::Element`).
fn exec_child_elements<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    owner_frame: AncestorFrame<T::Node>,
    spec: &ChildAxisData,
    sess: &mut AxisSession,
) -> Result<AxisStep, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let sidx = sibling::ensure_direct_items_for::<sibling::AllTokenItems, _, _>(
        session_svc,
        run.step,
        owner_frame.node,
    );
    let base = session_svc.state.sib_scratch.len();
    if let Some(slot) = session_svc.state.direct_items.slots.get(sidx.0) {
        session_svc.state.sib_scratch.extend_from_slice(&slot.items);
    }
    let end = session_svc.state.sib_scratch.len();
    let mut field_pos = 0_usize;
    let mut step_out = AxisStep::More;
    for idx in base..end {
        let Some(&item) = session_svc.state.sib_scratch.get(idx) else {
            break;
        };
        match item {
            CachedDirectItem::Node { node, facts, .. }
                if field_allows(spec.field, facts.field) == Flag::Raised =>
            {
                let ctx = ThroughCtx {
                    kinds: &spec.kinds,
                    through: &spec.through,
                    anc: spec.anc,
                    field_idx: Count(field_pos),
                };
                field_pos += 1;
                let res = eval_through(session_svc, run, ChildNodeItem { node, facts }, ctx, sess)?;
                if res != AxisStep::More {
                    step_out = res;
                    break;
                }
            }
            CachedDirectItem::Token { token, idx: pos }
                if field_allows(spec.field, token.field) == Flag::Raised =>
            {
                let field_idx = Count(field_pos);
                field_pos += 1;
                if local::kind_filter_matches(&spec.kinds, token.kind) == Flag::Raised {
                    let res = session::step_cand(
                        session_svc,
                        run,
                        sess,
                        Cand::Token {
                            owner: owner_frame,
                            token,
                            fi: field_idx,
                            pos,
                        },
                    )?;
                    if res != AxisStep::More {
                        step_out = res;
                        break;
                    }
                }
            }
            CachedDirectItem::Node { .. } | CachedDirectItem::Token { .. } => {}
        }
    }
    session_svc.state.sib_scratch.truncate(base);
    Ok(step_out)
}

/// Return `Flag::Raised` when a child of kind `child_kind` can match `spec.kinds` or `spec.through`.
#[inline]
fn child_kind_may_match(spec: &ChildAxisData, child_kind: ryo_language::KindBits) -> Flag {
    if local::kind_filter_matches(&spec.kinds, child_kind) == Flag::Raised {
        return Flag::Raised;
    }
    match &spec.through {
        CompiledChildThrough::Direct => Flag::Lowered,
        CompiledChildThrough::Through(wrapper) => {
            if child_kind == wrapper.kind {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
        CompiledChildThrough::ThroughAny(branches) => {
            if branches.iter().any(|branch| branch.kind == child_kind) {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
    }
}

/// Fast-path evaluation of a singleton `FieldChild::Single(child)` without buffer allocation.
#[inline]
fn exec_single_field_child<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    child: T::Node,
    spec: &ChildAxisData,
    sess: &mut AxisSession,
) -> Result<AxisStep, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let child_kind = session_svc.tree.node_kind(child);
    if child_kind_may_match(spec, child_kind) == Flag::Lowered {
        return Ok(AxisStep::More);
    }
    let child_facts = session_svc.tree.node(child);
    let ctx = ThroughCtx {
        kinds: &spec.kinds,
        through: &spec.through,
        anc: spec.anc,
        field_idx: Count(0),
    };
    eval_through(
        session_svc,
        run,
        ChildNodeItem {
            node: child,
            facts: child_facts,
        },
        ctx,
        sess,
    )
}

/// Traverse direct child AST nodes (`MatchElement::Node`).
fn exec_child_nodes<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    owner_node: T::Node,
    spec: &ChildAxisData,
    sess: &mut AxisSession,
) -> Result<AxisStep, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let req_prev = matches!(
        spec.pos_filter,
        SibPosFilter::NeedsPrev | SibPosFilter::NeedsBoth
    );
    let req_next = matches!(
        spec.pos_filter,
        SibPosFilter::NeedsNext | SibPosFilter::NeedsBoth
    );
    if spec.pos_filter == SibPosFilter::Any
        && let FieldScope::Field(field_code) = spec.field
    {
        match session_svc.tree.field_child(owner_node, field_code) {
            FieldChild::Absent => return Ok(AxisStep::More),
            FieldChild::Single(child) => {
                return exec_single_field_child(session_svc, run, child, spec, sess);
            }
            FieldChild::Multiple => {}
        }
    }
    let field_direct =
        spec.pos_filter == SibPosFilter::Any && matches!(spec.field, FieldScope::Field(_));
    let skip_field_check = field_direct || matches!(spec.field, FieldScope::Any);
    let node_base = session_svc.state.nodes_buf.len();
    if field_direct && let FieldScope::Field(field_code) = spec.field {
        session_svc
            .tree
            .field_children(owner_node, field_code, &mut session_svc.state.nodes_buf);
    } else {
        session_svc
            .tree
            .children(owner_node, &mut session_svc.state.nodes_buf);
    }
    let len = session_svc.state.nodes_buf.len() - node_base;
    let mut field_pos = 0_usize;
    let mut res = AxisStep::More;
    for offset in 0..len {
        let Some(&child) = session_svc.state.nodes_buf.get(node_base + offset) else {
            break;
        };
        let (field_idx, child_facts) = if skip_field_check {
            let idx = Count(field_pos);
            field_pos += 1;
            if (req_prev && offset == 0) || (req_next && offset + 1 == len) {
                continue;
            }
            let child_kind = session_svc.tree.node_kind(child);
            if child_kind_may_match(spec, child_kind) == Flag::Lowered {
                continue;
            }
            (idx, session_svc.tree.node(child))
        } else {
            let facts = session_svc.tree.node(child);
            if field_allows(spec.field, facts.field) == Flag::Lowered {
                continue;
            }
            let idx = Count(field_pos);
            field_pos += 1;
            if (req_prev && offset == 0) || (req_next && offset + 1 == len) {
                continue;
            }
            (idx, facts)
        };
        let ctx = ThroughCtx {
            kinds: &spec.kinds,
            through: &spec.through,
            anc: spec.anc,
            field_idx,
        };
        res = eval_through(
            session_svc,
            run,
            ChildNodeItem {
                node: child,
                facts: child_facts,
            },
            ctx,
            sess,
        )?;
        if res != AxisStep::More {
            break;
        }
    }
    session_svc.state.nodes_buf.truncate(node_base);
    Ok(res)
}

/// Traverse direct child lexical tokens (`MatchElement::Token`).
fn exec_child_tokens<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    owner_frame: AncestorFrame<T::Node>,
    spec: &ChildAxisData,
    sess: &mut AxisSession,
) -> Result<AxisStep, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let selection = TokenSelection::from(&spec.tok_scope);
    let tok_base = axes::load_toks(session_svc, run.step, owner_frame.node, selection).0;
    let tok_end = session_svc.state.toks_buf.len();
    let mut field_pos = 0_usize;
    let mut res = AxisStep::More;
    for idx in tok_base..tok_end {
        let Some(&tok) = session_svc.state.toks_buf.get(idx) else {
            break;
        };
        if field_allows(spec.field, tok.field) == Flag::Lowered {
            continue;
        }
        let field_idx = Count(field_pos);
        field_pos += 1;
        if local::kind_filter_matches(&spec.kinds, tok.kind) == Flag::Lowered {
            continue;
        }
        res = session::step_cand(
            session_svc,
            run,
            sess,
            Cand::Token {
                owner: owner_frame,
                token: tok,
                fi: field_idx,
                pos: Count(idx - tok_base),
            },
        )?;
        if res != AxisStep::More {
            break;
        }
    }
    session_svc.state.toks_buf.truncate(tok_base);
    Ok(res)
}

/// Execute a general child, field, token, or `through` axis step.
pub(super) fn exec_child_axis<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    owner: Cand<T::Node>,
    spec: &ChildAxisData,
    mut sess: AxisSession,
) -> Result<MatchFlow, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let Cand::Node {
        node: owner_node,
        facts: owner_facts,
        ..
    } = owner
    else {
        return session::finish_axis(session_svc, run, &sess, AxisStep::More);
    };
    let owner_frame = AncestorFrame {
        node: owner_node,
        kind: owner_facts.kind,
    };
    if spec.anc == AncScope::Track {
        sess.anc_delta = AncDelta::Pushed {
            saved_extra_len: Count(run.step.extra_ancestors.len()),
        };
        run.step.extra_ancestors.push(owner_frame);
    }
    let step_res = match spec.element {
        MatchElement::Element => {
            exec_child_elements(session_svc, run, owner_frame, spec, &mut sess)
        }
        MatchElement::Node => exec_child_nodes(session_svc, run, owner_node, spec, &mut sess),
        MatchElement::Token => exec_child_tokens(session_svc, run, owner_frame, spec, &mut sess),
        MatchElement::File | MatchElement::Line => Ok(AxisStep::More),
    };
    if spec.anc == AncScope::Track {
        run.step
            .extra_ancestors
            .truncate(run.step.extra_ancestors.len().saturating_sub(1));
    }
    session::finish_axis(session_svc, run, &sess, step_res?)
}
