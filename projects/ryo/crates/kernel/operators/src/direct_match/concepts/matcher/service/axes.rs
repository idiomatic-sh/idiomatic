//! Field axis adapter and shared direct-item/token loading helpers.

use super::super::constants::UNRESOLVED_FI;
use super::super::interface::MatcherServicePort;
use super::super::schema::{AncDelta, AxisStep, EdgeNodeKey, MatchFlow, RootNode, RootTokenState};
use super::super::types::{AxisEval, CachedDirectItem, Cand, NodeStep, RootTokenCache};
use super::{
    ChildNodeItem, FieldNodeResolved, MatcherSessionService, anc_counts, local, sib_cache,
};
use crate::direct_match::concepts::vm_ir::schema::{AncScope, EdgeId, KindSpec};
use crate::direct_match::concepts::vm_ops::schema::{DirectItemsGranularity, SemanticEdgeData};
use crate::direct_match::schema::NodeIdentity;
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{
    FieldChild, NodeFacts, NodeLookup, TokenSelection, TokenSignificance,
};
use ryo_language::{Count, FieldCode, Flag};

impl<Owner, T> MatcherSessionService<'_, Owner, T>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    /// Load direct lexical tokens of `node` into `self.state.toks_buf`, returning the start offset.
    pub(super) fn load_toks(
        &mut self,
        step: &NodeStep<'_, T::Node>,
        node: T::Node,
        selection: TokenSelection,
    ) -> Count {
        let base = self.state.toks_buf.0.len();
        if self.state.cache_root_tokens == RootTokenCache::Cache
            && step.extra_ancestors.is_empty()
            && self.state.root_node == RootNode::Bound(node)
        {
            match self.state.root_tokens_state {
                RootTokenState::Empty => {
                    self.state.clear_root_tokens();
                    self.tree
                        .tokens(node, selection, &mut self.state.root_tokens);
                    self.state.root_tokens_state = RootTokenState::Cached(selection);
                    self.state
                        .toks_buf
                        .0
                        .extend_from_slice(&self.state.root_tokens.0);
                    return Count(base);
                }
                RootTokenState::Cached(cached) if cached == selection => {
                    self.state
                        .toks_buf
                        .0
                        .extend_from_slice(&self.state.root_tokens.0);
                    return Count(base);
                }
                RootTokenState::Cached(TokenSelection::All) => {
                    for &tok in &self.state.root_tokens.0 {
                        let keep = match selection {
                            TokenSelection::All => true,
                            TokenSelection::SignificantOnly => {
                                tok.significance == TokenSignificance::Significant
                            }
                            TokenSelection::Only(mask) => mask[tok.kind] == Flag::Raised,
                        };
                        if keep {
                            self.state.toks_buf.0.push(tok);
                        }
                    }
                    return Count(base);
                }
                RootTokenState::Cached(
                    TokenSelection::SignificantOnly | TokenSelection::Only(_),
                ) => {}
            }
        }
        self.tree.tokens(node, selection, &mut self.state.toks_buf);
        Count(base)
    }

    /// Merge direct child AST nodes and lexical tokens of `owner` into `direct_items.slots[evict].active.items`.
    pub(super) fn collect_direct_into_slot(
        &mut self,
        step: &NodeStep<'_, T::Node>,
        owner: T::Node,
        evict: Count,
    ) {
        let node_base = Count(self.state.nodes_buf.0.len());
        self.tree.children(owner, &mut self.state.nodes_buf);
        let view = self
            .state
            .direct_items
            .slots
            .get(evict.0)
            .map(|slot| slot.active.granularity);
        let tok_base = match view {
            Some(DirectItemsGranularity::AllTokens) => {
                self.load_toks(step, owner, TokenSelection::All)
            }
            Some(DirectItemsGranularity::SignificantTokens) => {
                self.load_toks(step, owner, TokenSelection::SignificantOnly)
            }
            Some(DirectItemsGranularity::NodesOnly) | None => Count(self.state.toks_buf.0.len()),
        };
        self.state.clear_field_counts();
        if let Some(slot) = self.state.direct_items.slots.get_mut(evict.0)
            && let Some(nodes) = self.state.nodes_buf.0.get(node_base.0..)
            && let Some(tokens) = self.state.toks_buf.0.get(tok_base.0..)
        {
            let items = &mut slot.active.items;
            items.reserve(nodes.len() + tokens.len());
            let mut remaining = tokens.iter().copied().enumerate().peekable();
            // Keep one fact record at the head of the node stream. Long runs
            // of intervening tokens never demand another read of that node.
            let mut children = nodes.iter().map(|&node| ChildNodeItem {
                node,
                facts: self.tree.node(node),
            });
            let mut pending = children.next();
            while let Some(item) = pending {
                if let Some((idx, token)) =
                    remaining.next_if(|(_, tok)| tok.span.start < item.facts.span.start)
                {
                    items.push(sib_cache::direct_item_token_after(items, token, Count(idx)));
                    continue;
                }
                let entry = self
                    .state
                    .field_counts
                    .entry(item.facts.field)
                    .or_insert(Count(0));
                let field_idx = *entry;
                entry.0 += 1;
                items.push(CachedDirectItem::Node {
                    node: item.node,
                    facts: item.facts,
                    idx: field_idx,
                });
                pending = children.next();
            }
            for (idx, token) in remaining {
                items.push(sib_cache::direct_item_token_after(items, token, Count(idx)));
            }
        }
        self.state.truncate_nodes_buf(node_base);
        self.state.truncate_toks_buf(tok_base);
    }

    /// Step all children of a multi-valued field on `req.owner_node`.
    fn exec_field_node_multiple(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        req: FieldNodeResolved<'_, T::Node>,
    ) -> Result<AxisStep, WalkError> {
        let node_base = Count(self.state.nodes_buf.0.len());
        self.tree
            .field_children(req.owner_node, req.field, &mut self.state.nodes_buf);
        let node_end = self.state.nodes_buf.0.len();
        if node_base.0 == node_end {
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
            anc_counts::anc_counts_add_kind(
                &mut self.state.anc_query_counts,
                axis.run.anc_count_queries,
                req.owner_kind,
            )?;
        }
        let mut res = Ok(AxisStep::More);
        for idx in node_base.0..node_end {
            let Some(&child) = self.state.nodes_buf.0.get(idx) else {
                break;
            };
            let child_kind = self.tree.node_kind(child);
            if local::kind_spec_matches(req.kinds, child_kind) == Flag::Lowered {
                continue;
            }
            let child_facts = self.tree.node(child);
            match self.step_cand(
                axis,
                Cand::Node {
                    node: child,
                    facts: child_facts,
                    fi: Count(idx - node_base.0),
                },
            ) {
                Ok(AxisStep::More) => {}
                other => {
                    res = other;
                    break;
                }
            }
        }
        self.state.truncate_nodes_buf(node_base);
        if req.anc == AncScope::Track {
            axis.run
                .step
                .extra_ancestors
                .truncate(axis.run.step.extra_ancestors.len().saturating_sub(1));
            let sub_res = anc_counts::anc_counts_sub_kind(
                &mut self.state.anc_query_counts,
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
                let child_kind = self.tree.node_kind(child);
                if local::kind_spec_matches(req.kinds, child_kind) == Flag::Raised {
                    if req.anc == AncScope::Track {
                        axis.sess.anc_delta = AncDelta::Pushed {
                            saved_extra_len: Count(axis.run.step.extra_ancestors.len()),
                        };
                        axis.run.step.extra_ancestors.push(AncestorFrame {
                            node: req.owner_node,
                            kind: req.owner_kind,
                        });
                        anc_counts::anc_counts_add_kind(
                            &mut self.state.anc_query_counts,
                            axis.run.anc_count_queries,
                            req.owner_kind,
                        )?;
                    }
                    let child_facts = self.tree.node(child);
                    let res = self.step_cand(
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
                        let sub_res = anc_counts::anc_counts_sub_kind(
                            &mut self.state.anc_query_counts,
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
        self.finish_axis(axis, step_res?)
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
            return self.finish_axis(axis, AxisStep::More);
        };
        let resolved = self.tree.field_child(owner_node, field);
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
        node_base: Count,
        target: T::Node,
        target_facts: NodeFacts,
    ) -> Result<AxisStep, WalkError> {
        let saved_base = axis.run.step.base_ancestors;
        let tail_start = Count(self.state.anc_save.len());
        let tail_len = axis.run.step.extra_ancestors.len();
        if tail_len > 0 {
            self.state
                .anc_save
                .extend_from_slice(axis.run.step.extra_ancestors);
            axis.run.step.extra_ancestors.clear();
        }
        let buf_len = self.state.nodes_buf.0.len();
        for idx in node_base.0..buf_len {
            let Some(&anc_node) = self.state.nodes_buf.0.get(idx) else {
                break;
            };
            axis.run.step.extra_ancestors.push(AncestorFrame {
                node: anc_node,
                kind: self.tree.node_kind(anc_node),
            });
        }
        self.state.truncate_nodes_buf(node_base);
        axis.sess.anc_delta = AncDelta::Truncated {
            saved_base_len: Count(saved_base.len()),
            ne: Count(0),
            tail_start,
            tail_len: Count(tail_len),
        };
        let saved_counts_pos = self.state.save_anc_counts();
        axis.run.step.base_ancestors = &[];
        let init_res = anc_counts::anc_counts_init_slice(
            &mut self.state.anc_query_counts,
            axis.run.anc_count_queries,
            axis.run.step.extra_ancestors,
        );
        let res = match init_res {
            Ok(()) => self.step_cand(
                axis,
                Cand::Node {
                    node: target,
                    facts: target_facts,
                    fi: UNRESOLVED_FI,
                },
            ),
            Err(err) => Err(err),
        };
        let restore_res = self.state.restore_anc_counts(saved_counts_pos);
        axis.run.step.base_ancestors = saved_base;
        axis.run.step.extra_ancestors.clear();
        if tail_len > 0 {
            if let Some(restored) = self
                .state
                .anc_save
                .get(tail_start.0..tail_start.0 + tail_len)
            {
                axis.run.step.extra_ancestors.extend_from_slice(restored);
            }
            self.state.truncate_anc_save(tail_start);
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
            return self.finish_axis(axis, AxisStep::More);
        };
        let use_memo = data.memo_id != EdgeId(0) && self.state.key_stack.is_empty();
        let track = if data.anc == AncScope::Track {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        let node_base = Count(self.state.nodes_buf.0.len());
        let probe_first = use_memo && track == Flag::Raised && !self.state.sem_neg_memo.is_empty();
        let lookup = if probe_first || track == Flag::Lowered {
            self.tree.semantic_edge(owner_node, data.edge)
        } else {
            self.tree
                .semantic_edge_with_ancestors(owner_node, data.edge, &mut self.state.nodes_buf)
        };
        let NodeLookup::Found(target) = lookup else {
            self.state.truncate_nodes_buf(node_base);
            return self.finish_axis(axis, AxisStep::More);
        };
        let target_facts = self.tree.node(target);
        if local::kind_spec_matches(KindSpec::General(&data.kinds), target_facts.kind)
            == Flag::Lowered
        {
            self.state.truncate_nodes_buf(node_base);
            return self.finish_axis(axis, AxisStep::More);
        }
        let memo_key = EdgeNodeKey {
            edge: data.memo_id,
            node: NodeIdentity {
                start: target_facts.span.start,
                end: target_facts.span.end,
                kind: target_facts.kind,
            },
        };
        if use_memo
            && !self.state.sem_neg_memo.is_empty()
            && self
                .state
                .sem_neg_memo
                .get(&memo_key)
                .is_some_and(|&node_slot| {
                    self.state.memo_node_matches(node_slot, target) == Flag::Raised
                })
        {
            self.state.truncate_nodes_buf(node_base);
            return self.finish_axis(axis, AxisStep::More);
        }
        if probe_first {
            let NodeLookup::Found(_) = self.tree.semantic_edge_with_ancestors(
                owner_node,
                data.edge,
                &mut self.state.nodes_buf,
            ) else {
                self.state.truncate_nodes_buf(node_base);
                return self.finish_axis(axis, AxisStep::More);
            };
        }
        let step_res = if data.anc == AncScope::Track {
            self.exec_semantic_edge_tracked(axis, node_base, target, target_facts)?
        } else {
            self.state.truncate_nodes_buf(node_base);
            self.step_cand(
                axis,
                Cand::Node {
                    node: target,
                    facts: target_facts,
                    fi: UNRESOLVED_FI,
                },
            )?
        };
        if use_memo && axis.sess.has_hit() == Flag::Lowered {
            self.state.maybe_evict_memos();
            let node_slot = self.state.intern_memo_node(target)?;
            self.state.sem_neg_memo.extend([(memo_key, node_slot)]);
        }
        self.finish_axis(axis, step_res)
    }
}
