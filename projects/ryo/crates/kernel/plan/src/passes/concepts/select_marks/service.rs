//! Semijoin and count marking passes over select steps.
use crate::expansion::service as expansion;
use crate::expansion::types::Steps;
use crate::lower::constants::{PlanCount, PlanPoint};
use crate::passes::concepts::expressions::service as expressions;
use crate::passes::concepts::expressions::types::MarkCount;
use crate::passes::concepts::reachability::service as reachability;
use crate::passes::concepts::reachability::service::SemijoinAnalysis;
use crate::passes::concepts::reachability::types::{JoinTestPolicy, ProbePatch};
use instrumentation::{Instruments, MeasurementCount};
use rustc_hash::FxHashSet;
use ryo_operators::{
    CountMark, CountedRows, OperatorCall, ProbeMark, StepInputs, StepNumber, UnionArguments,
};
use ryo_tree::tree_read::types::Presence;

/// Flatten associative single-consumer `Union` chains into N-ary unions and deduplicate inputs.
pub(crate) fn flatten_unions(steps: &mut Steps) -> MarkCount {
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
                crate::expansion::service::calls(steps).get(usize::from(src)),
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

impl From<MarkCount> for MeasurementCount {
    fn from(count: MarkCount) -> Self {
        Self {
            name: PlanCount::RowsOut.into(),
            value: u64::try_from(count.0).unwrap_or(u64::MAX).into(),
        }
    }
}

/// Select rewrites that preserve the multiplicity observed by downstream readers.
#[derive(Debug)]
pub(crate) struct SelectMarks<I> {
    /// Resolve eligible probe sides before mutating any select.
    analysis: SemijoinAnalysis<I>,
    /// Shared with the enclosing pass sequence.
    instruments: I,
}

impl<I: Instruments> SelectMarks<I> {
    /// Bind the recorder once for every pack handled by the planner.
    pub(crate) fn new(instruments: I) -> Self {
        Self {
            analysis: SemijoinAnalysis::new(instruments.clone()),
            instruments,
        }
    }

    /// Mark every eligible two-source select as a semijoin.
    pub(crate) fn mark_semijoins(&self, steps: &mut Steps) {
        let start = self.instruments.enter(PlanPoint::PassSemijoins.into());
        let patches = self.analysis.find_probes(steps);
        for patch in &patches {
            if let Some(OperatorCall::Select(select)) =
                expansion::calls(steps).get(usize::from(patch.step))
            {
                let mut next = select.clone();
                next.probe = ProbeMark::Probed(patch.probed);
                let call = OperatorCall::Select(next);
                let next_inputs = expressions::step_inputs(steps, patch.step);
                expansion::replace(steps, patch.step, call, next_inputs);
            }
        }
        self.instruments
            .leave(start, &[MarkCount(patches.len()).into()]);
    }
}

/// Mark every eligible select feeding a non-distinct `group-count` as counted.
pub(crate) fn mark_counts(steps: &mut Steps) -> MarkCount {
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
                let kept = reachability::kept_source(select, JoinTestPolicy::Optional)?;
                Some(ProbePatch {
                    step: step_number,
                    probed: reachability::probed_source(kept),
                })
            } else {
                None
            }
        })
        .collect();
    for patch in &patches {
        if let Some(OperatorCall::Select(select)) =
            expansion::calls(steps).get(usize::from(patch.step))
        {
            let mut next = select.clone();
            next.probe = ProbeMark::Probed(patch.probed);
            next.count = CountMark::Counted;
            let call = OperatorCall::Select(next);
            let next_inputs = expressions::step_inputs(steps, patch.step);
            expansion::replace(steps, patch.step, call, next_inputs);
        }
    }
    MarkCount(patches.len())
}
