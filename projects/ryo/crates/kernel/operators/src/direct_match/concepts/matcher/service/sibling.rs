//! Unkeyed sibling axis navigation (`after`, `before`, `prev`, `prior`, `next`, `leading`).

use super::MatcherSessionService;
use super::local;
use super::super::constants::DIRECT_ITEMS_SLOTS;
use super::super::interface::MatcherServicePort;
use super::super::types::{
    AxisSession, AxisStep, CachedDirectItem, Cand, CandFound, DirectItemsMode, MatchFlow,
    NodeStep, RootNode, VmRun,
};
use crate::direct_match::concepts::vm_ir::schema::{AncScope, AxisExec, SibAxisData, SibKeyMode};
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::TokenSelection;
use ryo_language::{Count, Flag};
use ryo_plan::pattern_plan::types::{MatchElement, Navigation};
use std::mem;

impl<Owner: MatcherServicePort, T: SyntaxTreeServicePort> MatcherSessionService<'_, Owner, T> {
    fn ensure_direct_items(
        &mut self,
        step: &NodeStep<'_, T::Node>,
        parent_node: T::Node,
        needed_mode: DirectItemsMode,
    ) -> Count {
        if let Some(i) = self.state.direct_items.slots.iter().position(|s| {
            s.owner == RootNode::Bound(parent_node)
                && s.mode.satisfies(needed_mode) == Flag::Raised
        }) {
            return Count(i);
        }
        let evict = self
            .state
            .direct_items
            .slots
            .iter()
            .position(|s| s.owner == RootNode::Bound(parent_node))
            .unwrap_or_else(|| {
                let idx = self.state.direct_items.next_evict.0;
                self.state.direct_items.next_evict = Count((idx + 1) % DIRECT_ITEMS_SLOTS);
                idx
            });
        let mut items = mem::take(&mut self.state.direct_items.slots[evict].items);
        self.state.direct_items.slots[evict].owner = RootNode::Unset;
        match needed_mode {
            DirectItemsMode::AllTokens => {
                self.collect_direct_into(step, parent_node, TokenSelection::All, &mut items);
            }
            DirectItemsMode::SignificantTokens => {
                self.collect_direct_into(
                    step,
                    parent_node,
                    TokenSelection::SignificantOnly,
                    &mut items,
                );
            }
            DirectItemsMode::NodesOnly => {
                let nb = self.state.nodes_buf.len();
                self.tree.children(parent_node, &mut self.state.nodes_buf);
                items.clear();
                items.reserve(self.state.nodes_buf.len() - nb);
                for (i, &n) in self.state.nodes_buf[nb..].iter().enumerate() {
                    items.push(CachedDirectItem::Node {
                        node: n,
                        facts: self.tree.node(n),
                        idx: Count(i),
                    });
                }
                self.state.nodes_buf.truncate(nb);
            }
        }
        let sorted = items
            .windows(2)
            .all(|w| w[0].start_offset() <= w[1].start_offset());
        let sl = &mut self.state.direct_items.slots[evict];
        sl.owner = RootNode::Bound(parent_node);
        sl.mode = needed_mode;
        sl.sorted_by_start = if sorted { Flag::Raised } else { Flag::Lowered };
        sl.items = items;
        Count(evict)
    }

    pub(super) fn exec_sibling_axis(
        &mut self,
        run: &mut VmRun<'_, '_, T::Node>,
        owner: Cand<T::Node>,
        spec: &SibAxisData,
        mut sess: AxisSession,
    ) -> Result<MatchFlow, WalkError> {
        if spec.element == MatchElement::Line {
            let target = match (owner, spec.nav) {
                (Cand::Token { owner: parent, pos, .. }, Navigation::Prev) => {
                    pos.0.checked_sub(1).and_then(|idx| {
                        run.step.line_tokens.get(idx).copied().map(|tok| {
                            Cand::Token {
                                owner: parent,
                                token: tok,
                                fi: Count(idx),
                                pos: Count(idx),
                            }
                        })
                    })
                }
                (Cand::Token { owner: parent, pos, .. }, Navigation::Next) => {
                    let idx = pos.0 + 1;
                    run.step.line_tokens.get(idx).copied().map(|tok| {
                        Cand::Token {
                            owner: parent,
                            token: tok,
                            fi: Count(idx),
                            pos: Count(idx),
                        }
                    })
                }
                _ => None,
            };
            let r = if let Some(cand) = target {
                self.step_cand(run, &mut sess, cand)?
            } else {
                AxisStep::More
            };
            return self.finish_axis(run, sess, r);
        }
        let is_child_nav = matches!(spec.nav, Navigation::Field(_) | Navigation::Child);
        let Some(parent) = (if is_child_nav {
            match owner {
                Cand::Node { node, facts, .. } => Some(AncestorFrame { node, facts }),
                Cand::Token { .. } => None,
            }
        } else {
            match owner {
                Cand::Token { owner: t, .. } => Some(t),
                Cand::Node { .. } => run
                    .step
                    .extra_ancestors
                    .last()
                    .or_else(|| run.step.base_ancestors.last())
                    .copied(),
            }
        }) else {
            return self.finish_axis(run, sess, AxisStep::More);
        };
        let needed_mode = if is_child_nav {
            DirectItemsMode::NodesOnly
        } else if matches!(
            spec.nav,
            Navigation::Prev | Navigation::Next | Navigation::Leading
        ) || (spec.element != MatchElement::Node && spec.nav != Navigation::Prior)
        {
            DirectItemsMode::AllTokens
        } else if spec.nav == Navigation::Prior {
            DirectItemsMode::SignificantTokens
        } else if matches!(owner, Cand::Token { .. }) {
            DirectItemsMode::AllTokens
        } else {
            DirectItemsMode::NodesOnly
        };
        let sidx = self.ensure_direct_items(run.step, parent.node, needed_mode);
        if is_child_nav {
            if spec.anc == AncScope::Track {
                run.step.extra_ancestors.push(parent);
            }
            let res = self.eval_keyed(run, parent, sidx, Count(0), spec, sess);
            if spec.anc == AncScope::Track {
                let popped = run.step.extra_ancestors.pop();
                debug_assert!(popped.is_some());
            }
            return res;
        }
        let (pos, len) = {
            let sl = &self.state.direct_items.slots[sidx.0];
            let items = &sl.items;
            let matches_owner = |it: CachedDirectItem<T::Node>| match (it, owner) {
                (CachedDirectItem::Node { node: a, .. }, Cand::Node { node: b, .. }) => a == b,
                (
                    CachedDirectItem::Token { token: a, idx: ai },
                    Cand::Token {
                        token: b, pos: tp, ..
                    },
                ) => {
                    a.span == b.span
                        && a.kind == b.kind
                        && (a.span.start < a.span.end || ai == tp)
                }
                _ => false,
            };
            let found = if sl.sorted_by_start == Flag::Raised {
                let start = owner.span().start;
                let lo = items.partition_point(|it| it.start_offset() < start);
                items[lo..]
                    .iter()
                    .take_while(|it| it.start_offset() == start)
                    .position(|&it| matches_owner(it))
                    .map(|off| lo + off)
            } else {
                items.iter().position(|&it| matches_owner(it))
            };
            let Some(p) = found else {
                return self.finish_axis(run, sess, AxisStep::More);
            };
            (p, items.len())
        };
        if (spec.nav == Navigation::After && pos == 0)
            || (spec.nav == Navigation::Before && pos + 1 >= len)
        {
            return self.finish_axis(run, sess, AxisStep::More);
        }
        if matches!(spec.nav, Navigation::After | Navigation::Before)
            && !matches!(spec.key_mode, SibKeyMode::Unkeyed)
        {
            return self.eval_keyed(run, parent, sidx, Count(pos), spec, sess);
        }
        if matches!(
            spec.nav,
            Navigation::Prev | Navigation::Next | Navigation::Prior
        ) {
            let one = match spec.nav {
                Navigation::Prev => pos
                    .checked_sub(1)
                    .map(|i| self.state.direct_items.slots[sidx.0].items[i]),
                Navigation::Next => self.state.direct_items.slots[sidx.0].items.get(pos + 1).copied(),
                _ => {
                    let it = &self.state.direct_items.slots[sidx.0].items;
                    (0..pos)
                        .rev()
                        .find(|&i| it[i].is_significant() == Flag::Raised)
                        .map(|i| it[i])
                }
            };
            let r = if let Some(it) = one
                && let CandFound::Found(c) = it.into_cand(parent, spec.element)
                && local::cand_matches_kind(c, &spec.kinds) == Flag::Raised
            {
                self.step_cand(run, &mut sess, c)?
            } else {
                AxisStep::More
            };
            return self.finish_axis(run, sess, r);
        }
        if sess.exec() == AxisExec::CollectLast
            && matches!(spec.nav, Navigation::After | Navigation::Before)
        {
            let (lo, mut cursor) = match spec.nav {
                Navigation::After => (0_usize, pos),
                Navigation::Before => (pos + 1, len),
                _ => (0_usize, 0_usize),
            };
            let mut cur_sidx = sidx;
            let mut step_res = AxisStep::More;
            while cursor > lo {
                cursor -= 1;
                if self.state.direct_items.slots[cur_sidx.0].owner != RootNode::Bound(parent.node)
                    || self.state.direct_items.slots[cur_sidx.0]
                        .mode
                        .satisfies(needed_mode)
                        == Flag::Lowered
                {
                    cur_sidx = self.ensure_direct_items(run.step, parent.node, needed_mode);
                }
                let Some(&it) = self.state.direct_items.slots[cur_sidx.0].items.get(cursor) else {
                    break;
                };
                if let CandFound::Found(c) = it.into_cand(parent, spec.element)
                    && local::cand_matches_kind(c, &spec.kinds) == Flag::Raised
                {
                    step_res = self.step_cand(run, &mut sess, c)?;
                    if step_res != AxisStep::More || sess.has_hit() == Flag::Raised {
                        break;
                    }
                }
            }
            return self.finish_axis(run, sess, step_res);
        }
        let base = self.state.sib_scratch.len();
        {
            let it = &self.state.direct_items.slots[sidx.0].items;
            let sub = match spec.nav {
                Navigation::After => &it[..pos],
                Navigation::Before => &it[pos + 1..],
                _ => {
                    let mut lo = pos;
                    while lo > 0 && it[lo - 1].is_significant() == Flag::Lowered {
                        lo -= 1;
                    }
                    &it[lo..pos]
                }
            };
            self.state.sib_scratch.extend_from_slice(sub);
        }
        let end = self.state.sib_scratch.len();
        let mut step_res = AxisStep::More;
        for i in base..end {
            let it = self.state.sib_scratch[i];
            if let CandFound::Found(c) = it.into_cand(parent, spec.element)
                && local::cand_matches_kind(c, &spec.kinds) == Flag::Raised
            {
                step_res = self.step_cand(run, &mut sess, c)?;
                if step_res != AxisStep::More {
                    break;
                }
            }
        }
        self.state.sib_scratch.truncate(base);
        self.finish_axis(run, sess, step_res)
    }
}
