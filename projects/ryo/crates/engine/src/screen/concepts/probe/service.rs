//! Resolve row guards before evaluating witnesses.
use super::types::{GuardContext, GuardDecision};
use crate::screen::concepts::probe::interface::{ProbeServicePort, ProbeSessionServicePort};
use crate::screen::interface::ScreenFileServicePort;
use crate::screen::types::{
    ParseRecovery, ScreenCount, ScreenPoint, ScreenScratch, Screens, Verdict,
};
use core::fmt::{Debug, Formatter, Result as FmtResult};
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use rustc_hash::FxHashSet;
use ryo_plan::lower::types::BindingNumber;
use ryo_table::table::types::Count;
use ryo_tree::tree_read::types::Presence;
/// Evaluates pre-witness row guards (deferred exclusion, recovered parse, partial reads, plan presence).
fn evaluate_binding_guard(
    screens: &Screens,
    binding: BindingNumber,
    verdict: Verdict,
    guard_ctx: &GuardContext<'_>,
    deferred: &FxHashSet<BindingNumber>,
) -> GuardDecision {
    if verdict == Verdict::Skip {
        return GuardDecision::Resolved(Verdict::Skip);
    }
    let partials = guard_ctx.partials;
    let recovered = guard_ctx.parse == ParseRecovery::Recovered;
    let clause_plan = screens.clauses.by_binding.get(&binding);
    let witness_plan = screens.program.by_binding.get(&binding);
    let reads_partial = witness_plan
        .is_some_and(|plan| plan.filled_reads.iter().any(|rel| partials.contains(rel)))
        || clause_plan
            .is_some_and(|plan| plan.filled_reads.iter().any(|rel| partials.contains(rel)));
    let has_late_reads = witness_plan.is_some_and(|plan| plan.has_late_reads == Presence::Present)
        || clause_plan.is_some_and(|plan| plan.has_late_reads == Presence::Present);

    if deferred.contains(&binding) {
        let is_cut = witness_plan.is_some_and(|plan| usize::from(plan.crossing_count) > 0_usize);
        let resolved =
            if reads_partial || (has_late_reads && !partials.is_empty()) || (is_cut && recovered) {
                Verdict::Run
            } else if has_late_reads {
                Verdict::DeferredEmpty
            } else if recovered {
                Verdict::Run
            } else {
                Verdict::DeferredEmpty
            };
        return GuardDecision::Resolved(resolved);
    }
    if recovered || reads_partial {
        return GuardDecision::Resolved(Verdict::Run);
    }
    let Some(plan) = witness_plan else {
        return GuardDecision::Resolved(Verdict::Run);
    };
    if plan.roots.is_empty() {
        return GuardDecision::Resolved(Verdict::Run);
    }
    GuardDecision::Evaluate
}

/// Resolve deferred exclusions and check partial or recovered input before exact screening.
#[derive(Clone)]
pub(super) struct ProbeService<I> {
    /// Measuring adapter shared with the witness pass.
    instruments: I,
}

/// Borrowed per-file row-guard session writer binding owner instrumentation, file, and scratch.
pub(super) struct ProbeSessionWriter<'a, P, F> {
    /// Borrowed owner service supplying instrumentation.
    owner: &'a P,
    /// Bound file.
    file: &'a F,
    /// Worker buffers.
    buffers: &'a mut ScreenScratch,
}

impl<'a, P, F> ProbeSessionWriter<'a, P, F> {
    /// Binds owning instrumentation, open file view, and worker scratch buffers.
    pub(super) fn with(owner: &'a P, file: &'a F, buffers: &'a mut ScreenScratch) -> Self {
        Self {
            owner,
            file,
            buffers,
        }
    }
}

impl<I> Debug for ProbeService<I> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(ProbeService))
            .finish_non_exhaustive()
    }
}

impl<I> ProbeService<I>
where
    I: Instruments,
{
    /// Bind the recorder once when constructing the witness pass.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> ProbeServicePort for ProbeService<I> {
    /// Queue unresolved bindings and return the number already known to require evaluation.
    type Recorder = I;
    fn instruments(&self) -> &I {
        &self.instruments
    }
    type Session<'a, F>
        = ProbeSessionWriter<'a, Self, F>
    where
        Self: 'a,
        F: ScreenFileServicePort + 'a;
}

impl<'a, P, F> From<(&'a P, &'a F, &'a mut ScreenScratch)> for ProbeSessionWriter<'a, P, F> {
    fn from((owner, file, buffers): (&'a P, &'a F, &'a mut ScreenScratch)) -> Self {
        Self::with(owner, file, buffers)
    }
}
impl<I, F: ScreenFileServicePort> ProbeSessionServicePort
    for ProbeSessionWriter<'_, ProbeService<I>, F>
where
    I: Instruments,
{
    fn resolve(
        &mut self,
        screens: &Screens,
        bindings: &[BindingNumber],
        verdicts: &mut [Verdict],
    ) -> Count {
        let mut survivors = 0_usize;
        let mut guards_tried = 0_usize;

        let guard_start = self
            .owner
            .instruments
            .enter(ScreenPoint::ChecksRowGuards.into());
        let partials_cow = self.file.read_in_part();
        let guard_ctx = GuardContext {
            partials: partials_cow.as_ref(),
            parse: self.file.parse(),
        };
        for (idx, (&binding, verdict)) in bindings.iter().zip(verdicts.iter_mut()).enumerate() {
            if *verdict != Verdict::Skip {
                guards_tried = guards_tried.saturating_add(1_usize);
            }
            match evaluate_binding_guard(
                screens,
                binding,
                *verdict,
                &guard_ctx,
                &self.buffers.clauses.deferred_excluded,
            ) {
                GuardDecision::Resolved(resolved) => {
                    *verdict = resolved;
                    if resolved == Verdict::DeferredEmpty
                        && let Some(plan) = screens.program.by_binding.get(&binding)
                        && usize::from(plan.crossing_count) > 0_usize
                    {
                        let count = usize::from(plan.crossing_count);
                        let _old = self
                            .buffers
                            .absent
                            .insert(binding, vec![Presence::Absent; count]);
                    }
                    if resolved == Verdict::Run {
                        survivors = survivors.saturating_add(1_usize);
                    }
                }
                GuardDecision::Evaluate => {
                    self.buffers.eval.active_bindings.push(Count::from(idx));
                }
            }
        }
        self.owner.instruments.leave(
            guard_start,
            &[MeasurementCount {
                name: ScreenCount::RowsIn.into(),
                value: CountAmount::from(u64::try_from(guards_tried).unwrap_or(u64::MAX)),
            }],
        );

        Count::from(survivors)
    }
}
