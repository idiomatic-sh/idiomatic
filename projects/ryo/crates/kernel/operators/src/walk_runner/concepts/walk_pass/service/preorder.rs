//! `PreorderVisitorServicePort` implementation for `WalkPassReader`.

use super::guards;
use super::lines::span_contains_any_tok;
use super::{
    TokenSpanMatch, WalkBalanceState, WalkPassReader, WalkPassService, classify_dispatch, visit,
};
use crate::direct_match::concepts::decision_dag::interface::DecisionDagSessionServicePort;
use crate::direct_match::concepts::matcher::interface::MatcherSessionServicePort;
use crate::direct_match::concepts::screener::constants::{KF_ACTIVE, KF_DESCEND};
use crate::direct_match::concepts::screener::interface::ScreenerServicePort;
use crate::direct_match::concepts::token_roots::interface::TokenRootsServicePort;
use crate::direct_match::schema::ExecutionObserver;
use crate::walk_runner::concepts::walk_pass::types::SpatialSpan;
use instrumentation::{Instruments, PointName};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{NodeFacts, NodeInterest, WalkDecision};
use ryo_language::{Count, Flag, KindBits};

impl<
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
    O: ExecutionObserver,
    MS: MatcherSessionServicePort<T::Node>,
    TDS: DecisionDagSessionServicePort<T::Node>,
> PreorderVisitorServicePort<T::Node>
    for WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, O, MS, TDS>
{
    #[inline]
    fn interest(&self, kind: KindBits) -> NodeInterest {
        if self.token_plan.check_tokens == Flag::Raised && self.token_pruned_depth.0 == 0 {
            return NodeInterest::Visit;
        }
        self.structural_interest(kind)
    }

    #[inline]
    fn structural_interest(&self, kind: KindBits) -> NodeInterest {
        if O::PROFILED == Flag::Raised
            || (self.has_spatial == Flag::Raised && self.active_spatial_mask[kind] == Flag::Raised)
            || (self.live_guards_mask != 0 && self.guard_trigger_mask[kind] == Flag::Raised)
        {
            return NodeInterest::Visit;
        }
        let kf = self.owner.kind_flag(self.scratch, kind);
        if (kf.0 & (KF_ACTIVE | KF_DESCEND)) == 0 {
            NodeInterest::SkipSubtree
        } else if self.exclude_span_pruned == Flag::Raised {
            NodeInterest::Visit
        } else if (kf.0 & KF_ACTIVE) == 0 {
            if self.needs_ancestors == Flag::Lowered {
                NodeInterest::DescendOnly
            } else {
                NodeInterest::AncestorsOnly
            }
        } else {
            NodeInterest::Visit
        }
    }

    #[inline]
    fn enter(&mut self, node: T::Node, facts: NodeFacts) -> Result<WalkDecision, WalkError> {
        if self.balance == WalkBalanceState::Corrupted {
            return Err(WalkError::Library);
        }
        if self.exclude_span_pruned == Flag::Raised
            && span_contains_any_tok(
                facts.span,
                self.owner
                    .screener
                    .active_view(&self.scratch.screener)
                    .exclude_hit_spans,
            ) == Flag::Lowered
        {
            return Ok(WalkDecision::SkipSubtree);
        }
        if self.has_spatial == Flag::Raised && self.active_spatial_mask[facts.kind] == Flag::Raised
        {
            self.scratch.spatial_spans.push(SpatialSpan {
                kind: facts.kind,
                span: facts.span,
            });
        }
        let kidx = Count(usize::from(u16::from(facts.kind)));
        let kf = self.owner.kind_flag(self.scratch, facts.kind);
        let has_n = if (kf.0 & KF_ACTIVE) != 0 {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        let mut chk_t = TokenSpanMatch::None;
        let mut pruned_here = Flag::Lowered;
        if self.token_plan.check_tokens == Flag::Raised && self.token_pruned_depth.0 == 0 {
            let active = self.owner.screener.active_view(&self.scratch.screener);
            let may_hit = span_contains_any_tok(facts.span, active.active_tok_spans);
            if may_hit == Flag::Raised {
                chk_t = TokenSpanMatch::Overlaps;
            } else {
                pruned_here = Flag::Raised;
            }
        }
        let eval_tok_here = if chk_t == TokenSpanMatch::Overlaps
            && (self.token_plan.all_owners_eligible == Flag::Raised
                || self.token_plan.owner_kind_mask[facts.kind] == Flag::Raised)
        {
            TokenSpanMatch::Overlaps
        } else {
            TokenSpanMatch::None
        };
        if O::PROFILED == Flag::Raised
            || has_n == Flag::Raised
            || eval_tok_here == TokenSpanMatch::Overlaps
        {
            let dispatch = classify_dispatch(kf, eval_tok_here);
            visit::visit_active(self, node, facts, kidx, kf, dispatch)?;
        }
        if (kf.0 & KF_DESCEND) != 0
            || chk_t == TokenSpanMatch::Overlaps
            || O::PROFILED == Flag::Raised
        {
            let next_depth = Count(self.walk_depth.0 + 1);
            if self.live_guards_mask != 0 {
                let trig = self
                    .input
                    .program
                    .body
                    .scoped_guard_kind_masks
                    .get(kidx.0)
                    .copied()
                    .unwrap_or(0)
                    & self.live_guards_mask;
                if trig != 0 {
                    guards::enter_scoped_guards(self, node, facts, trig, next_depth)?;
                }
            }
            self.walk_depth = next_depth;
            if pruned_here == Flag::Raised {
                self.token_pruned_depth = self.walk_depth;
            }
            if self.needs_ancestors == Flag::Raised {
                self.push_ancestor(node, facts.kind)?;
            }
            if pruned_here == Flag::Raised {
                Ok(WalkDecision::DescendStructuralOnly)
            } else {
                Ok(WalkDecision::Descend)
            }
        } else {
            Ok(WalkDecision::SkipSubtree)
        }
    }

    #[inline]
    fn enter_ancestor(&mut self, node: T::Node, kind: KindBits) -> Result<WalkDecision, WalkError> {
        if self.balance == WalkBalanceState::Corrupted {
            return Err(WalkError::Library);
        }
        let start = self
            .owner
            .instruments
            .enter(PointName::from(module_path!()));
        self.walk_depth.0 = self.walk_depth.0.checked_add(1).ok_or(WalkError::Library)?;
        let res = self.push_ancestor(node, kind);
        self.owner.instruments.leave(start, &[]);
        res?;
        Ok(WalkDecision::Descend)
    }

    #[inline]
    fn leave(&mut self, node: T::Node) {
        if self.live_guards_mask != 0 {
            guards::leave_scoped_guards(self);
        }
        if self.token_pruned_depth == self.walk_depth {
            self.token_pruned_depth = Count(0);
        }
        match self.walk_depth.0.checked_sub(1) {
            Some(next) => self.walk_depth.0 = next,
            None => self.balance = WalkBalanceState::Corrupted,
        }
        if self.needs_ancestors == Flag::Raised && self.pop_ancestor(node).is_err() {
            self.balance = WalkBalanceState::Corrupted;
        }
    }

    #[inline]
    fn visit_leaf(&mut self, node: T::Node, facts: NodeFacts) -> Result<(), WalkError> {
        if self.balance == WalkBalanceState::Corrupted {
            return Err(WalkError::Library);
        }
        if self.exclude_span_pruned == Flag::Raised
            && span_contains_any_tok(
                facts.span,
                self.owner
                    .screener
                    .active_view(&self.scratch.screener)
                    .exclude_hit_spans,
            ) == Flag::Lowered
        {
            return Ok(());
        }
        if self.has_spatial == Flag::Raised && self.active_spatial_mask[facts.kind] == Flag::Raised
        {
            self.scratch.spatial_spans.push(SpatialSpan {
                kind: facts.kind,
                span: facts.span,
            });
        }
        let kidx = Count(usize::from(u16::from(facts.kind)));
        let kf = self.owner.kind_flag(self.scratch, facts.kind);
        let has_n = if (kf.0 & KF_ACTIVE) != 0 {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        let chk_t = if self.token_plan.check_tokens == Flag::Raised
            && self.token_pruned_depth.0 == 0
            && (self.token_plan.all_owners_eligible == Flag::Raised
                || self.token_plan.owner_kind_mask[facts.kind] == Flag::Raised)
        {
            let active = self.owner.screener.active_view(&self.scratch.screener);
            if span_contains_any_tok(facts.span, active.active_tok_spans) == Flag::Raised {
                TokenSpanMatch::Overlaps
            } else {
                TokenSpanMatch::None
            }
        } else {
            TokenSpanMatch::None
        };
        if O::PROFILED == Flag::Raised || has_n == Flag::Raised || chk_t == TokenSpanMatch::Overlaps
        {
            let dispatch = classify_dispatch(kf, chk_t);
            visit::visit_active(self, node, facts, kidx, kf, dispatch)?;
        }
        Ok(())
    }
}
