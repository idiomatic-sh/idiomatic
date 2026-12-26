//! Descendant (`contains`) axis adapter with grammar `skip_mask`, `Outside` stops, and needle pre-filters.

use super::MatcherSessionService;
use super::local;
use super::super::constants::UNRESOLVED_FI;
use super::super::interface::MatcherServicePort;
use super::super::types::{
    AncDelta, AxisSession, AxisStep, Cand, DescCtx, DescRootStep, MatchFlow, SlotLookup, VmRun,
};
use crate::direct_match::concepts::vm_ir::schema::{DescAxisData, NeedleSlot, SlotTarget};
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{NodeFacts, TokenSelection};
use ryo_language::{ByteSpan, Count, Flag};
use ryo_plan::pattern_plan::types::MatchElement;

impl<Owner: MatcherServicePort, T: SyntaxTreeServicePort> MatcherSessionService<'_, Owner, T> {
    fn desc_dfs(
        &mut self,
        run: &mut VmRun<'_, '_, T::Node>,
        node: T::Node,
        facts: NodeFacts,
        step_kind: DescRootStep,
        dctx: DescCtx<'_>,
        sess: &mut AxisSession,
    ) -> Result<AxisStep, WalkError> {
        if step_kind == DescRootStep::Nested {
            if dctx.stops.contains(&facts.kind) {
                return Ok(AxisStep::More);
            }
            if dctx.element != MatchElement::Token
                && local::kind_filter_matches(dctx.kinds, facts.kind) == Flag::Raised
            {
                let r = self.step_cand(
                    run,
                    sess,
                    Cand::Node {
                        node,
                        facts,
                        fi: UNRESOLVED_FI,
                    },
                )?;
                if r != AxisStep::More {
                    return Ok(r);
                }
            }
            if dctx.element == MatchElement::Node
                && dctx.skip_mask[facts.kind] == Flag::Raised
            {
                return Ok(AxisStep::More);
            }
        }
        let owner_frame = AncestorFrame { node, facts };
        run.step.extra_ancestors.push(owner_frame);
        let res = (|| -> Result<AxisStep, WalkError> {
            if dctx.element != MatchElement::Node {
                let tb = self.load_toks(run.step, node, dctx.selection).0;
                let te = self.state.toks_buf.len();
                for i in tb..te {
                    let tok = self.state.toks_buf[i];
                    if local::kind_filter_matches(dctx.kinds, tok.kind) == Flag::Lowered {
                        continue;
                    }
                    let r = self.step_cand(
                        run,
                        sess,
                        Cand::Token {
                            owner: owner_frame,
                            token: tok,
                            fi: Count(i - tb),
                            pos: Count(i - tb),
                        },
                    )?;
                    if r != AxisStep::More {
                        self.state.toks_buf.truncate(tb);
                        return Ok(r);
                    }
                }
                self.state.toks_buf.truncate(tb);
            }
            let nb = self.state.nodes_buf.len();
            self.tree.children(node, &mut self.state.nodes_buf);
            let ne = self.state.nodes_buf.len();
            for i in nb..ne {
                let ch = self.state.nodes_buf[i];
                let cf = self.tree.node(ch);
                let r = self.desc_dfs(run, ch, cf, DescRootStep::Nested, dctx, sess)?;
                if r != AxisStep::More {
                    self.state.nodes_buf.truncate(nb);
                    return Ok(r);
                }
            }
            self.state.nodes_buf.truncate(nb);
            Ok(AxisStep::More)
        })();
        run.step
            .extra_ancestors
            .truncate(run.step.extra_ancestors.len().saturating_sub(1));
        res
    }

    pub(super) fn exec_desc_axis(
        &mut self,
        run: &mut VmRun<'_, '_, T::Node>,
        owner: Cand<T::Node>,
        spec: &DescAxisData,
        mut sess: AxisSession,
    ) -> Result<MatchFlow, WalkError> {
        let Cand::Node { node, facts, .. } = owner else {
            return self.finish_axis(run, sess, AxisStep::More);
        };
        if let NeedleSlot::At(idx) = spec.needles_idx
            && local::needles_ok(
                &run.prog.needles[usize::from(idx)],
                local::slice_of(run.step.source, facts.span)?,
            ) == Flag::Lowered
        {
            return self.finish_axis(run, sess, AxisStep::More);
        }
        if let SlotTarget::Slot(slot) = spec.dyn_needle_slot
            && let SlotLookup::Found(bound) = self.state.find_slot(slot)
        {
            let needle = local::slice_of(
                run.step.source,
                ByteSpan {
                    start: bound.start,
                    end: bound.end,
                },
            )?;
            if !needle.0.is_empty()
                && memchr::memmem::find(local::slice_of(run.step.source, facts.span)?.0, needle.0)
                    .is_none()
            {
                return self.finish_axis(run, sess, AxisStep::More);
            }
        }
        let selection = TokenSelection::from(&spec.tok_scope);
        let dctx = DescCtx {
            element: spec.element,
            kinds: &spec.kinds,
            selection,
            stops: &spec.stops,
            skip_mask: *spec.skip_mask,
        };
        sess.anc_delta = AncDelta::Pushed {
            saved_extra_len: Count(run.step.extra_ancestors.len()),
        };
        let r = self.desc_dfs(run, node, facts, DescRootStep::Root, dctx, &mut sess)?;
        self.finish_axis(run, sess, r)
    }
}
