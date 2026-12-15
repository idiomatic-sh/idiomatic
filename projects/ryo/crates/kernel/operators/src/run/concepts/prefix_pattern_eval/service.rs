//! O(1) kind-presence prescreening and lazy rarest-kind anchor evaluation of [`TreePattern`] matchers.

use crate::operator_catalog::concepts::observation::interface::OperationInstruments;
use crate::prepare::concepts::prefix::constants::MAX_PATTERN_REGS;
use crate::prepare::concepts::prefix::types::{
    AnchorPlan, HopOp, MatcherPlan, PatternAxisSpec, PrefixMatcherId, PrefixReg,
    SyntaxPrefixProgram, TreePattern,
};
use crate::run::concepts::prefix::types::{MatcherEvalStatus, PrefixHitOffset, PrefixScratch};
use crate::run::concepts::prefix_match::interface::AnchorSelection as _;
use crate::run::concepts::prefix_match::service::Scan;
use crate::run::concepts::prefix_match::service::{EvalOutcome, inspect_seed};
use crate::run::concepts::prefix_match::types::{AnchorChoice, AnchorSource, SeedStatus};
use crate::run::concepts::prefix_pattern_walk::interface::PatternDispatch as _;
use crate::run::concepts::prefix_pattern_walk::service::{
    PatternEvalCtx, WalkOutcome, pattern_node_codes, pattern_text_codes, slice_for_extent,
};
use crate::run::types::PrefixPassInput;
use ryo_table::table::types::{Count, Position};
use ryo_tree::tree_read::types::{KindBits, Presence};
use std::ops::ControlFlow;

/// Maximum anchor posting-list count evaluated eagerly inside `StopsService::known` to kill rules early.
/// Larger anchors remain `Pending*` until demanded in `try_materialize`, avoiding wasted scans on dead rules.
pub(crate) const LAZY_STOP_ANCHOR_LIMIT: usize = 64;

/// Step index inside [`AnchorPlan::hops`].
#[derive(Clone, Copy)]
struct HopStep(usize);

/// Mutable state threaded through recursive `eval_hops` traversal.
struct HopExecState<'a, T> {
    /// Read bounds and worker shared by each hop.
    ctx: &'a PatternEvalCtx<'a, T>,
    /// Whether `rhs_text_kinds` / `rhs_text_fields` have already been validated for this matcher.
    rhs_validated: Presence,
    /// Pre-resolved `KindBits` for `rhs_text_kinds`.
    rhs_kind_codes: &'a [KindBits],
    /// Worker scratch supplying `hit_positions`, `desc_stack`, and `spans_valid` caches.
    scratch: &'a mut PrefixScratch,
}

/// Record final matcher status (`Hits*`, `Empty*`, or `Fallback`) after running `scan_chosen_anchor`.
fn commit_pattern_outcome(
    scratch: &mut PrefixScratch,
    mid: PrefixMatcherId,
    hit_start: Count,
    is_own: Presence,
    outcome: WalkOutcome,
) {
    let idx = usize::try_from(mid.0).unwrap_or(usize::MAX);
    let start_pos = usize::from(hit_start);
    let empty_status = if is_own == Presence::Present {
        MatcherEvalStatus::EmptyOwn
    } else {
        MatcherEvalStatus::EmptyWhole
    };
    if outcome == WalkOutcome::Fallback {
        scratch.hit_positions.truncate(start_pos);
        if let Some(slot) = scratch.states.get_mut(idx) {
            slot.status = MatcherEvalStatus::Fallback;
        }
        return;
    }
    let hit_end = scratch.hit_positions.len();
    if let Some(slot) = scratch.states.get_mut(idx) {
        if hit_end == start_pos {
            slot.status = empty_status;
        } else if let (Ok(start), Ok(end)) = (u32::try_from(start_pos), u32::try_from(hit_end)) {
            slot.hit_start = PrefixHitOffset(start);
            slot.hit_end = PrefixHitOffset(end);
            slot.status = if is_own == Presence::Present {
                MatcherEvalStatus::HitsOwn
            } else {
                MatcherEvalStatus::HitsWhole
            };
        } else {
            scratch.hit_positions.truncate(start_pos);
            slot.status = MatcherEvalStatus::Fallback;
        }
    }
}

impl<I: instrumentation::Instruments, T: ryo_tree::tree_lookup::interface::TreeLookupServicePort>
    super::interface::PatternEvaluation for PrefixPass<'_, I, T>
{
    fn eval_pending_matcher(
        &self,
        program: &SyntaxPrefixProgram,
        mid: PrefixMatcherId,
        input: &PrefixPassInput<'_>,
        max_anchor_count: Option<Count>,
        scratch: &mut PrefixScratch,
    ) {
        let kit = self.operation_observer();
        let point = concat!(module_path!(), stringify!(::eval_pending_matcher)).into();
        let start = kit.enter(point);
        let previous = scratch.hit_positions.len();
        self.evaluate_pattern(program, mid, input, max_anchor_count, scratch);
        let added = scratch.hit_positions.len().saturating_sub(previous);
        kit.leave(
            start,
            &[instrumentation::MeasurementCount {
                name: stringify!(positions_out).into(),
                value: u64::try_from(added).unwrap_or(u64::MAX).into(),
            }],
        );
    }

    /// Evaluate one pending [`TreePattern`] matcher on demand (optionally bounded by `max_anchor_count`
    /// when invoked speculatively from `StopsService::known`).
    fn evaluate_pattern(
        &self,
        program: &SyntaxPrefixProgram,
        mid: PrefixMatcherId,
        input: &PrefixPassInput<'_>,
        max_anchor_count: Option<Count>,
        scratch: &mut PrefixScratch,
    ) {
        let input = &Scan::new(self.reader, input);
        let idx = usize::try_from(mid.0).unwrap_or(usize::MAX);
        let (Some(matcher), Some(&state)) = (program.matchers.get(idx), scratch.states.get(idx))
        else {
            return;
        };
        let MatcherPlan::TreePattern(pattern) = &matcher.plan else {
            return;
        };
        let Some((is_own, limit, has_embedded)) = pending_extent(input.file.tree, state.status)
        else {
            return;
        };
        let ctx = PatternEvalCtx {
            predicates: &program.predicates,
            input,
            is_own,
            limit,
            has_embedded,
            file_epoch: scratch.file_epoch,
        };
        let mut dispatch_cache = std::mem::take(&mut scratch.dispatch_cache);
        {
            let pat_dispatch =
                self.resolve_pattern_dispatch(program, input.file.kind_words, &mut dispatch_cache);
            let up_codes = pattern_text_codes(pat_dispatch, mid, Presence::Absent);
            let rhs_codes = pattern_text_codes(pat_dispatch, mid, Presence::Present);
            if let Some(choice) = self.select_rarest_anchor(
                pattern,
                &scratch.states,
                ctx.file_epoch,
                ctx.is_own,
                |reg| ctx.count_codes_postings(pattern_node_codes(pat_dispatch, mid, reg)),
            ) && max_anchor_count
                .is_none_or(|budget| usize::from(choice.count) <= usize::from(budget))
            {
                if (pattern.upstream_all_spans == Presence::Present
                    || !up_codes.is_empty()
                    || !pattern.upstream_text_fields.is_empty())
                    && ctx.validate_text_buckets(
                        up_codes,
                        &pattern.upstream_text_fields,
                        pattern.upstream_all_spans,
                        scratch,
                    ) == WalkOutcome::Fallback
                {
                    if let Some(slot) = scratch.states.get_mut(idx) {
                        slot.status = MatcherEvalStatus::Fallback;
                    }
                } else {
                    let any_empty_reg = usize::from(choice.count) == 0
                        || pattern.nodes.iter().enumerate().any(|(reg_idx, node)| {
                            matches!(
                                inspect_seed(
                                    node.seed,
                                    &scratch.states,
                                    ctx.file_epoch,
                                    ctx.is_own
                                ),
                                SeedStatus::Empty
                            ) || (!node.required_kinds.is_empty()
                                && u8::try_from(reg_idx).is_ok_and(|raw| {
                                    usize::from(ctx.count_codes_postings(pattern_node_codes(
                                        pat_dispatch,
                                        mid,
                                        PrefixReg(raw),
                                    ))) == 0
                                }))
                        });
                    let hit_start = scratch.hit_positions.len();
                    let outcome = if any_empty_reg {
                        WalkOutcome::Done
                    } else {
                        let anchor_codes =
                            pattern_node_codes(pat_dispatch, mid, choice.plan.anchor);
                        let mut exec = HopExecState {
                            ctx: &ctx,
                            rhs_validated: Presence::Absent,
                            rhs_kind_codes: rhs_codes,
                            scratch,
                        };
                        exec.scan_chosen_anchor(pattern, &choice, anchor_codes)
                    };
                    commit_pattern_outcome(
                        scratch,
                        mid,
                        Count::from(hit_start),
                        ctx.is_own,
                        outcome,
                    );
                }
            }
        }
        scratch.dispatch_cache = dispatch_cache;
    }

    /// Fast O(1) per-matcher kind-presence prescreen run at the end of `run_active_pass`.
    /// Immediately settles absent-kind or empty-seed `TreePattern`s to `EmptyOwn`/`EmptyWhole` with
    /// zero tree walks; leaves remaining active patterns `Pending*` for lazy on-demand evaluation.
    fn prescreen_pattern_matchers(
        &self,
        program: &SyntaxPrefixProgram,
        input: &PrefixPassInput<'_>,
        own_end: Position,
        has_embedded: Presence,
        scratch: &mut PrefixScratch,
    ) {
        let input = &Scan::new(self.reader, input);
        if scratch.pattern_active.is_empty() {
            return;
        }
        let elem_limit = Position::from(
            u32::try_from(usize::from(
                ryo_tree::tree_read::types::FileSummary::from(input.file.tree).elements,
            ))
            .unwrap_or(u32::MAX),
        );
        let active = std::mem::take(&mut scratch.pattern_active);
        let mut dispatch_cache = std::mem::take(&mut scratch.dispatch_cache);
        {
            let pat_dispatch =
                self.resolve_pattern_dispatch(program, input.file.kind_words, &mut dispatch_cache);
            for &mid in &active {
                let idx = usize::try_from(mid.0).unwrap_or(usize::MAX);
                let (Some(matcher), Some(&state)) =
                    (program.matchers.get(idx), scratch.states.get(idx))
                else {
                    continue;
                };
                let MatcherPlan::TreePattern(pattern) = &matcher.plan else {
                    continue;
                };
                let (is_own, limit, empty_status) = match state.status {
                    MatcherEvalStatus::PendingOwn => {
                        (Presence::Present, own_end, MatcherEvalStatus::EmptyOwn)
                    }
                    MatcherEvalStatus::PendingWhole => {
                        (Presence::Absent, elem_limit, MatcherEvalStatus::EmptyWhole)
                    }
                    MatcherEvalStatus::Unevaluated
                    | MatcherEvalStatus::Fallback
                    | MatcherEvalStatus::EmptyOwn
                    | MatcherEvalStatus::EmptyWhole
                    | MatcherEvalStatus::HitsOwn
                    | MatcherEvalStatus::HitsWhole
                    | MatcherEvalStatus::MultiOwn
                    | MatcherEvalStatus::MultiWhole
                    | MatcherEvalStatus::AllKindsOwn
                    | MatcherEvalStatus::AllKindsWhole => continue,
                };
                let ctx = PatternEvalCtx {
                    predicates: &program.predicates,
                    input,
                    is_own,
                    limit,
                    has_embedded,
                    file_epoch: scratch.file_epoch,
                };
                if pattern.upstream_all_spans == Presence::Present {
                    if ctx.validate_all_spans(scratch) == WalkOutcome::Fallback {
                        if let Some(slot) = scratch.states.get_mut(idx) {
                            slot.status = MatcherEvalStatus::Fallback;
                        }
                        continue;
                    }
                } else if !pattern.upstream_text_kinds.is_empty()
                    || !pattern.upstream_text_fields.is_empty()
                {
                    continue;
                } else {
                    // No upstream span validation required before O(1) emptiness prescreening.
                }
                if ctx.pattern_proved_empty(pattern, mid, pat_dispatch, &scratch.states)
                    == Presence::Present
                    && let Some(slot) = scratch.states.get_mut(idx)
                {
                    slot.status = empty_status;
                }
            }
        }
        scratch.dispatch_cache = dispatch_cache;
        scratch.pattern_active = active;
        scratch.pattern_active.clear();
    }
    /// Lazily resolve `Pending*` branches of a `Union` matcher inside `StopsService::known`,
    /// short-circuiting immediately as soon as any branch proves non-empty or falls back.
    fn eval_pending_union(
        &self,
        program: &SyntaxPrefixProgram,
        mid: PrefixMatcherId,
        input: &PrefixPassInput<'_>,
        budget: Option<Count>,
        scratch: &mut PrefixScratch,
    ) {
        let idx = usize::try_from(mid.0).unwrap_or(usize::MAX);
        let (Some(matcher), Some(&state)) = (program.matchers.get(idx), scratch.states.get(idx))
        else {
            return;
        };
        let MatcherPlan::Union(branches) = &matcher.plan else {
            return;
        };
        let (pending_status, empty_status) = match state.status {
            MatcherEvalStatus::PendingOwn => {
                (MatcherEvalStatus::PendingOwn, MatcherEvalStatus::EmptyOwn)
            }
            MatcherEvalStatus::PendingWhole => (
                MatcherEvalStatus::PendingWhole,
                MatcherEvalStatus::EmptyWhole,
            ),
            MatcherEvalStatus::Unevaluated
            | MatcherEvalStatus::Fallback
            | MatcherEvalStatus::EmptyOwn
            | MatcherEvalStatus::EmptyWhole
            | MatcherEvalStatus::HitsOwn
            | MatcherEvalStatus::HitsWhole
            | MatcherEvalStatus::MultiOwn
            | MatcherEvalStatus::MultiWhole
            | MatcherEvalStatus::AllKindsOwn
            | MatcherEvalStatus::AllKindsWhole => return,
        };
        // O(branches) fast check: if any branch is already non-empty or fallback, union cannot be empty.
        for branch in branches {
            let b_idx = usize::try_from(branch.matcher.0).unwrap_or(usize::MAX);
            let Some(&b_state) = scratch.states.get(b_idx) else {
                if let Some(slot) = scratch.states.get_mut(idx) {
                    slot.status = MatcherEvalStatus::Fallback;
                }
                return;
            };
            if b_state.epoch != scratch.file_epoch
                || matches!(
                    b_state.status,
                    MatcherEvalStatus::Unevaluated | MatcherEvalStatus::Fallback
                )
            {
                if let Some(slot) = scratch.states.get_mut(idx) {
                    slot.status = MatcherEvalStatus::Fallback;
                }
                return;
            }
            if b_state.status != empty_status && b_state.status != pending_status {
                return;
            }
        }
        // Evaluate pending branches one at a time, bailing immediately on the first non-empty/fallback hit.
        let mut all_empty = true;
        for branch in branches {
            let b_idx = usize::try_from(branch.matcher.0).unwrap_or(usize::MAX);
            if scratch.states.get(b_idx).map(|st| st.status) == Some(pending_status) {
                self.eval_pending_matcher(program, branch.matcher, input, budget, scratch);
            }
            let Some(&b_state) = scratch.states.get(b_idx) else {
                if let Some(slot) = scratch.states.get_mut(idx) {
                    slot.status = MatcherEvalStatus::Fallback;
                }
                return;
            };
            if b_state.epoch != scratch.file_epoch
                || matches!(
                    b_state.status,
                    MatcherEvalStatus::Unevaluated | MatcherEvalStatus::Fallback
                )
            {
                if let Some(slot) = scratch.states.get_mut(idx) {
                    slot.status = MatcherEvalStatus::Fallback;
                }
                return;
            }
            if b_state.status != empty_status {
                all_empty = false;
                break;
            }
        }
        if all_empty && let Some(slot) = scratch.states.get_mut(idx) {
            slot.status = empty_status;
        }
    }
}

/// Resolve the visibility limit for a pending matcher.
fn pending_extent(
    tree: &ryo_tree::tree_read::types::FileColumns,
    status: MatcherEvalStatus,
) -> Option<(Presence, Position, Presence)> {
    let own_end = ryo_tree::tree_read::types::FileSummary::from(tree).own_end;
    let elem_limit = Position::from(
        u32::try_from(usize::from(
            ryo_tree::tree_read::types::FileSummary::from(tree).elements,
        ))
        .unwrap_or(u32::MAX),
    );
    let has_embedded = if usize::try_from(u32::from(own_end)).unwrap_or(usize::MAX)
        < usize::from(ryo_tree::tree_read::types::FileSummary::from(tree).elements)
    {
        Presence::Present
    } else {
        Presence::Absent
    };
    let (is_own, limit) = match status {
        MatcherEvalStatus::PendingOwn => (Presence::Present, own_end),
        MatcherEvalStatus::PendingWhole => (Presence::Absent, elem_limit),
        MatcherEvalStatus::Unevaluated
        | MatcherEvalStatus::Fallback
        | MatcherEvalStatus::EmptyOwn
        | MatcherEvalStatus::EmptyWhole
        | MatcherEvalStatus::HitsOwn
        | MatcherEvalStatus::HitsWhole
        | MatcherEvalStatus::MultiOwn
        | MatcherEvalStatus::MultiWhole
        | MatcherEvalStatus::AllKindsOwn
        | MatcherEvalStatus::AllKindsWhole => return None,
    };
    Some((is_own, limit, has_embedded))
}
impl<T: ryo_tree::tree_lookup::interface::TreeLookupServicePort> HopExecState<'_, T> {
    /// Run the selected anchor scan (`SeedSlice` or `KindCodes`) and expand hops for each matching root.
    fn scan_chosen_anchor(
        &mut self,
        pattern: &TreePattern,
        choice: &AnchorChoice<'_>,
        anchor_codes: &[KindBits],
    ) -> WalkOutcome {
        let plan = choice.plan;
        let Some(anchor_node) = pattern.nodes.get(usize::from(plan.anchor.0)) else {
            return WalkOutcome::Fallback;
        };
        let mut regs = [Position::from(0_u32); MAX_PATTERN_REGS];
        match choice.source {
            AnchorSource::Empty => WalkOutcome::Done,
            AnchorSource::SeedSlice(seed_start, seed_end) => {
                let start = usize::try_from(seed_start.0).unwrap_or(0);
                let end = usize::try_from(seed_end.0).unwrap_or(0);
                for hit_idx in start..end {
                    let Some(&pos) = self.scratch.hit_positions.get(hit_idx) else {
                        break;
                    };
                    match self
                        .ctx
                        .input
                        .eval_node_check(anchor_node, self.ctx.predicates, pos)
                    {
                        EvalOutcome::Fallback => return WalkOutcome::Fallback,
                        EvalOutcome::NoMatch => {}
                        EvalOutcome::Match => {
                            if let Some(slot) = regs.get_mut(usize::from(plan.anchor.0)) {
                                *slot = pos;
                            }
                            if self.eval_hops(pattern, plan, HopStep(0), &mut regs)
                                == WalkOutcome::Fallback
                            {
                                return WalkOutcome::Fallback;
                            }
                        }
                    }
                }
                WalkOutcome::Done
            }
            AnchorSource::KindCodes => {
                for &kind in anchor_codes {
                    if self
                        .ctx
                        .input
                        .reader
                        .presence_of(self.ctx.input.file.tree, kind)
                        == Presence::Absent
                    {
                        continue;
                    }
                    let slice = slice_for_extent(
                        &self.ctx.input.file.tree[kind],
                        self.ctx.is_own,
                        self.ctx.limit,
                        self.ctx.has_embedded,
                    );
                    for &pos in slice {
                        match self
                            .ctx
                            .input
                            .eval_node_check(anchor_node, self.ctx.predicates, pos)
                        {
                            EvalOutcome::Fallback => return WalkOutcome::Fallback,
                            EvalOutcome::NoMatch => {}
                            EvalOutcome::Match => {
                                if let Some(slot) = regs.get_mut(usize::from(plan.anchor.0)) {
                                    *slot = pos;
                                }
                                if self.eval_hops(pattern, plan, HopStep(0), &mut regs)
                                    == WalkOutcome::Fallback
                                {
                                    return WalkOutcome::Fallback;
                                }
                            }
                        }
                    }
                }
                WalkOutcome::Done
            }
        }
    }
    /// Recursively bind `plan.hops[step..]` into `regs` and push matched tuples into `hit_positions`.
    fn eval_hops(
        &mut self,
        pattern: &TreePattern,
        plan: &AnchorPlan,
        step: HopStep,
        regs: &mut [Position; MAX_PATTERN_REGS],
    ) -> WalkOutcome {
        let Some(hop) = plan.hops.get(step.0) else {
            return self.emit_matched_tuple(pattern, regs);
        };
        let next_step = HopStep(step.0 + 1);
        match *hop {
            HopOp::ToParent { from, target } => {
                let Some(&child) = regs.get(usize::from(from.0)) else {
                    return WalkOutcome::Fallback;
                };
                if u32::from(child) == 0 || child >= self.ctx.limit {
                    return WalkOutcome::Done;
                }
                let parent =
                    ryo_tree::tree_read::types::Element::from((self.ctx.input.file.tree, child))
                        .parent;
                if parent == child || parent >= self.ctx.limit {
                    return WalkOutcome::Done;
                }
                let Some(node_check) = pattern.nodes.get(usize::from(target.0)) else {
                    return WalkOutcome::Fallback;
                };
                match self
                    .ctx
                    .input
                    .eval_node_check(node_check, self.ctx.predicates, parent)
                {
                    EvalOutcome::Fallback => WalkOutcome::Fallback,
                    EvalOutcome::NoMatch => WalkOutcome::Done,
                    EvalOutcome::Match => {
                        if let Some(slot) = regs.get_mut(usize::from(target.0)) {
                            *slot = parent;
                        }
                        self.eval_hops(pattern, plan, next_step, regs)
                    }
                }
            }
            HopOp::VerifyParent { child, parent } => {
                let (Some(&child_pos), Some(&parent_pos)) = (
                    regs.get(usize::from(child.0)),
                    regs.get(usize::from(parent.0)),
                ) else {
                    return WalkOutcome::Fallback;
                };
                if u32::from(child_pos) != 0
                    && child_pos < self.ctx.limit
                    && parent_pos < self.ctx.limit
                    && parent_pos != child_pos
                    && ryo_tree::tree_read::types::Element::from((
                        self.ctx.input.file.tree,
                        child_pos,
                    ))
                    .parent
                        == parent_pos
                {
                    self.eval_hops(pattern, plan, next_step, regs)
                } else {
                    WalkOutcome::Done
                }
            }
            HopOp::ToChild { from, target } => {
                let Some(&parent) = regs.get(usize::from(from.0)) else {
                    return WalkOutcome::Fallback;
                };
                let Some(node_check) = pattern.nodes.get(usize::from(target.0)) else {
                    return WalkOutcome::Fallback;
                };
                let flow = self.ctx.for_each_child(parent, |child| {
                    match self
                        .ctx
                        .input
                        .eval_node_check(node_check, self.ctx.predicates, child)
                    {
                        EvalOutcome::Fallback => ControlFlow::Break(WalkOutcome::Fallback),
                        EvalOutcome::NoMatch => ControlFlow::Continue(()),
                        EvalOutcome::Match => {
                            if let Some(slot) = regs.get_mut(usize::from(target.0)) {
                                *slot = child;
                            }
                            match self.eval_hops(pattern, plan, next_step, regs) {
                                WalkOutcome::Fallback => ControlFlow::Break(WalkOutcome::Fallback),
                                WalkOutcome::Done => ControlFlow::Continue(()),
                            }
                        }
                    }
                });
                match flow {
                    ControlFlow::Break(out) => out,
                    ControlFlow::Continue(()) => WalkOutcome::Done,
                }
            }
            axis_hop @ HopOp::Axis { .. } => {
                self.eval_axis_hop(pattern, plan, axis_hop, next_step, regs)
            }
        }
    }
    /// Evaluate a single `HopOp::Axis` hop and recurse into `next_step`.
    fn eval_axis_hop(
        &mut self,
        pattern: &TreePattern,
        plan: &AnchorPlan,
        hop: HopOp,
        next_step: HopStep,
        regs: &mut [Position; MAX_PATTERN_REGS],
    ) -> WalkOutcome {
        let HopOp::Axis { from, target, axis } = hop else {
            return WalkOutcome::Fallback;
        };
        if self.ensure_rhs_validated(pattern) == WalkOutcome::Fallback {
            return WalkOutcome::Fallback;
        }
        let Some(axis_spec): Option<&PatternAxisSpec> = pattern.axes.get(usize::from(axis.0))
        else {
            return WalkOutcome::Fallback;
        };
        let Some(target_check) = pattern.nodes.get(usize::from(target.0)) else {
            return WalkOutcome::Fallback;
        };
        let Some(&start) = regs.get(usize::from(from.0)) else {
            return WalkOutcome::Fallback;
        };
        let mut local_stack = std::mem::take(&mut self.scratch.desc_stack);
        let walk_out = self.ctx.walk_axis(
            start,
            axis_spec.direction,
            &axis_spec.domain,
            axis_spec.exists,
            &mut local_stack,
            |rel| match self
                .ctx
                .input
                .eval_node_check(target_check, self.ctx.predicates, rel)
            {
                EvalOutcome::Fallback => ControlFlow::Break(WalkOutcome::Fallback),
                EvalOutcome::NoMatch => ControlFlow::Continue(()),
                EvalOutcome::Match => {
                    if let Some(slot) = regs.get_mut(usize::from(target.0)) {
                        *slot = rel;
                    }
                    match self.eval_hops(pattern, plan, next_step, regs) {
                        WalkOutcome::Fallback => ControlFlow::Break(WalkOutcome::Fallback),
                        WalkOutcome::Done => ControlFlow::Continue(()),
                    }
                }
            },
        );
        self.scratch.desc_stack = local_stack;
        walk_out
    }
    /// Evaluate guards, existential checks, and emit matched registers at the leaf of `eval_hops`.
    fn emit_matched_tuple(
        &mut self,
        pattern: &TreePattern,
        regs: &[Position; MAX_PATTERN_REGS],
    ) -> WalkOutcome {
        match self
            .ctx
            .eval_guards(&pattern.guards, &pattern.child_counts, regs)
        {
            EvalOutcome::Fallback => return WalkOutcome::Fallback,
            EvalOutcome::NoMatch => return WalkOutcome::Done,
            EvalOutcome::Match => {}
        }
        if self.ensure_rhs_validated(pattern) == WalkOutcome::Fallback {
            return WalkOutcome::Fallback;
        }
        for check in &pattern.checks {
            let Some(&host_pos) = regs.get(usize::from(check.host.0)) else {
                return WalkOutcome::Fallback;
            };
            match self
                .ctx
                .eval_existential_check(check, host_pos, &mut self.scratch.desc_stack)
            {
                EvalOutcome::Fallback => return WalkOutcome::Fallback,
                EvalOutcome::NoMatch => return WalkOutcome::Done,
                EvalOutcome::Match => {}
            }
        }
        for &emit_reg in &pattern.emit_regs {
            if let Some(&pos) = regs.get(usize::from(emit_reg.0)) {
                self.scratch.hit_positions.push(pos);
            }
        }
        WalkOutcome::Done
    }
    /// Ensure RHS text buckets / full-span check have been validated once before running checks or axes.
    fn ensure_rhs_validated(&mut self, pattern: &TreePattern) -> WalkOutcome {
        if self.rhs_validated == Presence::Present {
            return WalkOutcome::Done;
        }
        if pattern.rhs_all_spans == Presence::Present
            || !self.rhs_kind_codes.is_empty()
            || !pattern.rhs_text_fields.is_empty()
        {
            if self.ctx.validate_text_buckets(
                self.rhs_kind_codes,
                &pattern.rhs_text_fields,
                pattern.rhs_all_spans,
                self.scratch,
            ) == WalkOutcome::Fallback
            {
                return WalkOutcome::Fallback;
            }
            self.rhs_validated = Presence::Present;
        }
        WalkOutcome::Done
    }
}

/// Evaluator borrowing the operator's existing recorder and reader.
pub(crate) struct PrefixPass<'a, I, T> {
    /// Recorder for the active request.
    instruments: &'a I,
    /// Reader selected by the file owner.
    pub(crate) reader: &'a T,
}
impl<'a, I, T> PrefixPass<'a, I, T> {
    /// Bind this already configured worker for syntax matching.
    pub(crate) const fn new(instruments: &'a I, reader: &'a T) -> Self {
        Self {
            instruments,
            reader,
        }
    }
}
impl<I: instrumentation::Instruments, T> OperationInstruments for PrefixPass<'_, I, T> {
    type Kit = I;
    fn operation_observer(&self) -> &I {
        self.instruments
    }
}
