//! Field axis adapter and shared direct-item/token loading helpers.

use super::MatcherSessionService;
use super::local;
use super::super::interface::MatcherServicePort;
use super::super::types::{
    AncDelta, AxisSession, AxisStep, CachedDirectItem, Cand, MatchFlow, NodeStep, RootNode,
    RootTokenCache, VmRun,
};
use crate::direct_match::concepts::vm_ir::schema::{AncScope, KindSpec, SemanticEdgeData};
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{
    FieldChild, NodeLookup, TokenSelection, TokenSignificance,
};
use ryo_language::{Count, FieldCode, Flag};

impl<Owner: MatcherServicePort, T: SyntaxTreeServicePort> MatcherSessionService<'_, Owner, T> {
    pub(super) fn load_toks(
        &mut self,
        step: &NodeStep<'_, T::Node>,
        node: T::Node,
        selection: TokenSelection,
    ) -> Count {
        let base = self.state.toks_buf.len();
        if self.state.cache_root_tokens == RootTokenCache::Cache
            && step.extra_ancestors.is_empty()
            && self.state.root_node == RootNode::Bound(node)
        {
            if self.state.root_tokens_valid == Flag::Lowered {
                self.state.root_tokens.clear();
                self.tree
                    .tokens(node, TokenSelection::All, &mut self.state.root_tokens);
                self.state.root_tokens_valid = Flag::Raised;
            }
            for &tok in &self.state.root_tokens {
                if match selection {
                    TokenSelection::All => true,
                    TokenSelection::SignificantOnly => {
                        tok.significance == TokenSignificance::Significant
                    }
                    TokenSelection::Only(mask) => mask[tok.kind] == Flag::Raised,
                } {
                    self.state.toks_buf.push(tok);
                }
            }
            return Count(base);
        }
        self.tree.tokens(node, selection, &mut self.state.toks_buf);
        Count(base)
    }

    pub(super) fn collect_direct_into(
        &mut self,
        step: &NodeStep<'_, T::Node>,
        owner: T::Node,
        selection: TokenSelection,
        out: &mut Vec<CachedDirectItem<T::Node>>,
    ) {
        out.clear();
        let nb = self.state.nodes_buf.len();
        self.tree.children(owner, &mut self.state.nodes_buf);
        let tb = self.load_toks(step, owner, selection).0;
        let (nl, tl) = (
            self.state.nodes_buf.len() - nb,
            self.state.toks_buf.len() - tb,
        );
        out.reserve(nl + tl);
        let (mut ni, mut ti) = (0_usize, 0_usize);
        while ni < nl || ti < tl {
            if match (
                self.state.nodes_buf.get(nb + ni),
                self.state.toks_buf.get(tb + ti),
            ) {
                (Some(&n), Some(&t)) => self.tree.node(n).span.start <= t.span.start,
                (Some(_), None) => true,
                _ => false,
            } {
                let n = self.state.nodes_buf[nb + ni];
                out.push(CachedDirectItem::Node {
                    node: n,
                    facts: self.tree.node(n),
                    idx: Count(ni),
                });
                ni += 1;
            } else {
                out.push(CachedDirectItem::Token {
                    token: self.state.toks_buf[tb + ti],
                    idx: Count(ti),
                });
                ti += 1;
            }
        }
        self.state.nodes_buf.truncate(nb);
        self.state.toks_buf.truncate(tb);
    }

    #[inline]
    pub(super) fn exec_field_node(
        &mut self,
        run: &mut VmRun<'_, '_, T::Node>,
        owner: Cand<T::Node>,
        field: FieldCode,
        kinds: KindSpec<'_>,
        anc: AncScope,
        mut sess: AxisSession,
    ) -> Result<MatchFlow, WalkError> {
        let Cand::Node {
            node: on,
            facts: of,
            ..
        } = owner
        else {
            return self.finish_axis(run, sess, AxisStep::More);
        };
        if anc == AncScope::Track {
            sess.anc_delta = AncDelta::Pushed {
                saved_extra_len: Count(run.step.extra_ancestors.len()),
            };
            run.step.extra_ancestors.push(AncestorFrame {
                node: on,
                facts: of,
            });
        }
        let step_res = (|| -> Result<AxisStep, WalkError> {
            match self.tree.field_child(on, field) {
                FieldChild::Absent => Ok(AxisStep::More),
                FieldChild::Single(ch) => {
                    let cf = self.tree.node(ch);
                    if local::kind_spec_matches(kinds, cf.kind) == Flag::Raised {
                        self.step_cand(
                            run,
                            &mut sess,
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
                    let nb = self.state.nodes_buf.len();
                    self.tree
                        .field_children(on, field, &mut self.state.nodes_buf);
                    let ne = self.state.nodes_buf.len();
                    let mut res = AxisStep::More;
                    for i in nb..ne {
                        let ch = self.state.nodes_buf[i];
                        let cf = self.tree.node(ch);
                        if local::kind_spec_matches(kinds, cf.kind) == Flag::Lowered {
                            continue;
                        }
                        res = self.step_cand(
                            run,
                            &mut sess,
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
                    self.state.nodes_buf.truncate(nb);
                    Ok(res)
                }
            }
        })();
        if anc == AncScope::Track {
            run.step
                .extra_ancestors
                .truncate(run.step.extra_ancestors.len().saturating_sub(1));
        }
        self.finish_axis(run, sess, step_res?)
    }

    pub(super) fn exec_semantic_edge(
        &mut self,
        run: &mut VmRun<'_, '_, T::Node>,
        owner: Cand<T::Node>,
        data: &SemanticEdgeData,
        mut sess: AxisSession,
    ) -> Result<MatchFlow, WalkError> {
        let Cand::Node { node: on, .. } = owner else {
            return self.finish_axis(run, sess, AxisStep::More);
        };
        let track = if data.anc == AncScope::Track {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        let nb = self.state.nodes_buf.len();
        let lookup = self
            .tree
            .semantic_edge(on, data.edge, track, &mut self.state.nodes_buf);
        let NodeLookup::Found(target) = lookup else {
            self.state.nodes_buf.truncate(nb);
            return self.finish_axis(run, sess, AxisStep::More);
        };
        let tf = self.tree.node(target);
        if local::kind_spec_matches(KindSpec::General(&data.kinds), tf.kind) == Flag::Lowered {
            self.state.nodes_buf.truncate(nb);
            return self.finish_axis(run, sess, AxisStep::More);
        }
        let step_res = if data.anc == AncScope::Track {
            let sb = run.step.base_ancestors;
            let tail_start = self.state.anc_save.len();
            let tail_len = run.step.extra_ancestors.len();
            if tail_len > 0 {
                self.state
                    .anc_save
                    .extend_from_slice(&run.step.extra_ancestors);
                run.step.extra_ancestors.clear();
            }
            for i in nb..self.state.nodes_buf.len() {
                let an = self.state.nodes_buf[i];
                run.step.extra_ancestors.push(AncestorFrame {
                    node: an,
                    facts: self.tree.node(an),
                });
            }
            self.state.nodes_buf.truncate(nb);
            sess.anc_delta = AncDelta::Truncated {
                saved_base_len: Count(sb.len()),
                ne: Count(0),
                tail_start: Count(tail_start),
                tail_len: Count(tail_len),
            };
            run.step.base_ancestors = &[];
            let res = self.step_cand(
                run,
                &mut sess,
                Cand::Node {
                    node: target,
                    facts: tf,
                    fi: Count(usize::MAX),
                },
            );
            run.step.base_ancestors = sb;
            run.step.extra_ancestors.clear();
            if tail_len > 0 {
                run.step.extra_ancestors.extend_from_slice(
                    &self.state.anc_save[tail_start..tail_start + tail_len],
                );
                self.state.anc_save.truncate(tail_start);
            }
            sess.anc_delta = AncDelta::Unchanged;
            res?
        } else {
            self.state.nodes_buf.truncate(nb);
            self.step_cand(
                run,
                &mut sess,
                Cand::Node {
                    node: target,
                    facts: tf,
                    fi: Count(usize::MAX),
                },
            )?
        };
        self.finish_axis(run, sess, step_res)
    }
}
