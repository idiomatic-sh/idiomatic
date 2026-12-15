//! Semijoin and count marking passes over select steps.
use super::interface::SelectMarksServicePort;
use crate::expansion::service as expansion;
use crate::expansion::types::Steps;
use crate::lower::constants::{PlanCount, PlanPoint};
use crate::passes::concepts::plan_expressions::types::MarkCount;
use crate::passes::concepts::reachability::interface::ReachabilityServicePort;
use crate::passes::concepts::reachability::types::{JoinTestPolicy, ProbePatch};
use instrumentation::{Instruments, MeasurementCount};
use rustc_hash::FxHashSet;
use ryo_operators::{
    CountMark, CountedRows, OperatorCall, ProbeMark, StepInputs, StepNumber, UnionArguments,
};
use ryo_tree::tree_read::types::Presence;

impl From<MarkCount> for MeasurementCount {
    fn from(count: MarkCount) -> Self {
        Self {
            name: PlanCount::RowsOut.into(),
            value: u64::try_from(count.0).unwrap_or(u64::MAX).into(),
        }
    }
}
/// Flatten nested unions and mark semijoins and counted selects.
#[derive(Clone, Debug)]
pub(super) struct SelectMarksService<I, R> {
    /// The selected recorder.
    instruments: I,
    /// Determine which consumers observe multiplicity.
    analysis: R,
}

impl<I: Instruments, R: ReachabilityServicePort> SelectMarksService<I, R> {
    /// Bind the selected instruments and collaborators once for all packs.
    pub(super) fn new(instruments: I, analysis: R) -> Self {
        Self {
            instruments,
            analysis,
        }
    }
}

impl<I: Instruments, R: ReachabilityServicePort> SelectMarksServicePort
    for SelectMarksService<I, R>
{
    /// Flatten associative single-consumer `Union` chains into N-ary unions and deduplicate inputs.
    fn flatten_unions(&self, steps: &mut Steps) -> MarkCount {
        let total = expansion::calls(steps).len();
        let mut flattened = 0_usize;
        for place in 0..total {
            let step_number = StepNumber::from(place);
            let orig = {
                let Some(OperatorCall::Union(args)) = expansion::calls(steps).get(place) else {
                    continue;
                };
                let mut list = Vec::with_capacity(2 + args.extra.len());
                list.push(args.left);
                list.push(args.right);
                list.extend_from_slice(&args.extra);
                list
            };
            let mut flat = Vec::with_capacity(orig.len());
            let mut seen = FxHashSet::default();
            let mut changed = false;
            for src in orig {
                let can_flatten = matches!(
                    expansion::calls(steps).get(usize::from(src)),
                    Some(OperatorCall::Union(_))
                ) && expansion::emitted(steps, src) == Presence::Absent
                    && expansion::readers(steps, src) == [step_number];
                if can_flatten
                    && let Some(OperatorCall::Union(child)) =
                        expansion::calls(steps).get(usize::from(src))
                {
                    changed = true;
                    for grand in std::iter::once(child.left)
                        .chain(std::iter::once(child.right))
                        .chain(child.extra.iter().copied())
                    {
                        if seen.insert(grand) {
                            flat.push(grand);
                        }
                    }
                } else if seen.insert(src) {
                    flat.push(src);
                } else {
                    changed = true;
                }
            }
            if !changed {
                continue;
            }
            let (call, inputs) = match flat.as_slice() {
                [only] => (
                    OperatorCall::Union(UnionArguments {
                        left: *only,
                        right: *only,
                        extra: Vec::new(),
                    }),
                    StepInputs(vec![*only, *only]),
                ),
                [first, second, rest @ ..] => (
                    OperatorCall::Union(UnionArguments {
                        left: *first,
                        right: *second,
                        extra: rest.to_vec(),
                    }),
                    StepInputs(flat),
                ),
                [] => continue,
            };
            expansion::replace(steps, step_number, call, inputs);
            flattened += 1;
        }
        MarkCount(flattened)
    }
    /// Mark every eligible two-source select as a semijoin.
    fn mark_semijoins(&self, steps: &mut Steps) {
        let start = self.instruments.enter(PlanPoint::PassSemijoins.into());
        let patches = self.analysis.find_probes(steps);
        apply_probes(steps, &patches, CountMark::Unmarked);
        self.instruments
            .leave(start, &[MarkCount(patches.len()).into()]);
    }
    /// Mark every eligible select feeding a non-distinct `group-count` as counted.
    fn mark_counts(&self, steps: &mut Steps) -> MarkCount {
        let all_calls = expansion::calls(steps);
        let patches: Vec<ProbePatch> = all_calls
            .iter()
            .enumerate()
            .filter_map(|(place, step)| {
                let OperatorCall::Select(select) = step else {
                    return None;
                };
                let step_number = StepNumber::from(place);
                if expansion::emitted(steps, step_number) == Presence::Present {
                    return None;
                }
                let [reader] = expansion::readers(steps, step_number) else {
                    return None;
                };
                if let OperatorCall::GroupCount(count) = all_calls.get(usize::from(*reader))?
                    && count.from == step_number
                    && !matches!(
                        &count.distinct,
                        CountedRows::Distinct(column) if !column.as_ref().is_empty()
                    )
                {
                    let kept = self
                        .analysis
                        .kept_source(select, JoinTestPolicy::Optional)?;
                    Some(ProbePatch {
                        step: step_number,
                        probed: self.analysis.probed_source(kept),
                    })
                } else {
                    None
                }
            })
            .collect();
        apply_probes(steps, &patches, CountMark::Counted);
        MarkCount(patches.len())
    }
}

/// Mark the selected side and preserve the original input edges.
fn apply_probes(steps: &mut Steps, patches: &[ProbePatch], count: CountMark) {
    for patch in patches {
        if let Some(OperatorCall::Select(select)) =
            expansion::calls(steps).get(usize::from(patch.step))
        {
            let mut next = select.clone();
            next.probe = ProbeMark::Probed(patch.probed);
            if count == CountMark::Counted {
                next.count = count;
            }
            let call = OperatorCall::Select(next);
            let next_inputs = StepInputs(
                steps
                    .as_ref()
                    .inputs
                    .get(usize::from(patch.step))
                    .cloned()
                    .unwrap_or_default(),
            );
            expansion::replace(steps, patch.step, call, next_inputs);
        }
    }
}
