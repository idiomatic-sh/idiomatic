//! Preorder visitor lifecycle and scoped ancestor guard evaluation helpers for `WalkPassSessionService`.

use super::super::constants::{
    HIT_SLAB_FLUSH_ANC_CAP, HIT_SLAB_FLUSH_BINDINGS_CAP, HIT_SLAB_FLUSH_HEADERS_CAP,
    HIT_SLAB_FLUSH_THRESHOLD,
};
use super::super::interface::{WalkPassServicePort, WalkPassSessionServicePort};
use super::super::types::{
    EnterGuardStep, EnterStep, GuardId, SpatialSpan, TokenSpanMatch, WalkBalanceState,
};
use super::{WalkPassSessionService, guards, lines, local_helpers, post_walk};
use crate::direct_match::concepts::decision_dag::interface::DecisionDagSessionServicePort;
use crate::direct_match::concepts::matched_hits::schema::MatchedHits;
use crate::direct_match::concepts::matcher::interface::MatcherSessionServicePort;
use crate::direct_match::concepts::matcher::types::{NodeStep, RootTokenCache, VmMatchTarget};
use crate::direct_match::concepts::screener::constants::{KF_ACTIVE, KF_DESCEND};
use crate::direct_match::concepts::screener::interface::ScreenerServicePort as _;
use crate::direct_match::concepts::vm_ir::schema::ClauseId;
use instrumentation::{Instruments as _, PointName};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{NodeFacts, NodeInterest, WalkDecision};
use ryo_language::{Count, Flag, KindBits};

impl<
    Owner: WalkPassServicePort,
    T: SyntaxTreeServicePort,
    MS: MatcherSessionServicePort<T::Node>,
    TDS: DecisionDagSessionServicePort<T::Node>,
    F: FnMut(&mut MatchedHits<T::Node>) -> Result<(), WalkError>,
> WalkPassSessionService<'_, '_, Owner, T, MS, TDS, F>
where
    Self: WalkPassSessionServicePort<T::Node>,
{
    /// Compute structural preorder interest for `kind` ignoring token-root overrides.
    #[inline]
    pub(super) fn compute_structural_interest(&self, kind: KindBits) -> NodeInterest {
        if self.input.is_profiled() == Flag::Raised
            || (self.state.has_spatial == Flag::Raised
                && self.state.active_spatial_mask[kind] == Flag::Raised)
            || (self.state.live_guards_mask.0 != 0
                && self.state.guard_trigger_mask[kind] == Flag::Raised)
        {
            return NodeInterest::Visit;
        }
        let kf = post_walk::kind_flag(
            self.owner.screener().active_view(&self.scratch.screener),
            self.owner.screener().file_flags(&self.scratch.screener),
            kind,
        );
        if (kf.0 & (KF_ACTIVE | KF_DESCEND)) == 0 {
            NodeInterest::SkipSubtree
        } else if self.state.exclude_span_pruned == Flag::Raised {
            NodeInterest::Visit
        } else if (kf.0 & KF_ACTIVE) == 0 {
            if self.state.needs_ancestors == Flag::Lowered {
                NodeInterest::DescendOnly
            } else {
                NodeInterest::AncestorsOnly
            }
        } else {
            NodeInterest::Visit
        }
    }

    /// Execute active node admission, spatial capture, and `visit_active` before scoped guards.
    #[inline]
    pub(super) fn enter_before_guards(
        &mut self,
        node: T::Node,
        facts: NodeFacts,
    ) -> Result<EnterStep, WalkError> {
        if self.state.balance == WalkBalanceState::Corrupted {
            return Err(WalkError::Library);
        }
        if self.state.exclude_span_pruned == Flag::Raised
            && lines::span_contains_any_tok(
                facts.span,
                self.owner
                    .screener()
                    .active_view(&self.scratch.screener)
                    .exclude_hit_spans,
            ) == Flag::Lowered
        {
            return Ok(EnterStep::SkipSubtree);
        }
        if self.state.has_spatial == Flag::Raised
            && self.state.active_spatial_mask[facts.kind] == Flag::Raised
        {
            self.scratch.spatial_spans.push(SpatialSpan {
                kind: facts.kind,
                span: facts.span,
            });
        }
        let kidx = Count(usize::from(u16::from(facts.kind)));
        let kf = post_walk::kind_flag(
            self.owner.screener().active_view(&self.scratch.screener),
            self.owner.screener().file_flags(&self.scratch.screener),
            facts.kind,
        );
        let (mut chk_t, mut pruned_here) = (TokenSpanMatch::None, Flag::Lowered);
        if self.state.token_plan.check_tokens == Flag::Raised
            && self.state.token_pruned_depth.0 == 0
        {
            let active = self.owner.screener().active_view(&self.scratch.screener);
            if lines::span_contains_any_tok(facts.span, active.active_tok_spans) == Flag::Raised {
                chk_t = TokenSpanMatch::Overlaps;
            } else {
                pruned_here = Flag::Raised;
            }
        }
        let eval_tok = if chk_t == TokenSpanMatch::Overlaps
            && (self.state.token_plan.all_owners_eligible == Flag::Raised
                || self.state.token_plan.owner_kind_mask[facts.kind] == Flag::Raised)
        {
            TokenSpanMatch::Overlaps
        } else {
            TokenSpanMatch::None
        };
        if self.input.is_profiled() == Flag::Raised
            || (kf.0 & KF_ACTIVE) != 0
            || eval_tok == TokenSpanMatch::Overlaps
        {
            self.visit_active(
                node,
                facts,
                kidx,
                kf,
                lines::classify_dispatch(kf, eval_tok),
            )?;
        }
        if (kf.0 & KF_DESCEND) == 0
            && chk_t != TokenSpanMatch::Overlaps
            && self.input.is_profiled() != Flag::Raised
        {
            if self.state.pass_headers.len() >= HIT_SLAB_FLUSH_THRESHOLD {
                let mut chunk = self.state.take_pass_hits();
                let res = (self.on_chunk)(&mut chunk);
                local_helpers::clear_matched_hits_bounded(
                    &mut chunk,
                    Count(HIT_SLAB_FLUSH_HEADERS_CAP),
                    Count(HIT_SLAB_FLUSH_BINDINGS_CAP),
                    Count(HIT_SLAB_FLUSH_ANC_CAP),
                );
                self.state.put_pass_hits(chunk);
                res?;
            }
            return Ok(EnterStep::SkipSubtree);
        }
        Ok(EnterStep::Proceed(EnterGuardStep {
            kidx,
            next_depth: Count(self.state.walk_depth.0 + 1),
            pruned_here,
        }))
    }

    /// Finalize walk depth, ancestor tracking, and hit chunk flushing after scoped guards.
    #[inline]
    pub(super) fn enter_after_guards(
        &mut self,
        node: T::Node,
        kind: KindBits,
        step: EnterGuardStep,
    ) -> Result<WalkDecision, WalkError> {
        self.state.walk_depth = step.next_depth;
        if step.pruned_here == Flag::Raised {
            self.state.token_pruned_depth = self.state.walk_depth;
        }
        if self.state.needs_ancestors == Flag::Raised {
            self.state.push_ancestor(node, kind);
            if self.state.track_anc_counts == Flag::Raised {
                self.scratch.inc_anc_kind(kind)?;
            }
        }
        if self.state.pass_headers.len() >= HIT_SLAB_FLUSH_THRESHOLD {
            let mut chunk = self.state.take_pass_hits();
            let res = (self.on_chunk)(&mut chunk);
            local_helpers::clear_matched_hits_bounded(
                &mut chunk,
                Count(HIT_SLAB_FLUSH_HEADERS_CAP),
                Count(HIT_SLAB_FLUSH_BINDINGS_CAP),
                Count(HIT_SLAB_FLUSH_ANC_CAP),
            );
            self.state.put_pass_hits(chunk);
            res?;
        }
        Ok(if step.pruned_here == Flag::Raised {
            WalkDecision::DescendStructuralOnly
        } else {
            WalkDecision::Descend
        })
    }

    /// Enter an ancestor-only node, advancing depth and ancestor counts.
    #[inline]
    pub(super) fn enter_ancestor_node(
        &mut self,
        node: T::Node,
        kind: KindBits,
    ) -> Result<WalkDecision, WalkError> {
        if self.state.balance == WalkBalanceState::Corrupted {
            return Err(WalkError::Library);
        }
        let start = self.instruments.enter(PointName::from(module_path!()));
        self.state.walk_depth.0 = self
            .state
            .walk_depth
            .0
            .checked_add(1)
            .ok_or(WalkError::Library)?;
        self.state.push_ancestor(node, kind);
        let res = if self.state.track_anc_counts == Flag::Raised {
            self.scratch.inc_anc_kind(kind)
        } else {
            Ok(())
        };
        self.instruments.leave(start, &[]);
        res?;
        Ok(WalkDecision::Descend)
    }

    /// Leave the current preorder node, unwinding guards, depth, and ancestor counters.
    #[inline]
    pub(super) fn leave_node(&mut self, node: T::Node) {
        if self.state.live_guards_mask.0 != 0 {
            self.state.leave_scoped_guards();
        }
        if self.state.token_pruned_depth == self.state.walk_depth {
            self.state.token_pruned_depth = Count(0);
        }
        match self.state.walk_depth.0.checked_sub(1) {
            Some(next) => self.state.walk_depth.0 = next,
            None => self.state.balance = WalkBalanceState::Corrupted,
        }
        if self.state.needs_ancestors == Flag::Raised {
            match self.state.pop_ancestor(node) {
                Ok(kind)
                    if self.state.track_anc_counts == Flag::Raised
                        && self.scratch.dec_anc_kind(kind).is_err() =>
                {
                    self.state.balance = WalkBalanceState::Corrupted;
                }
                Ok(_) => {}
                Err(_) => self.state.balance = WalkBalanceState::Corrupted,
            }
        }
    }

    /// Visit a leaf AST node without pushing onto the ancestor stack.
    #[inline]
    pub(super) fn visit_leaf_node(
        &mut self,
        node: T::Node,
        facts: NodeFacts,
    ) -> Result<(), WalkError> {
        if self.state.balance == WalkBalanceState::Corrupted {
            return Err(WalkError::Library);
        }
        if self.state.exclude_span_pruned == Flag::Raised
            && lines::span_contains_any_tok(
                facts.span,
                self.owner
                    .screener()
                    .active_view(&self.scratch.screener)
                    .exclude_hit_spans,
            ) == Flag::Lowered
        {
            return Ok(());
        }
        if self.state.has_spatial == Flag::Raised
            && self.state.active_spatial_mask[facts.kind] == Flag::Raised
        {
            self.scratch.spatial_spans.push(SpatialSpan {
                kind: facts.kind,
                span: facts.span,
            });
        }
        let kidx = Count(usize::from(u16::from(facts.kind)));
        let kf = post_walk::kind_flag(
            self.owner.screener().active_view(&self.scratch.screener),
            self.owner.screener().file_flags(&self.scratch.screener),
            facts.kind,
        );
        let chk_t = if self.state.token_plan.check_tokens == Flag::Raised
            && self.state.token_pruned_depth.0 == 0
            && (self.state.token_plan.all_owners_eligible == Flag::Raised
                || self.state.token_plan.owner_kind_mask[facts.kind] == Flag::Raised)
            && lines::span_contains_any_tok(
                facts.span,
                self.owner
                    .screener()
                    .active_view(&self.scratch.screener)
                    .active_tok_spans,
            ) == Flag::Raised
        {
            TokenSpanMatch::Overlaps
        } else {
            TokenSpanMatch::None
        };
        if self.input.is_profiled() == Flag::Raised
            || (kf.0 & KF_ACTIVE) != 0
            || chk_t == TokenSpanMatch::Overlaps
        {
            self.visit_active(node, facts, kidx, kf, lines::classify_dispatch(kf, chk_t))?;
        }
        if self.state.pass_headers.len() >= HIT_SLAB_FLUSH_THRESHOLD {
            let mut chunk = self.state.take_pass_hits();
            let res = (self.on_chunk)(&mut chunk);
            local_helpers::clear_matched_hits_bounded(
                &mut chunk,
                Count(HIT_SLAB_FLUSH_HEADERS_CAP),
                Count(HIT_SLAB_FLUSH_BINDINGS_CAP),
                Count(HIT_SLAB_FLUSH_ANC_CAP),
            );
            self.state.put_pass_hits(chunk);
            res?;
        }
        Ok(())
    }

    /// Evaluate any live hoisted scoped ancestor guards triggered at `node`.
    pub(super) fn run_scoped_guards(
        &mut self,
        node: T::Node,
        facts: NodeFacts,
        kidx: Count,
        next_depth: Count,
    ) -> Result<(), WalkError> {
        let Some(&raw_mask) = self.input.program.body.scoped_guard_kind_masks.get(kidx.0) else {
            return Ok(());
        };
        let (mut rem, mut session_begun) =
            (raw_mask & self.state.live_guards_mask.0, Flag::Lowered);
        while rem != 0 {
            let Ok(gid) = usize::try_from(rem.trailing_zeros()) else {
                break;
            };
            rem &= rem - 1;
            let Some(guard) = self.input.program.body.scoped_guards.get(gid) else {
                continue;
            };
            if guards::passes_parent_prefilter(guard, &self.state.ancestors) == Flag::Lowered {
                continue;
            }
            if session_begun == Flag::Lowered {
                self.state.clear_extra_anc();
                self.matcher.begin_node(node, RootTokenCache::Direct);
                session_begun = Flag::Raised;
            }
            let mut guard_hits = self.state.take_clean_guard_hits();
            let mut nstep = NodeStep {
                source: self.input.source,
                line_starts: &mut self.scratch.line_starts,
                base_ancestors: &self.state.ancestors,
                base_anc_counts: &self.scratch.anc_kind_counts,
                extra_ancestors: &mut self.state.extra_anc,
                line_tokens: &[],
            };
            let res = self.matcher.match_root(
                &mut VmMatchTarget {
                    step: &mut nstep,
                    hits: &mut guard_hits,
                },
                ClauseId(0),
                node,
                facts,
                &guard.clause,
            );
            let matched = !guard_hits.headers.is_empty();
            self.state.put_guard_hits(guard_hits);
            res?;
            if matched && let Ok(gid_u8) = u8::try_from(gid) {
                self.state.record_guard_hit(GuardId(gid_u8), next_depth)?;
            }
        }
        Ok(())
    }
}
