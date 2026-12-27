//! Field axis adapter and shared direct-item/token loading helpers.

use super::super::interface::MatcherServicePort;
use super::super::types::{
    AncDelta, AxisSession, AxisStep, CachedDirectItem, Cand, MatchFlow, NodeStep, RootNode,
    RootTokenCache, RootTokenState, VmRun,
};
use super::{MatcherSessionService, cache, local, session};
use crate::direct_match::concepts::vm_ir::ops::SemanticEdgeData;
use crate::direct_match::concepts::vm_ir::schema::{AncScope, EdgeId, KindSpec};
use crate::direct_match::schema::NodeIdentity;
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{
    FieldChild, NodeFacts, NodeLookup, TokenSelection, TokenSignificance,
};
use ryo_language::{Count, FieldCode, Flag};

/// Load direct lexical tokens of `node` into `session.state.toks_buf`, returning the start offset.
pub(super) fn load_toks<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    step: &NodeStep<'_, T::Node>,
    node: T::Node,
    selection: TokenSelection,
) -> Count
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let base = session_svc.state.toks_buf.len();
    if session_svc.state.cache_root_tokens == RootTokenCache::Cache
        && step.extra_ancestors.is_empty()
        && session_svc.state.root_node == RootNode::Bound(node)
    {
        match session_svc.state.root_tokens_state {
            RootTokenState::Empty => {
                session_svc.state.root_tokens.clear();
                session_svc
                    .tree
                    .tokens(node, selection, &mut session_svc.state.root_tokens);
                session_svc.state.root_tokens_state = RootTokenState::Cached(selection);
                session_svc
                    .state
                    .toks_buf
                    .extend_from_slice(&session_svc.state.root_tokens);
                return Count(base);
            }
            RootTokenState::Cached(cached) if cached == selection => {
                session_svc
                    .state
                    .toks_buf
                    .extend_from_slice(&session_svc.state.root_tokens);
                return Count(base);
            }
            RootTokenState::Cached(TokenSelection::All) => {
                for &tok in &session_svc.state.root_tokens {
                    let keep = match selection {
                        TokenSelection::All => true,
                        TokenSelection::SignificantOnly => {
                            tok.significance == TokenSignificance::Significant
                        }
                        TokenSelection::Only(mask) => mask[tok.kind] == Flag::Raised,
                    };
                    if keep {
                        session_svc.state.toks_buf.push(tok);
                    }
                }
                return Count(base);
            }
            RootTokenState::Cached(TokenSelection::SignificantOnly | TokenSelection::Only(_)) => {}
        }
    }
    session_svc
        .tree
        .tokens(node, selection, &mut session_svc.state.toks_buf);
    Count(base)
}

/// Merge direct child AST nodes and lexical tokens of `owner` into `out` in source-offset order.
pub(super) fn collect_direct_into<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    step: &NodeStep<'_, T::Node>,
    owner: T::Node,
    selection: TokenSelection,
    out: &mut Vec<CachedDirectItem<T::Node>>,
) where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    out.clear();
    let node_base = session_svc.state.nodes_buf.len();
    session_svc
        .tree
        .children(owner, &mut session_svc.state.nodes_buf);
    let tok_base = load_toks(session_svc, step, owner, selection).0;
    let (node_len, tok_len) = (
        session_svc.state.nodes_buf.len() - node_base,
        session_svc.state.toks_buf.len() - tok_base,
    );
    out.reserve(node_len + tok_len);
    session_svc.state.field_counts.clear();
    let (mut node_idx, mut tok_idx) = (0_usize, 0_usize);
    while node_idx < node_len || tok_idx < tok_len {
        let next_node = session_svc
            .state
            .nodes_buf
            .get(node_base + node_idx)
            .copied();
        let next_tok = session_svc.state.toks_buf.get(tok_base + tok_idx).copied();
        match (next_node, next_tok) {
            (Some(ast_node), Some(tok)) => {
                let facts = session_svc.tree.node(ast_node);
                if facts.span.start <= tok.span.start {
                    let entry = session_svc
                        .state
                        .field_counts
                        .entry(facts.field)
                        .or_insert(0);
                    let field_idx = Count(*entry);
                    *entry += 1;
                    out.push(CachedDirectItem::Node {
                        node: ast_node,
                        facts,
                        idx: field_idx,
                    });
                    node_idx += 1;
                } else {
                    out.push(CachedDirectItem::Token {
                        token: tok,
                        idx: Count(tok_idx),
                    });
                    tok_idx += 1;
                }
            }
            (Some(ast_node), None) => {
                let facts = session_svc.tree.node(ast_node);
                let entry = session_svc
                    .state
                    .field_counts
                    .entry(facts.field)
                    .or_insert(0);
                let field_idx = Count(*entry);
                *entry += 1;
                out.push(CachedDirectItem::Node {
                    node: ast_node,
                    facts,
                    idx: field_idx,
                });
                node_idx += 1;
            }
            (None, Some(tok)) => {
                out.push(CachedDirectItem::Token {
                    token: tok,
                    idx: Count(tok_idx),
                });
                tok_idx += 1;
            }
            (None, None) => break,
        }
    }
    session_svc.state.nodes_buf.truncate(node_base);
    session_svc.state.toks_buf.truncate(tok_base);
}

/// Bundled inputs for executing a pre-resolved field-child axis.
#[derive(Clone, Copy)]
pub(super) struct FieldNodeResolved<'a, Node> {
    /// Owning AST node.
    pub(super) owner_node: Node,
    /// Kind of `owner_node`.
    pub(super) owner_kind: ryo_language::KindBits,
    /// Field code being navigated.
    pub(super) field: FieldCode,
    /// Pre-resolved field child cardinality/handle.
    pub(super) resolved: FieldChild<Node>,
    /// Target kind filter.
    pub(super) kinds: KindSpec<'a>,
    /// Ancestor tracking policy.
    pub(super) anc: AncScope,
}

/// Step all children of a multi-valued field on `req.owner_node`.
fn exec_field_node_multiple<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    req: FieldNodeResolved<'_, T::Node>,
    sess: &mut AxisSession,
) -> Result<AxisStep, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let node_base = session_svc.state.nodes_buf.len();
    session_svc
        .tree
        .field_children(req.owner_node, req.field, &mut session_svc.state.nodes_buf);
    let node_end = session_svc.state.nodes_buf.len();
    if node_base == node_end {
        return Ok(AxisStep::More);
    }
    if req.anc == AncScope::Track {
        sess.anc_delta = AncDelta::Pushed {
            saved_extra_len: Count(run.step.extra_ancestors.len()),
        };
        run.step.extra_ancestors.push(AncestorFrame {
            node: req.owner_node,
            kind: req.owner_kind,
        });
        cache::anc_counts_add_kind(
            &mut session_svc.state.anc_query_counts,
            run.anc_count_queries,
            req.owner_kind,
        )?;
    }
    let mut res = Ok(AxisStep::More);
    for idx in node_base..node_end {
        let Some(&child) = session_svc.state.nodes_buf.get(idx) else {
            break;
        };
        let child_kind = session_svc.tree.node_kind(child);
        if local::kind_spec_matches(req.kinds, child_kind) == Flag::Lowered {
            continue;
        }
        let child_facts = session_svc.tree.node(child);
        match session::step_cand(
            session_svc,
            run,
            sess,
            Cand::Node {
                node: child,
                facts: child_facts,
                fi: Count(idx - node_base),
            },
        ) {
            Ok(AxisStep::More) => {}
            other => {
                res = other;
                break;
            }
        }
    }
    session_svc.state.nodes_buf.truncate(node_base);
    if req.anc == AncScope::Track {
        run.step
            .extra_ancestors
            .truncate(run.step.extra_ancestors.len().saturating_sub(1));
        cache::anc_counts_sub_kind(
            &mut session_svc.state.anc_query_counts,
            run.anc_count_queries,
            req.owner_kind,
        );
    }
    res
}

/// Execute a pre-resolved field-child axis starting from `req.owner_node`.
#[inline]
pub(super) fn exec_field_node_resolved<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    req: FieldNodeResolved<'_, T::Node>,
    mut sess: AxisSession,
) -> Result<MatchFlow, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let step_res = match req.resolved {
        FieldChild::Absent => Ok(AxisStep::More),
        FieldChild::Single(child) => {
            let child_kind = session_svc.tree.node_kind(child);
            if local::kind_spec_matches(req.kinds, child_kind) == Flag::Raised {
                if req.anc == AncScope::Track {
                    sess.anc_delta = AncDelta::Pushed {
                        saved_extra_len: Count(run.step.extra_ancestors.len()),
                    };
                    run.step.extra_ancestors.push(AncestorFrame {
                        node: req.owner_node,
                        kind: req.owner_kind,
                    });
                    cache::anc_counts_add_kind(
                        &mut session_svc.state.anc_query_counts,
                        run.anc_count_queries,
                        req.owner_kind,
                    )?;
                }
                let child_facts = session_svc.tree.node(child);
                let res = session::step_cand(
                    session_svc,
                    run,
                    &mut sess,
                    Cand::Node {
                        node: child,
                        facts: child_facts,
                        fi: Count(0),
                    },
                );
                if req.anc == AncScope::Track {
                    run.step
                        .extra_ancestors
                        .truncate(run.step.extra_ancestors.len().saturating_sub(1));
                    cache::anc_counts_sub_kind(
                        &mut session_svc.state.anc_query_counts,
                        run.anc_count_queries,
                        req.owner_kind,
                    );
                }
                res
            } else {
                Ok(AxisStep::More)
            }
        }
        FieldChild::Multiple => exec_field_node_multiple(session_svc, run, req, &mut sess),
    };
    session::finish_axis(session_svc, run, &sess, step_res?)
}

/// Execute a field-child axis starting from `owner` through one canonical resolved path
/// covering candidate cardinality, `AncScope`, and continuation.
#[inline]
pub(super) fn exec_field_node<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    owner: Cand<T::Node>,
    field: FieldCode,
    kinds: KindSpec<'_>,
    anc: AncScope,
    sess: AxisSession,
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
    let resolved = session_svc.tree.field_child(owner_node, field);
    exec_field_node_resolved(
        session_svc,
        run,
        FieldNodeResolved {
            owner_node,
            owner_kind: owner_facts.kind,
            field,
            resolved,
            kinds,
            anc,
        },
        sess,
    )
}

/// Evaluate a semantic-edge target while replacing and restoring the tracked ancestor stack.
fn exec_semantic_edge_tracked<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    node_base: usize,
    target: T::Node,
    target_facts: NodeFacts,
    sess: &mut AxisSession,
) -> Result<AxisStep, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let saved_base = run.step.base_ancestors;
    let tail_start = session_svc.state.anc_save.len();
    let tail_len = run.step.extra_ancestors.len();
    if tail_len > 0 {
        session_svc
            .state
            .anc_save
            .extend_from_slice(run.step.extra_ancestors);
        run.step.extra_ancestors.clear();
    }
    let buf_len = session_svc.state.nodes_buf.len();
    for idx in node_base..buf_len {
        let Some(&anc_node) = session_svc.state.nodes_buf.get(idx) else {
            break;
        };
        run.step.extra_ancestors.push(AncestorFrame {
            node: anc_node,
            kind: session_svc.tree.node_kind(anc_node),
        });
    }
    session_svc.state.nodes_buf.truncate(node_base);
    sess.anc_delta = AncDelta::Truncated {
        saved_base_len: Count(saved_base.len()),
        ne: Count(0),
        tail_start: Count(tail_start),
        tail_len: Count(tail_len),
    };
    let saved_counts_pos = cache::anc_counts_save(
        &session_svc.state.anc_query_counts,
        &mut session_svc.state.anc_query_save,
    );
    run.step.base_ancestors = &[];
    let init_res = cache::anc_counts_init(
        &mut session_svc.state.anc_query_counts,
        run.anc_count_queries,
        &[],
        run.step.extra_ancestors,
    );
    let res = match init_res {
        Ok(()) => session::step_cand(
            session_svc,
            run,
            sess,
            Cand::Node {
                node: target,
                facts: target_facts,
                fi: Count(usize::MAX),
            },
        ),
        Err(err) => Err(err),
    };
    cache::anc_counts_restore(
        &mut session_svc.state.anc_query_counts,
        &mut session_svc.state.anc_query_save,
        saved_counts_pos,
    );
    run.step.base_ancestors = saved_base;
    run.step.extra_ancestors.clear();
    if tail_len > 0 {
        if let Some(restored) = session_svc
            .state
            .anc_save
            .get(tail_start..tail_start + tail_len)
        {
            run.step.extra_ancestors.extend_from_slice(restored);
        }
        session_svc.state.anc_save.truncate(tail_start);
    }
    sess.anc_delta = AncDelta::Unchanged;
    res
}

/// Execute a semantic edge axis (`declaration`, `shadowed`) with optional negative memoization.
pub(super) fn exec_semantic_edge<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    owner: Cand<T::Node>,
    data: &SemanticEdgeData,
    mut sess: AxisSession,
) -> Result<MatchFlow, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let Cand::Node {
        node: owner_node, ..
    } = owner
    else {
        return session::finish_axis(session_svc, run, &sess, AxisStep::More);
    };
    let use_memo = data.memo_id != EdgeId(0) && session_svc.state.key_stack.is_empty();
    let track = if data.anc == AncScope::Track {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    let node_base = session_svc.state.nodes_buf.len();
    let probe_first =
        use_memo && track == Flag::Raised && !session_svc.state.sem_neg_memo.is_empty();
    let lookup = if probe_first || track == Flag::Lowered {
        session_svc.tree.semantic_edge(owner_node, data.edge)
    } else {
        session_svc.tree.semantic_edge_with_ancestors(
            owner_node,
            data.edge,
            &mut session_svc.state.nodes_buf,
        )
    };
    let NodeLookup::Found(target) = lookup else {
        session_svc.state.nodes_buf.truncate(node_base);
        return session::finish_axis(session_svc, run, &sess, AxisStep::More);
    };
    let target_facts = session_svc.tree.node(target);
    if local::kind_spec_matches(KindSpec::General(&data.kinds), target_facts.kind) == Flag::Lowered
    {
        session_svc.state.nodes_buf.truncate(node_base);
        return session::finish_axis(session_svc, run, &sess, AxisStep::More);
    }
    let memo_key = (
        data.memo_id,
        NodeIdentity {
            start: target_facts.span.start,
            end: target_facts.span.end,
            kind: target_facts.kind,
        },
    );
    if use_memo
        && !session_svc.state.sem_neg_memo.is_empty()
        && session_svc
            .state
            .sem_neg_memo
            .get(&memo_key)
            .is_some_and(|&cached| cached == target)
    {
        session_svc.state.nodes_buf.truncate(node_base);
        return session::finish_axis(session_svc, run, &sess, AxisStep::More);
    }
    if probe_first {
        let NodeLookup::Found(_) = session_svc.tree.semantic_edge_with_ancestors(
            owner_node,
            data.edge,
            &mut session_svc.state.nodes_buf,
        ) else {
            session_svc.state.nodes_buf.truncate(node_base);
            return session::finish_axis(session_svc, run, &sess, AxisStep::More);
        };
    }
    let step_res = if data.anc == AncScope::Track {
        exec_semantic_edge_tracked(session_svc, run, node_base, target, target_facts, &mut sess)?
    } else {
        session_svc.state.nodes_buf.truncate(node_base);
        session::step_cand(
            session_svc,
            run,
            &mut sess,
            Cand::Node {
                node: target,
                facts: target_facts,
                fi: Count(usize::MAX),
            },
        )?
    };
    if use_memo && sess.has_hit() == Flag::Lowered {
        session_svc.state.sem_neg_memo.extend([(memo_key, target)]);
    }
    session::finish_axis(session_svc, run, &sess, step_res)
}
