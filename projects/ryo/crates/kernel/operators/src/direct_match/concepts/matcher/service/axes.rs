//! Field axis adapter and shared direct-item/token loading helpers.

use super::super::interface::MatcherServicePort;
use super::super::types::{
    AncDelta, AxisEval, AxisStep, CachedDirectItem, Cand, MatchFlow, NodeStep, RootNode,
    RootTokenCache, RootTokenState,
};
use super::{MatcherSessionService, cache, local};
use crate::direct_match::concepts::vm_ir::ops::SemanticEdgeData;
use crate::direct_match::concepts::vm_ir::schema::{AncScope, EdgeId, KindSpec};
use crate::direct_match::schema::MatcherObserver;
use crate::direct_match::schema::NodeIdentity;
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{
    FieldChild, NodeFacts, NodeLookup, TokenSelection, TokenSignificance,
};
use ryo_language::{Count, FieldCode, Flag};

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

/// Borrowed execution stage for `axes.rs`.
pub(super) struct AxesStage<'m, S> {
    /// Borrowed matcher session service.
    pub(super) svc: &'m mut S,
}

impl<Owner, T, O> AxesStage<'_, MatcherSessionService<'_, Owner, T, O>>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
    O: MatcherObserver,
{
    /// Load direct lexical tokens of `node` into `self.svc.state.toks_buf`, returning the start offset.
    pub(super) fn load_toks(
        &mut self,
        step: &NodeStep<'_, T::Node>,
        node: T::Node,
        selection: TokenSelection,
    ) -> Count {
        let base = self.svc.state.toks_buf.len();
        if self.svc.state.cache_root_tokens == RootTokenCache::Cache
            && step.extra_ancestors.is_empty()
            && self.svc.state.root_node == RootNode::Bound(node)
        {
            match self.svc.state.root_tokens_state {
                RootTokenState::Empty => {
                    self.svc.state.clear_root_tokens();
                    self.svc
                        .tree
                        .tokens(node, selection, &mut self.svc.state.root_tokens);
                    self.svc.state.root_tokens_state = RootTokenState::Cached(selection);
                    self.svc
                        .state
                        .toks_buf
                        .extend_from_slice(&self.svc.state.root_tokens);
                    return Count(base);
                }
                RootTokenState::Cached(cached) if cached == selection => {
                    self.svc
                        .state
                        .toks_buf
                        .extend_from_slice(&self.svc.state.root_tokens);
                    return Count(base);
                }
                RootTokenState::Cached(TokenSelection::All) => {
                    for &tok in &self.svc.state.root_tokens {
                        let keep = match selection {
                            TokenSelection::All => true,
                            TokenSelection::SignificantOnly => {
                                tok.significance == TokenSignificance::Significant
                            }
                            TokenSelection::Only(mask) => mask[tok.kind] == Flag::Raised,
                        };
                        if keep {
                            self.svc.state.toks_buf.push(tok);
                        }
                    }
                    return Count(base);
                }
                RootTokenState::Cached(
                    TokenSelection::SignificantOnly | TokenSelection::Only(_),
                ) => {}
            }
        }
        self.svc
            .tree
            .tokens(node, selection, &mut self.svc.state.toks_buf);
        Count(base)
    }

    /// Merge direct child AST nodes and lexical tokens of `owner` into `direct_items.slots[evict].items`.
    pub(super) fn collect_direct_into_slot(
        &mut self,
        step: &NodeStep<'_, T::Node>,
        owner: T::Node,
        selection: TokenSelection,
        evict: usize,
    ) {
        let node_base = self.svc.state.nodes_buf.len();
        self.svc.tree.children(owner, &mut self.svc.state.nodes_buf);
        let tok_base = self.load_toks(step, owner, selection).0;
        let (node_len, tok_len) = (
            self.svc.state.nodes_buf.len() - node_base,
            self.svc.state.toks_buf.len() - tok_base,
        );
        self.svc.state.clear_field_counts();
        if let Some(slot) = self.svc.state.direct_items.slots.get_mut(evict) {
            slot.items.clear();
            slot.items.reserve(node_len + tok_len);
            let (mut node_idx, mut tok_idx) = (0_usize, 0_usize);
            while node_idx < node_len || tok_idx < tok_len {
                let next_node = self.svc.state.nodes_buf.get(node_base + node_idx).copied();
                let next_tok = self.svc.state.toks_buf.get(tok_base + tok_idx).copied();
                match (next_node, next_tok) {
                    (Some(ast_node), Some(tok)) => {
                        let facts = self.svc.tree.node(ast_node);
                        if facts.span.start <= tok.span.start {
                            let entry = self.svc.state.field_counts.entry(facts.field).or_insert(0);
                            let field_idx = Count(*entry);
                            *entry += 1;
                            slot.items.push(CachedDirectItem::Node {
                                node: ast_node,
                                facts,
                                idx: field_idx,
                            });
                            node_idx += 1;
                        } else {
                            slot.items.push(CachedDirectItem::Token {
                                token: tok,
                                idx: Count(tok_idx),
                            });
                            tok_idx += 1;
                        }
                    }
                    (Some(ast_node), None) => {
                        let facts = self.svc.tree.node(ast_node);
                        let entry = self.svc.state.field_counts.entry(facts.field).or_insert(0);
                        let field_idx = Count(*entry);
                        *entry += 1;
                        slot.items.push(CachedDirectItem::Node {
                            node: ast_node,
                            facts,
                            idx: field_idx,
                        });
                        node_idx += 1;
                    }
                    (None, Some(tok)) => {
                        slot.items.push(CachedDirectItem::Token {
                            token: tok,
                            idx: Count(tok_idx),
                        });
                        tok_idx += 1;
                    }
                    (None, None) => break,
                }
            }
        }
        self.svc.state.truncate_nodes_buf(node_base);
        self.svc.state.truncate_toks_buf(tok_base);
    }

    /// Step all children of a multi-valued field on `req.owner_node`.
    fn exec_field_node_multiple(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        req: FieldNodeResolved<'_, T::Node>,
    ) -> Result<AxisStep, WalkError> {
        let node_base = self.svc.state.nodes_buf.len();
        self.svc
            .tree
            .field_children(req.owner_node, req.field, &mut self.svc.state.nodes_buf);
        let node_end = self.svc.state.nodes_buf.len();
        if node_base == node_end {
            return Ok(AxisStep::More);
        }
        if req.anc == AncScope::Track {
            axis.sess.anc_delta = AncDelta::Pushed {
                saved_extra_len: Count(axis.run.step.extra_ancestors.len()),
            };
            axis.run.step.extra_ancestors.push(AncestorFrame {
                node: req.owner_node,
                kind: req.owner_kind,
            });
            cache::anc_counts_add_kind(
                &mut self.svc.state.anc_query_counts,
                axis.run.anc_count_queries,
                req.owner_kind,
            )?;
        }
        let mut res = Ok(AxisStep::More);
        for idx in node_base..node_end {
            let Some(&child) = self.svc.state.nodes_buf.get(idx) else {
                break;
            };
            let child_kind = self.svc.tree.node_kind(child);
            if local::kind_spec_matches(req.kinds, child_kind) == Flag::Lowered {
                continue;
            }
            let child_facts = self.svc.tree.node(child);
            match (super::session::SessionStage { svc: self.svc }).step_cand(
                axis,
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
        self.svc.state.truncate_nodes_buf(node_base);
        if req.anc == AncScope::Track {
            axis.run
                .step
                .extra_ancestors
                .truncate(axis.run.step.extra_ancestors.len().saturating_sub(1));
            let sub_res = cache::anc_counts_sub_kind(
                &mut self.svc.state.anc_query_counts,
                axis.run.anc_count_queries,
                req.owner_kind,
            );
            let step = res?;
            sub_res?;
            return Ok(step);
        }
        res
    }

    /// Execute a pre-resolved field-child axis starting from `req.owner_node`.
    #[inline]
    pub(super) fn exec_field_node_resolved(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        req: FieldNodeResolved<'_, T::Node>,
    ) -> Result<MatchFlow, WalkError> {
        let step_res = match req.resolved {
            FieldChild::Absent => Ok(AxisStep::More),
            FieldChild::Single(child) => {
                let child_kind = self.svc.tree.node_kind(child);
                if local::kind_spec_matches(req.kinds, child_kind) == Flag::Raised {
                    if req.anc == AncScope::Track {
                        axis.sess.anc_delta = AncDelta::Pushed {
                            saved_extra_len: Count(axis.run.step.extra_ancestors.len()),
                        };
                        axis.run.step.extra_ancestors.push(AncestorFrame {
                            node: req.owner_node,
                            kind: req.owner_kind,
                        });
                        cache::anc_counts_add_kind(
                            &mut self.svc.state.anc_query_counts,
                            axis.run.anc_count_queries,
                            req.owner_kind,
                        )?;
                    }
                    let child_facts = self.svc.tree.node(child);
                    let res = super::session::SessionStage { svc: self.svc }.step_cand(
                        axis,
                        Cand::Node {
                            node: child,
                            facts: child_facts,
                            fi: Count(0),
                        },
                    );
                    if req.anc == AncScope::Track {
                        axis.run
                            .step
                            .extra_ancestors
                            .truncate(axis.run.step.extra_ancestors.len().saturating_sub(1));
                        let sub_res = cache::anc_counts_sub_kind(
                            &mut self.svc.state.anc_query_counts,
                            axis.run.anc_count_queries,
                            req.owner_kind,
                        );
                        let step = res?;
                        sub_res?;
                        Ok(step)
                    } else {
                        res
                    }
                } else {
                    Ok(AxisStep::More)
                }
            }
            FieldChild::Multiple => self.exec_field_node_multiple(axis, req),
        };
        super::session::SessionStage { svc: self.svc }.finish_axis(axis, step_res?)
    }

    /// Execute a field-child axis starting from `owner` through one canonical resolved path.
    #[inline]
    pub(super) fn exec_field_node(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        owner: Cand<T::Node>,
        field: FieldCode,
        kinds: KindSpec<'_>,
        anc: AncScope,
    ) -> Result<MatchFlow, WalkError> {
        let Cand::Node {
            node: owner_node,
            facts: owner_facts,
            ..
        } = owner
        else {
            return super::session::SessionStage { svc: self.svc }
                .finish_axis(axis, AxisStep::More);
        };
        let resolved = self.svc.tree.field_child(owner_node, field);
        self.exec_field_node_resolved(
            axis,
            FieldNodeResolved {
                owner_node,
                owner_kind: owner_facts.kind,
                field,
                resolved,
                kinds,
                anc,
            },
        )
    }

    /// Evaluate a semantic-edge target while replacing and restoring the tracked ancestor stack.
    fn exec_semantic_edge_tracked(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        node_base: usize,
        target: T::Node,
        target_facts: NodeFacts,
    ) -> Result<AxisStep, WalkError> {
        let saved_base = axis.run.step.base_ancestors;
        let tail_start = self.svc.state.anc_save.len();
        let tail_len = axis.run.step.extra_ancestors.len();
        if tail_len > 0 {
            self.svc
                .state
                .anc_save
                .extend_from_slice(axis.run.step.extra_ancestors);
            axis.run.step.extra_ancestors.clear();
        }
        let buf_len = self.svc.state.nodes_buf.len();
        for idx in node_base..buf_len {
            let Some(&anc_node) = self.svc.state.nodes_buf.get(idx) else {
                break;
            };
            axis.run.step.extra_ancestors.push(AncestorFrame {
                node: anc_node,
                kind: self.svc.tree.node_kind(anc_node),
            });
        }
        self.svc.state.truncate_nodes_buf(node_base);
        axis.sess.anc_delta = AncDelta::Truncated {
            saved_base_len: Count(saved_base.len()),
            ne: Count(0),
            tail_start: Count(tail_start),
            tail_len: Count(tail_len),
        };
        let saved_counts_pos = self.svc.state.save_anc_counts();
        axis.run.step.base_ancestors = &[];
        let init_res = cache::anc_counts_init_slice(
            &mut self.svc.state.anc_query_counts,
            axis.run.anc_count_queries,
            axis.run.step.extra_ancestors,
        );
        let res = match init_res {
            Ok(()) => super::session::SessionStage { svc: self.svc }.step_cand(
                axis,
                Cand::Node {
                    node: target,
                    facts: target_facts,
                    fi: Count(usize::MAX),
                },
            ),
            Err(err) => Err(err),
        };
        let restore_res = self.svc.state.restore_anc_counts(saved_counts_pos);
        axis.run.step.base_ancestors = saved_base;
        axis.run.step.extra_ancestors.clear();
        if tail_len > 0 {
            if let Some(restored) = self
                .svc
                .state
                .anc_save
                .get(tail_start..tail_start + tail_len)
            {
                axis.run.step.extra_ancestors.extend_from_slice(restored);
            }
            self.svc.state.truncate_anc_save(tail_start);
        }
        axis.sess.anc_delta = AncDelta::Unchanged;
        let step = res?;
        restore_res?;
        Ok(step)
    }

    /// Execute a semantic edge axis (`declaration`, `shadowed`) with optional negative memoization.
    pub(super) fn exec_semantic_edge(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        owner: Cand<T::Node>,
        data: &SemanticEdgeData,
    ) -> Result<MatchFlow, WalkError> {
        let Cand::Node {
            node: owner_node, ..
        } = owner
        else {
            return super::session::SessionStage { svc: self.svc }
                .finish_axis(axis, AxisStep::More);
        };
        let use_memo = data.memo_id != EdgeId(0) && self.svc.state.key_stack.is_empty();
        let track = if data.anc == AncScope::Track {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        let node_base = self.svc.state.nodes_buf.len();
        let probe_first =
            use_memo && track == Flag::Raised && !self.svc.state.sem_neg_memo.is_empty();
        let lookup = if probe_first || track == Flag::Lowered {
            self.svc.tree.semantic_edge(owner_node, data.edge)
        } else {
            self.svc.tree.semantic_edge_with_ancestors(
                owner_node,
                data.edge,
                &mut self.svc.state.nodes_buf,
            )
        };
        let NodeLookup::Found(target) = lookup else {
            self.svc.state.truncate_nodes_buf(node_base);
            return super::session::SessionStage { svc: self.svc }
                .finish_axis(axis, AxisStep::More);
        };
        let target_facts = self.svc.tree.node(target);
        if local::kind_spec_matches(KindSpec::General(&data.kinds), target_facts.kind)
            == Flag::Lowered
        {
            self.svc.state.truncate_nodes_buf(node_base);
            return super::session::SessionStage { svc: self.svc }
                .finish_axis(axis, AxisStep::More);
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
            && !self.svc.state.sem_neg_memo.is_empty()
            && self
                .svc
                .state
                .sem_neg_memo
                .get(&memo_key)
                .is_some_and(|&node_slot| {
                    self.svc.state.memo_node_matches(node_slot, target) == Flag::Raised
                })
        {
            self.svc.state.truncate_nodes_buf(node_base);
            return super::session::SessionStage { svc: self.svc }
                .finish_axis(axis, AxisStep::More);
        }
        if probe_first {
            let NodeLookup::Found(_) = self.svc.tree.semantic_edge_with_ancestors(
                owner_node,
                data.edge,
                &mut self.svc.state.nodes_buf,
            ) else {
                self.svc.state.truncate_nodes_buf(node_base);
                return super::session::SessionStage { svc: self.svc }
                    .finish_axis(axis, AxisStep::More);
            };
        }
        let step_res = if data.anc == AncScope::Track {
            self.exec_semantic_edge_tracked(axis, node_base, target, target_facts)?
        } else {
            self.svc.state.truncate_nodes_buf(node_base);
            super::session::SessionStage { svc: self.svc }.step_cand(
                axis,
                Cand::Node {
                    node: target,
                    facts: target_facts,
                    fi: Count(usize::MAX),
                },
            )?
        };
        if use_memo && axis.sess.has_hit() == Flag::Lowered {
            self.svc.state.maybe_evict_memos();
            let node_slot = self.svc.state.intern_memo_node(target)?;
            self.svc.state.sem_neg_memo.extend([(memo_key, node_slot)]);
        }
        super::session::SessionStage { svc: self.svc }.finish_axis(axis, step_res)
    }
}
