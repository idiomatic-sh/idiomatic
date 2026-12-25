//! Field, child, and ancestor axis adapters unified over static `KindMatcher`.

use super::super::types::{
    AncDelta, CachedDirectItem as DirectItem, Cand, MatcherState, NodeStep, RootTokenCache,
};
use super::checks::UNRESOLVED_FI;
use super::{AxisSession, AxisStep, Flow, VmCtx};
use instrumentation::Instruments;
use crate::direct_match::schema::{AncScope, ChildAxisData, KindFilter, KindMatcher, SibPosFilter};
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{FieldChild, NodeFacts, TokenSelection};
use ryo_language::{Count, FieldCode, Flag, KindBits};
use ryo_plan::pattern_plan::types::{EdgePath, MatchElement};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum AncMode {
    Parent,
    Nearest,
    Ancestor,
}

pub(super) fn load_toks<T: SyntaxTreeServicePort>(
    tree: &T,
    state: &mut MatcherState<T::Node>,
    step: &NodeStep<'_, T::Node>,
    node: T::Node,
    selection: TokenSelection,
) -> usize {
    let base = state.toks_buf.len();
    if state.cache_root_tokens == RootTokenCache::Cache
        && step.extra_ancestors.is_empty()
        && state.root_node == Some(node)
    {
        if state.root_tokens_valid == Flag::Lowered {
            state.root_tokens.clear();
            tree.tokens(node, TokenSelection::All, &mut state.root_tokens);
            state.root_tokens_valid = Flag::Raised;
        }
        for &tok in &state.root_tokens {
            if match selection {
                TokenSelection::All => true,
                TokenSelection::Only(mask) => mask.contains(tok.kind) == Flag::Raised,
            } {
                state.toks_buf.push(tok);
            }
        }
        return base;
    }
    tree.tokens(node, selection, &mut state.toks_buf);
    base
}

pub(super) fn collect_direct_into<T: SyntaxTreeServicePort>(
    tree: &T,
    state: &mut MatcherState<T::Node>,
    step: &NodeStep<'_, T::Node>,
    owner: T::Node,
    out: &mut Vec<DirectItem<T::Node>>,
) {
    out.clear();
    let nb = state.nodes_buf.len();
    tree.children(owner, &mut state.nodes_buf);
    let tb = load_toks(tree, state, step, owner, TokenSelection::All);
    let (nl, tl) = (state.nodes_buf.len() - nb, state.toks_buf.len() - tb);
    out.reserve(nl + tl);
    let (mut ni, mut ti) = (0_usize, 0_usize);
    while ni < nl || ti < tl {
        if match (state.nodes_buf.get(nb + ni), state.toks_buf.get(tb + ti)) {
            (Some(&n), Some(&t)) => tree.node(n).span.start <= t.span.start,
            (Some(_), None) => true,
            _ => false,
        } {
            let n = state.nodes_buf[nb + ni];
            out.push(DirectItem::Node {
                node: n,
                facts: tree.node(n),
                idx: Count(ni),
            });
            ni += 1;
        } else {
            out.push(DirectItem::Token {
                token: state.toks_buf[tb + ti],
                idx: Count(ti),
            });
            ti += 1;
        }
    }
    state.nodes_buf.truncate(nb);
    state.toks_buf.truncate(tb);
}

#[inline]
pub(super) fn exec_field_node<T: SyntaxTreeServicePort, I: Instruments, K: KindMatcher>(
    ctx: &mut VmCtx<'_, '_, T, I>,
    owner: Cand<T::Node>,
    field: FieldCode,
    kinds: K,
    anc: AncScope,
    mut sess: AxisSession,
) -> Result<Flow, WalkError> {
    let Cand::Node {
        node: on,
        facts: of,
        ..
    } = owner
    else {
        return sess.finish(ctx, AxisStep::More);
    };
    if anc == AncScope::Track {
        sess.anc_delta = AncDelta::Pushed {
            saved_extra_len: ctx.step.extra_ancestors.len(),
        };
        ctx.step.extra_ancestors.push(AncestorFrame {
            node: on,
            facts: of,
        });
    }
    let step_res = (|| -> Result<AxisStep, WalkError> {
        match ctx.tree.field_child(on, field) {
            FieldChild::Absent => Ok(AxisStep::More),
            FieldChild::Single(ch) => {
                let cf = ctx.tree.node(ch);
                if kinds.matches_kind(cf.kind) {
                    sess.step_cand(
                        ctx,
                        Cand::Node {
                            node: ch,
                            facts: cf,
                            fi: Count(0),
                        },
                    )
                } else {
                    Ok(AxisStep::More)
                }
            }
            FieldChild::Multiple => {
                let nb = ctx.state.nodes_buf.len();
                ctx.tree.field_children(on, field, &mut ctx.state.nodes_buf);
                let ne = ctx.state.nodes_buf.len();
                let mut res = AxisStep::More;
                for i in nb..ne {
                    let ch = ctx.state.nodes_buf[i];
                    let cf = ctx.tree.node(ch);
                    if !kinds.matches_kind(cf.kind) {
                        continue;
                    }
                    res = sess.step_cand(
                        ctx,
                        Cand::Node {
                            node: ch,
                            facts: cf,
                            fi: Count(i - nb),
                        },
                    )?;
                    if res != AxisStep::More {
                        break;
                    }
                }
                ctx.state.nodes_buf.truncate(nb);
                Ok(res)
            }
        }
    })();
    if anc == AncScope::Track {
        let _ = ctx.step.extra_ancestors.pop();
    }
    sess.finish(ctx, step_res?)
}

fn eval_through<T: SyntaxTreeServicePort, I: Instruments>(
    ctx: &mut VmCtx<'_, '_, T, I>,
    node: T::Node,
    facts: NodeFacts,
    fi: Count,
    kinds: &KindFilter,
    through: &EdgePath,
    sess: &mut AxisSession,
) -> Result<AxisStep, WalkError> {
    if kinds.matches(facts.kind) {
        let r = sess.step_cand(ctx, Cand::Node { node, facts, fi })?;
        if r != AxisStep::More {
            return Ok(r);
        }
    }
    if let EdgePath::Through(w) = through
        && facts.kind == w.kind
    {
        let nb = ctx.state.nodes_buf.len();
        ctx.tree.children(node, &mut ctx.state.nodes_buf);
        let ne = ctx.state.nodes_buf.len();
        let mut res = AxisStep::More;
        for i in nb..ne {
            let ch = ctx.state.nodes_buf[i];
            let cf = ctx.tree.node(ch);
            if cf.field == w.field {
                res = eval_through(ctx, ch, cf, fi, kinds, through, sess)?;
                if res != AxisStep::More {
                    break;
                }
            }
        }
        ctx.state.nodes_buf.truncate(nb);
        return Ok(res);
    }
    Ok(AxisStep::More)
}

pub(super) fn exec_child_axis<T: SyntaxTreeServicePort, I: Instruments>(
    ctx: &mut VmCtx<'_, '_, T, I>,
    owner: Cand<T::Node>,
    spec: &ChildAxisData,
    mut sess: AxisSession,
) -> Result<Flow, WalkError> {
    let Cand::Node {
        node: on,
        facts: of,
        ..
    } = owner
    else {
        return sess.finish(ctx, AxisStep::More);
    };
    let owner_frame = AncestorFrame {
        node: on,
        facts: of,
    };
    if spec.anc == AncScope::Track {
        sess.anc_delta = AncDelta::Pushed {
            saved_extra_len: ctx.step.extra_ancestors.len(),
        };
        ctx.step.extra_ancestors.push(owner_frame);
    }
    let step_res = (|| -> Result<AxisStep, WalkError> {
        let mut fp = 0_usize;
        match spec.element {
            MatchElement::Element => {
                let mut items = Vec::new();
                collect_direct_into(ctx.tree, ctx.state, ctx.step, on, &mut items);
                for it in items {
                    match it {
                        DirectItem::Node { node, facts, .. }
                            if spec.field.is_none_or(|r| facts.field == r) =>
                        {
                            let fi = Count(fp);
                            fp += 1;
                            let r = eval_through(
                                ctx,
                                node,
                                facts,
                                fi,
                                &spec.kinds,
                                &spec.through,
                                &mut sess,
                            )?;
                            if r != AxisStep::More {
                                return Ok(r);
                            }
                        }
                        DirectItem::Token { token, idx }
                            if spec.field.is_none_or(|r| token.field == r) =>
                        {
                            let fi = Count(fp);
                            fp += 1;
                            if spec.kinds.matches(token.kind) {
                                let r = sess.step_cand(
                                    ctx,
                                    Cand::Token {
                                        owner: owner_frame,
                                        token,
                                        fi,
                                        pos: idx,
                                    },
                                )?;
                                if r != AxisStep::More {
                                    return Ok(r);
                                }
                            }
                        }
                        _ => {}
                    }
                }
                Ok(AxisStep::More)
            }
            MatchElement::Node => {
                let req_prev = matches!(
                    spec.pos_filter,
                    SibPosFilter::NeedsPrev | SibPosFilter::NeedsBoth
                );
                let req_next = matches!(
                    spec.pos_filter,
                    SibPosFilter::NeedsNext | SibPosFilter::NeedsBoth
                );
                if spec.pos_filter == SibPosFilter::Any
                    && let Some(f) = spec.field
                {
                    match ctx.tree.field_child(on, f) {
                        FieldChild::Absent => return Ok(AxisStep::More),
                        FieldChild::Single(ch) => {
                            let cf = ctx.tree.node(ch);
                            return eval_through(
                                ctx,
                                ch,
                                cf,
                                Count(0),
                                &spec.kinds,
                                &spec.through,
                                &mut sess,
                            );
                        }
                        FieldChild::Multiple => {}
                    }
                }
                let field_direct = spec.pos_filter == SibPosFilter::Any && spec.field.is_some();
                let nb = ctx.state.nodes_buf.len();
                if field_direct && let Some(f) = spec.field {
                    ctx.tree.field_children(on, f, &mut ctx.state.nodes_buf);
                } else {
                    ctx.tree.children(on, &mut ctx.state.nodes_buf);
                }
                let len = ctx.state.nodes_buf.len() - nb;
                let mut res = AxisStep::More;
                for i in 0..len {
                    let ch = ctx.state.nodes_buf[nb + i];
                    let cf = ctx.tree.node(ch);
                    if !field_direct && spec.field.is_some_and(|r| cf.field != r) {
                        continue;
                    }
                    let fi = Count(fp);
                    fp += 1;
                    if (req_prev && i == 0) || (req_next && i + 1 == len) {
                        continue;
                    }
                    res = eval_through(ctx, ch, cf, fi, &spec.kinds, &spec.through, &mut sess)?;
                    if res != AxisStep::More {
                        break;
                    }
                }
                ctx.state.nodes_buf.truncate(nb);
                Ok(res)
            }
            MatchElement::Token => {
                let sel = spec.tok_scope.selection();
                let tb = load_toks(ctx.tree, ctx.state, ctx.step, on, sel);
                let te = ctx.state.toks_buf.len();
                let mut res = AxisStep::More;
                for i in tb..te {
                    let tok = ctx.state.toks_buf[i];
                    if spec.field.is_some_and(|r| tok.field != r) {
                        continue;
                    }
                    let fi = Count(fp);
                    fp += 1;
                    if !spec.kinds.matches(tok.kind) {
                        continue;
                    }
                    res = sess.step_cand(
                        ctx,
                        Cand::Token {
                            owner: owner_frame,
                            token: tok,
                            fi,
                            pos: Count(i - tb),
                        },
                    )?;
                    if res != AxisStep::More {
                        break;
                    }
                }
                ctx.state.toks_buf.truncate(tb);
                Ok(res)
            }
        }
    })();
    if spec.anc == AncScope::Track {
        let _ = ctx.step.extra_ancestors.pop();
    }
    sess.finish(ctx, step_res?)
}

#[inline]
pub(super) fn exec_anc_axis<T: SyntaxTreeServicePort, I: Instruments, K: KindMatcher>(
    ctx: &mut VmCtx<'_, '_, T, I>,
    owner: Cand<T::Node>,
    kinds: K,
    stops: &[KindBits],
    mode: AncMode,
    anc: AncScope,
    mut sess: AxisSession,
) -> Result<Flow, WalkError> {
    let (el, bl) = (ctx.step.extra_ancestors.len(), ctx.step.base_ancestors.len());
    let to = match owner {
        Cand::Token { owner: t, .. }
            if ctx
                .step
                .extra_ancestors
                .last()
                .or_else(|| ctx.step.base_ancestors.last())
                .is_none_or(|l| l.node != t.node) =>
        {
            Some(t)
        }
        _ => None,
    };
    let sb = ctx.step.base_ancestors;
    let total = usize::from(to.is_some()) + el + bl;
    let mut step_res = AxisStep::More;
    for s in 0..total {
        let (aframe, nb, ne) = if let Some(t) = to {
            if s == 0 {
                (t, bl, el)
            } else if s - 1 < el {
                let i = el - s;
                (ctx.step.extra_ancestors[i], bl, i)
            } else {
                let i = bl - 1 - (s - 1 - el);
                (sb[i], i, 0)
            }
        } else if s < el {
            let i = el - 1 - s;
            (ctx.step.extra_ancestors[i], bl, i)
        } else {
            let i = bl - 1 - (s - el);
            (sb[i], i, 0)
        };
        if !stops.is_empty() && stops.contains(&aframe.facts.kind) {
            break;
        }
        let kh = kinds.matches_kind(aframe.facts.kind);
        if kh {
            let r = if anc == AncScope::Track {
                let tail_start = ctx.state.anc_save.len();
                let tail_len = ctx.step.extra_ancestors.len() - ne;
                if tail_len > 0 {
                    ctx.state
                        .anc_save
                        .extend_from_slice(&ctx.step.extra_ancestors[ne..]);
                    ctx.step.extra_ancestors.truncate(ne);
                }
                sess.anc_delta = AncDelta::Truncated {
                    saved_base_len: sb.len(),
                    ne,
                    tail_start,
                    tail_len,
                };
                ctx.step.base_ancestors = &sb[..nb];
                let res = sess.step_cand(
                    ctx,
                    Cand::Node {
                        node: aframe.node,
                        facts: aframe.facts,
                        fi: UNRESOLVED_FI,
                    },
                );
                ctx.step.base_ancestors = sb;
                if tail_len > 0 {
                    ctx.step
                        .extra_ancestors
                        .extend_from_slice(&ctx.state.anc_save[tail_start..tail_start + tail_len]);
                    ctx.state.anc_save.truncate(tail_start);
                }
                sess.anc_delta = AncDelta::Unchanged;
                res?
            } else {
                sess.step_cand(
                    ctx,
                    Cand::Node {
                        node: aframe.node,
                        facts: aframe.facts,
                        fi: UNRESOLVED_FI,
                    },
                )?
            };
            if r != AxisStep::More {
                step_res = r;
                break;
            }
        }
        if mode == AncMode::Parent || (mode == AncMode::Nearest && kh) {
            break;
        }
    }
    sess.finish(ctx, step_res)
}
