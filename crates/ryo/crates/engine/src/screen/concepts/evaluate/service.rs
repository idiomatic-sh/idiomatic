//! Per-file witness runner service orchestrating `checks`, absences, and exact certificates.

use super::constants::{
    PREDICATE_HASH_MUL, SCOPE_HASH_MUL, TAG_CACHE_MASK, TAG_CACHE_SLOTS, UNSUPPORTED_SCOPE,
};
use super::interface::WitnessRun;
use super::schema::{eval_domain, eval_need};
use super::types::{
    DomainMemoAnswer, DomainPrecision, FactSlotStatus, NeedMemoAnswer, PredicateTag, ScopeTag,
    SlotVerdict, TagSlotTable, TaggedSlot,
};
use crate::screen::concepts::compile::types::BindingWitnessPlan;
use crate::screen::concepts::probe::service::probe_fact_exists;
use crate::screen::constants::{
    OUTCOME_ABSENT, OUTCOME_DEFERRED_EMPTY, OUTCOME_EXACT_CANDIDATE, OUTCOME_RUN, OUTCOME_SKIP,
    ROWS_IN, ROWS_OUT, SCREEN_CHECKS_EXACT, SCREEN_CHECKS_WITNESS, SCREEN_WITNESS_RUN,
};
use crate::screen::interface::ScreenFile;
use crate::screen::types::{
    DomainDemand, ParseRecovery, PositionWords, ProjectionCoverage, ScreenScratch, Screens, Verdict,
};
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use ryo_operators::FrontierPlace;
use ryo_plan::BindingNumber;
use ryo_symbols::TextId;
use ryo_table::Count;
use ryo_tree::Presence;

impl TagSlotTable {
    /// Looks up or computes the pattern verdict for `(scope, predicate, subject)`.
    #[must_use = "Inspect the SlotVerdict to decide whether the word matched."]
    pub(crate) fn probe(
        &mut self,
        scope: Count,
        predicate: Count,
        subject: TextId,
        compute: impl FnOnce() -> SlotVerdict,
    ) -> SlotVerdict {
        let (Ok(scope_u32), Ok(pred_u32)) = (
            u32::try_from(usize::from(scope)),
            u32::try_from(usize::from(predicate)),
        ) else {
            return compute();
        };
        if scope_u32 == UNSUPPORTED_SCOPE {
            return compute();
        }
        if self.slots.is_empty() {
            self.slots.resize(TAG_CACHE_SLOTS, TaggedSlot::default());
        }
        let subject_usize = usize::try_from(u32::from(subject)).unwrap_or(0_usize);
        let slot_idx = (usize::from(predicate).wrapping_mul(PREDICATE_HASH_MUL)
            ^ usize::from(scope).wrapping_mul(SCOPE_HASH_MUL)
            ^ subject_usize)
            & TAG_CACHE_MASK;
        let Some(entry) = self.slots.get_mut(slot_idx) else {
            return compute();
        };
        let (scope_tag, pred_tag) = (ScopeTag(scope_u32), PredicateTag(pred_u32));
        if entry.scope == scope_tag && entry.predicate == pred_tag && entry.subject == subject {
            return entry.outcome;
        }
        let computed = compute();
        *entry = TaggedSlot {
            scope: scope_tag,
            predicate: pred_tag,
            subject,
            outcome: computed,
        };
        computed
    }
}

/// Default [`WitnessRun`] service executing the post-fill checks pass.
#[derive(Clone, Debug)]
pub struct WitnessRunService<I> {
    /// Measuring adapter injected at composition time.
    instruments: I,
}

impl<I> WitnessRunService<I>
where
    I: Instruments,
{
    /// Builds the checks-pass service with its measuring kit.
    #[must_use = "Constructing WitnessRunService has no effect unless handed to ScreenService or WitnessRun::checks is called."]
    pub fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I> WitnessRun for WitnessRunService<I>
where
    I: Instruments,
{
    fn checks<F>(
        &self,
        screens: &Screens,
        bindings: &[BindingNumber],
        file: &F,
        scratch: &mut ScreenScratch,
        verdicts: &mut [Verdict],
    ) where
        F: ScreenFile,
    {
        let start = self.instruments.enter(SCREEN_WITNESS_RUN);
        let not_skipped_before = verdicts
            .iter()
            .take(bindings.len())
            .filter(|&&verdict| verdict != Verdict::Skip)
            .count();
        let survivors = run_checks_pass(
            screens,
            bindings,
            file,
            scratch,
            verdicts,
            &self.instruments,
        );
        for verdict in verdicts.iter().take(bindings.len()) {
            let outcome = match verdict {
                Verdict::Run => OUTCOME_RUN,
                Verdict::Absent => OUTCOME_ABSENT,
                Verdict::Skip => OUTCOME_SKIP,
                Verdict::ExactCandidate => OUTCOME_EXACT_CANDIDATE,
                Verdict::DeferredEmpty => OUTCOME_DEFERRED_EMPTY,
            };
            self.instruments.outcome(SCREEN_WITNESS_RUN, outcome);
        }
        let counts = [
            MeasurementCount {
                name: ROWS_IN,
                value: CountAmount::from(u64::try_from(not_skipped_before).unwrap_or(u64::MAX)),
            },
            MeasurementCount {
                name: ROWS_OUT,
                value: CountAmount::from(u64::try_from(usize::from(survivors)).unwrap_or(u64::MAX)),
            },
        ];
        self.instruments.leave(start, &counts);
    }
}

/// Evaluates a cut binding's crossing roots and demanded origin domains.
fn evaluate_cut_binding<F>(
    screens: &Screens,
    binding: BindingNumber,
    plan: &BindingWitnessPlan,
    file: &F,
    scratch: &mut ScreenScratch,
) -> Verdict
where
    F: ScreenFile,
{
    let program = &screens.as_ref().program;
    let prog_state = program.as_ref();
    let crossing_len = usize::from(plan.crossing_count);
    let mut absent_mask = vec![Presence::Present; crossing_len];
    for (idx, &root_idx) in plan.roots.iter().enumerate() {
        if let Some(&need_id) = prog_state.roots.get(root_idx.0)
            && eval_need(program, need_id, file, &mut scratch.as_mut().eval)
                == NeedMemoAnswer::Empty
            && let Some(slot) = absent_mask.get_mut(idx)
        {
            *slot = Presence::Absent;
        }
    }
    for domain_root in &plan.domain_roots {
        let place = FrontierPlace {
            rule: plan.rule,
            input: domain_root.input,
        };
        if file.projection_domain(binding, place) == DomainDemand::Needed
            && let Some(&need_id) = prog_state.roots.get(domain_root.root.0)
            && eval_need(program, need_id, file, &mut scratch.as_mut().eval)
                == NeedMemoAnswer::Empty
            && let Some(slot) = absent_mask.get_mut(usize::from(domain_root.input))
        {
            *slot = Presence::Absent;
        }
    }
    let any_absent = absent_mask.contains(&Presence::Absent);
    let all_absent =
        !absent_mask.is_empty() && absent_mask.iter().all(|&item| item == Presence::Absent);
    if all_absent {
        let _old = scratch.as_mut().absent.insert(binding, absent_mask);
        Verdict::DeferredEmpty
    } else if any_absent {
        let _old = scratch.as_mut().absent.insert(binding, absent_mask);
        Verdict::Absent
    } else {
        Verdict::Run
    }
}

/// Attempts to certify exact node sets for an uncut, whole binding when projections are complete.
fn try_certify_exact<F, I>(
    screens: &Screens,
    binding: BindingNumber,
    plan: &BindingWitnessPlan,
    file: &F,
    scratch: &mut ScreenScratch,
    instruments: &I,
) -> Presence
where
    F: ScreenFile,
    I: Instruments,
{
    let complete = file.complete();
    if !file.read_in_part().is_empty()
        || complete.words != ProjectionCoverage::Complete
        || complete.kinds != ProjectionCoverage::Complete
        || !matches!(file.words(), PositionWords::Projected(_))
        || plan.roots.is_empty()
    {
        return Presence::Absent;
    }
    let program = &screens.as_ref().program;
    let prog_state = program.as_ref();
    let exact_start = instruments.enter(SCREEN_CHECKS_EXACT);
    let mut masks = Vec::with_capacity(plan.roots.len());
    for root_idx in &plan.roots {
        let Ok(cert_pos) = prog_state
            .exact
            .binary_search_by_key(root_idx, |cert| cert.root)
        else {
            instruments.leave(exact_start, &[]);
            return Presence::Absent;
        };
        let Some(cert) = prog_state.exact.get(cert_pos) else {
            instruments.leave(exact_start, &[]);
            return Presence::Absent;
        };
        if eval_need(program, cert.guard, file, &mut scratch.as_mut().eval) != NeedMemoAnswer::Empty
        {
            instruments.leave(exact_start, &[]);
            return Presence::Absent;
        }
        let all_facts_known = cert.facts.iter().all(|&slot| {
            prog_state
                .facts
                .get(slot.0)
                .is_some_and(|fact| !file.read_in_part().contains(&fact.relation))
                && probe_fact_exists(program, slot, file, &mut scratch.as_mut().eval)
                    != FactSlotStatus::Unknown
        });
        if !all_facts_known {
            instruments.leave(exact_start, &[]);
            return Presence::Absent;
        }
        match eval_domain(program, cert.nodes, file, &mut scratch.as_mut().eval) {
            DomainMemoAnswer::Nodes {
                mask,
                precision: DomainPrecision::Exact,
            } => masks.push(mask),
            DomainMemoAnswer::Nodes {
                precision: DomainPrecision::Approximate,
                ..
            }
            | DomainMemoAnswer::Unconstrained
            | DomainMemoAnswer::Pending => {
                instruments.leave(exact_start, &[]);
                return Presence::Absent;
            }
        }
    }
    let _old = scratch.as_mut().exact.insert(binding, masks);
    instruments.leave(exact_start, &[]);
    Presence::Present
}

/// Executes the post-fill checks pass over `bindings` and returns the count left `Run`.
pub(crate) fn run_checks_pass<F, I>(
    screens: &Screens,
    bindings: &[BindingNumber],
    file: &F,
    scratch: &mut ScreenScratch,
    verdicts: &mut [Verdict],
    instruments: &I,
) -> Count
where
    F: ScreenFile,
    I: Instruments,
{
    let screen_state = screens.as_ref();
    let prog_state = screen_state.program.as_ref();
    scratch.as_mut().absent.clear();
    scratch.as_mut().exact.clear();
    scratch.as_mut().eval.reset_file(
        Count::from(prog_state.needs.len()),
        Count::from(prog_state.domains.len()),
        Count::from(prog_state.facts.len()),
    );
    let partials = file.read_in_part();
    let recovered = file.parse() == ParseRecovery::Recovered;
    let mut survivors = 0_usize;

    let witness_start = instruments.enter(SCREEN_CHECKS_WITNESS);
    for (&binding, verdict) in bindings.iter().zip(verdicts.iter_mut()) {
        if *verdict == Verdict::Skip {
            continue;
        }
        let clause_plan = screen_state.clauses.by_binding.get(&binding);
        let witness_plan = prog_state.by_binding.get(&binding);
        let reads_partial = witness_plan
            .is_some_and(|plan| plan.filled_reads.iter().any(|rel| partials.contains(rel)))
            || clause_plan
                .is_some_and(|plan| plan.filled_reads.iter().any(|rel| partials.contains(rel)));
        let has_late_reads = witness_plan
            .is_some_and(|plan| plan.has_late_reads == Presence::Present)
            || clause_plan.is_some_and(|plan| plan.has_late_reads == Presence::Present);

        if scratch
            .as_ref()
            .clauses
            .deferred_excluded
            .contains(&binding)
        {
            if reads_partial || (has_late_reads && !partials.is_empty()) {
                *verdict = Verdict::Run;
                survivors = survivors.saturating_add(1_usize);
            } else if has_late_reads {
                *verdict = Verdict::DeferredEmpty;
            } else if recovered && partials.is_empty() {
                *verdict = Verdict::Skip;
            } else {
                *verdict = Verdict::DeferredEmpty;
            }
            continue;
        }
        if recovered || reads_partial {
            *verdict = Verdict::Run;
            survivors = survivors.saturating_add(1_usize);
            continue;
        }
        let Some(plan) = witness_plan else {
            *verdict = Verdict::Run;
            survivors = survivors.saturating_add(1_usize);
            continue;
        };
        if plan.roots.is_empty() {
            *verdict = Verdict::Run;
            survivors = survivors.saturating_add(1_usize);
            continue;
        }
        let prev_pairs = usize::from(scratch.as_ref().eval.distinct_pairs);
        scratch.as_mut().eval.distinct_pairs = Count::from(prev_pairs.saturating_add(1_usize));

        if usize::from(plan.crossing_count) > 0_usize {
            let result = evaluate_cut_binding(screens, binding, plan, file, scratch);
            *verdict = result;
            if result == Verdict::Run {
                survivors = survivors.saturating_add(1_usize);
            }
            continue;
        }

        let all_empty = plan.roots.iter().all(|root_idx| {
            prog_state.roots.get(root_idx.0).is_some_and(|&need_id| {
                eval_need(
                    &screen_state.program,
                    need_id,
                    file,
                    &mut scratch.as_mut().eval,
                ) == NeedMemoAnswer::Empty
            })
        });
        if all_empty {
            if plan.has_late_reads == Presence::Present {
                *verdict = Verdict::DeferredEmpty;
            } else {
                *verdict = Verdict::Skip;
            }
            continue;
        }

        if try_certify_exact(screens, binding, plan, file, scratch, instruments)
            == Presence::Present
        {
            *verdict = Verdict::ExactCandidate;
        } else {
            *verdict = Verdict::Run;
            survivors = survivors.saturating_add(1_usize);
        }
    }
    instruments.leave(witness_start, &[]);
    Count::from(survivors)
}
