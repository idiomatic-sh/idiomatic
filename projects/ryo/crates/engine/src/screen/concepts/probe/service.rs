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
        let resolved = if reads_partial || (has_late_reads && !partials.is_empty()) {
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

/// Bound per-file row-guard session state borrowing the file and exclusive buffers.
pub(super) struct ProbeSessionState<'a, F> {
    /// Bound file.
    pub(super) file: &'a F,
    /// Worker buffers.
    pub(super) buffers: &'a mut ScreenScratch,
}

/// Resolve deferred exclusions and check partial or recovered input before exact screening.
pub(super) struct ProbeService<P, State = ()> {
    /// Measuring adapter shared with the witness pass (borrowed `&I` on active sessions).
    policies: P,
    /// Idle `()` on root service, or active per-file borrows on a session.
    state: State,
}

impl<P, State> Debug for ProbeService<P, State> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(ProbeService))
            .finish_non_exhaustive()
    }
}

impl<P: Clone> Clone for ProbeService<P> {
    fn clone(&self) -> Self {
        Self {
            policies: self.policies.clone(),
            state: (),
        }
    }
}

impl<P> AsRef<P> for ProbeService<P> {
    fn as_ref(&self) -> &P {
        &self.policies
    }
}

impl<I> ProbeService<I>
where
    I: Instruments,
{
    /// Bind the recorder once when constructing the witness pass.
    pub(super) const fn new(instruments: I) -> Self {
        Self {
            policies: instruments,
            state: (),
        }
    }
}

impl<I: Instruments> ProbeServicePort for ProbeService<I> {
    /// Queue unresolved bindings and return the number already known to require evaluation.
    type Recorder = I;
    fn instruments(&self) -> &I {
        &self.policies
    }
    type Session<'a, F>
        = ProbeService<&'a I, ProbeSessionState<'a, F>>
    where
        Self: 'a,
        F: ScreenFileServicePort + 'a;
}

impl<'a, S, P, F> From<(&'a S, &'a F, &'a mut ScreenScratch)>
    for ProbeService<&'a P, ProbeSessionState<'a, F>>
where
    S: AsRef<P>,
{
    fn from((owner, file, buffers): (&'a S, &'a F, &'a mut ScreenScratch)) -> Self {
        Self {
            policies: owner.as_ref(),
            state: ProbeSessionState { file, buffers },
        }
    }
}
impl<I, F: ScreenFileServicePort> ProbeSessionServicePort
    for ProbeService<&'_ I, ProbeSessionState<'_, F>>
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

        let guard_start = self.policies.enter(ScreenPoint::ChecksRowGuards.into());
        let partials_cow = self.state.file.read_in_part();
        let guard_ctx = GuardContext {
            partials: partials_cow.as_ref(),
            parse: self.state.file.parse(),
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
                &self.state.buffers.clauses.deferred_excluded,
            ) {
                GuardDecision::Resolved(resolved) => {
                    *verdict = resolved;
                    if resolved == Verdict::Run {
                        survivors = survivors.saturating_add(1_usize);
                    }
                }
                GuardDecision::Evaluate => {
                    self.state
                        .buffers
                        .eval
                        .active_bindings
                        .push(Count::from(idx));
                }
            }
        }
        self.policies.leave(
            guard_start,
            &[MeasurementCount {
                name: ScreenCount::RowsIn.into(),
                value: CountAmount::from(u64::try_from(guards_tried).unwrap_or(u64::MAX)),
            }],
        );

        Count::from(survivors)
    }
}
