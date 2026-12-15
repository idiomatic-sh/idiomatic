//! Input roles, multiplicity blindness, and semijoin source analysis.
use crate::expansion::service as expansion;
use crate::expansion::types::Steps;
use crate::passes::concepts::expressions::service as expressions;
use crate::passes::concepts::expressions::types::ReadAlias;
use crate::passes::concepts::reachability::types::{
    Distinctness, InputRole, JoinTestPolicy, KeptSource, MultiplicityView, ProbePatch, RowBehavior,
    Worked,
};
use hashbrown::HashSet;
use instrumentation::Instruments;
use ryo_operators::operator_catalog::service as operator_catalog;
use ryo_operators::{
    CountedRows, OperatorCall, RowCondition, SelectArguments, SelectedColumns, SourceOrdinal,
    StepNumber,
};

/// Return the probed (non-kept) source ordinal of a two-source select.
pub(crate) fn probed_source(kept: KeptSource) -> SourceOrdinal {
    match kept {
        KeptSource::First => SourceOrdinal::from(1_usize),
        KeptSource::Second => SourceOrdinal::from(0_usize),
    }
}

/// Return every input role under which `step` consumes `input`.
fn input_roles(
    step: &OperatorCall,
    reader_inputs: &[StepNumber],
    input: StepNumber,
) -> Vec<InputRole> {
    let mut roles = Vec::new();
    match step {
        OperatorCall::Select(_) => roles.push(InputRole::From),
        OperatorCall::Union(args) => {
            if args.left == input {
                roles.push(InputRole::Left);
            }
            if args.right == input || args.extra.contains(&input) {
                roles.push(InputRole::Right);
            }
        }
        OperatorCall::Intersection(args) | OperatorCall::Difference(args) => {
            if args.left == input {
                roles.push(InputRole::Left);
            }
            if args.right == input {
                roles.push(InputRole::Right);
            }
        }
        OperatorCall::Antijoin(args) => {
            if args.left == input {
                roles.push(InputRole::Left);
            }
            if args.right == input {
                roles.push(InputRole::Right);
            }
        }
        OperatorCall::AsOf(args) => {
            if args.left == input {
                roles.push(InputRole::Left);
            }
            if args.right == input {
                roles.push(InputRole::Right);
            }
        }
        OperatorCall::OrderedMatch(args) => {
            if args.left == input {
                roles.push(InputRole::Left);
            }
            if args.right == input {
                roles.push(InputRole::Right);
            }
        }
        OperatorCall::Axis(args) => {
            if args.from == input {
                roles.push(InputRole::From);
            }
            if args.relation == input {
                roles.push(InputRole::Other);
            }
            if args.domain == input {
                roles.push(InputRole::Other);
            }
        }
        OperatorCall::Closure(_)
        | OperatorCall::Follow(_)
        | OperatorCall::Cycles(_)
        | OperatorCall::OrderedDfs(_)
        | OperatorCall::Worklist(_)
        | OperatorCall::Prefixes(_)
        | OperatorCall::SubtreeClass(_) => roles.push(InputRole::Other),
        OperatorCall::Base(_) | OperatorCall::Rows(_) => {}
        OperatorCall::GroupCount(_)
        | OperatorCall::GroupMin(_)
        | OperatorCall::GroupMax(_)
        | OperatorCall::GroupOrdinal(_)
        | OperatorCall::GroupDigest(_)
        | OperatorCall::Order(_)
        | OperatorCall::Project(_)
        | OperatorCall::Extend(_)
        | OperatorCall::SpanBounds(_)
        | OperatorCall::SpanBetween(_)
        | OperatorCall::Replace(_)
        | OperatorCall::SourceMatches(_)
        | OperatorCall::Capture(_)
        | OperatorCall::Words(_)
        | OperatorCall::Rank(_)
        | OperatorCall::FitsRendered(_)
        | OperatorCall::RenderSyntax(_) => {
            if reader_inputs.contains(&input) {
                roles.push(InputRole::From);
            }
        }
    }
    roles
}

/// Classify whether `step` passes each row of its `from` input through independently.
pub(crate) const fn row_behavior(step: &OperatorCall) -> RowBehavior {
    match step {
        OperatorCall::Extend(_)
        | OperatorCall::SpanBetween(_)
        | OperatorCall::SpanBounds(_)
        | OperatorCall::SourceMatches(_)
        | OperatorCall::Replace(_)
        | OperatorCall::Capture(_)
        | OperatorCall::RenderSyntax(_)
        | OperatorCall::FitsRendered(_) => RowBehavior::RowWise,
        OperatorCall::Antijoin(_)
        | OperatorCall::AsOf(_)
        | OperatorCall::Axis(_)
        | OperatorCall::Base(_)
        | OperatorCall::Closure(_)
        | OperatorCall::Cycles(_)
        | OperatorCall::Difference(_)
        | OperatorCall::Follow(_)
        | OperatorCall::GroupCount(_)
        | OperatorCall::GroupDigest(_)
        | OperatorCall::GroupMax(_)
        | OperatorCall::GroupMin(_)
        | OperatorCall::GroupOrdinal(_)
        | OperatorCall::Intersection(_)
        | OperatorCall::Order(_)
        | OperatorCall::OrderedDfs(_)
        | OperatorCall::OrderedMatch(_)
        | OperatorCall::Prefixes(_)
        | OperatorCall::Project(_)
        | OperatorCall::Rank(_)
        | OperatorCall::Rows(_)
        | OperatorCall::Select(_)
        | OperatorCall::SubtreeClass(_)
        | OperatorCall::Union(_)
        | OperatorCall::Words(_)
        | OperatorCall::Worklist(_) => RowBehavior::Other,
    }
}

/// Classify whether `step` is a `group-count` counting distinct non-empty values.
fn distinctness(step: &OperatorCall) -> Distinctness {
    if matches!(
        step,
        OperatorCall::GroupCount(count)
            if matches!(&count.distinct, CountedRows::Distinct(column) if !column.as_ref().is_empty())
    ) {
        Distinctness::Distinct
    } else {
        Distinctness::AllRows
    }
}

/// Classify whether no consumer of `step` can observe duplicate rows.
pub(crate) fn multiplicity_view(
    steps: &Steps,
    memo: &mut [Worked],
    step: StepNumber,
) -> MultiplicityView {
    let index = usize::from(step);
    match memo.get(index).copied() {
        Some(Worked::Holds) => return MultiplicityView::Blind,
        Some(Worked::Fails) => return MultiplicityView::Observing,
        Some(Worked::Open) | None => {}
    }
    let all_calls = expansion::calls(steps);
    let mut view = MultiplicityView::Blind;
    for &reader in expansion::readers(steps, step) {
        let Some(read_step) = all_calls.get(usize::from(reader)) else {
            continue;
        };
        let reader_inputs = steps
            .as_ref()
            .inputs
            .get(usize::from(reader))
            .map_or(&[][..], Vec::as_slice);
        for role in input_roles(read_step, reader_inputs, step) {
            let passes = match read_step {
                OperatorCall::Antijoin(_) if role == InputRole::Right => MultiplicityView::Blind,
                OperatorCall::Union(_)
                | OperatorCall::Project(_)
                | OperatorCall::GroupOrdinal(_) => MultiplicityView::Blind,
                OperatorCall::GroupCount(_)
                    if distinctness(read_step) == Distinctness::Distinct =>
                {
                    MultiplicityView::Blind
                }
                OperatorCall::Select(_) => multiplicity_view(steps, memo, reader),
                OperatorCall::Antijoin(_) if role == InputRole::Left => {
                    multiplicity_view(steps, memo, reader)
                }
                OperatorCall::Axis(_) if role == InputRole::From => {
                    multiplicity_view(steps, memo, reader)
                }
                other @ (OperatorCall::Extend(_)
                | OperatorCall::SpanBetween(_)
                | OperatorCall::SpanBounds(_)
                | OperatorCall::SourceMatches(_)
                | OperatorCall::Replace(_)
                | OperatorCall::Capture(_)
                | OperatorCall::RenderSyntax(_)
                | OperatorCall::FitsRendered(_))
                    if row_behavior(other) == RowBehavior::RowWise && role == InputRole::From =>
                {
                    multiplicity_view(steps, memo, reader)
                }
                OperatorCall::Antijoin(_)
                | OperatorCall::AsOf(_)
                | OperatorCall::Axis(_)
                | OperatorCall::Base(_)
                | OperatorCall::Capture(_)
                | OperatorCall::Closure(_)
                | OperatorCall::Cycles(_)
                | OperatorCall::Difference(_)
                | OperatorCall::Extend(_)
                | OperatorCall::FitsRendered(_)
                | OperatorCall::Follow(_)
                | OperatorCall::GroupCount(_)
                | OperatorCall::GroupDigest(_)
                | OperatorCall::GroupMax(_)
                | OperatorCall::GroupMin(_)
                | OperatorCall::Intersection(_)
                | OperatorCall::Order(_)
                | OperatorCall::OrderedDfs(_)
                | OperatorCall::OrderedMatch(_)
                | OperatorCall::Prefixes(_)
                | OperatorCall::Rank(_)
                | OperatorCall::RenderSyntax(_)
                | OperatorCall::Replace(_)
                | OperatorCall::Rows(_)
                | OperatorCall::SourceMatches(_)
                | OperatorCall::SpanBetween(_)
                | OperatorCall::SpanBounds(_)
                | OperatorCall::SubtreeClass(_)
                | OperatorCall::Words(_)
                | OperatorCall::Worklist(_) => MultiplicityView::Observing,
            };
            if passes == MultiplicityView::Observing {
                view = MultiplicityView::Observing;
            }
        }
    }
    if let Some(slot) = memo.get_mut(index) {
        *slot = match view {
            MultiplicityView::Blind => Worked::Holds,
            MultiplicityView::Observing => Worked::Fails,
        };
    }
    view
}

/// Return the kept source side of a two-source semijoin candidate.
pub(crate) fn kept_source(select: &SelectArguments, policy: JoinTestPolicy) -> Option<KeptSource> {
    let SelectedColumns::Items(items) = &select.columns else {
        return None;
    };
    let [first, second] = select.sources.as_slice() else {
        return None;
    };
    let aliases = [
        expressions::read_alias(&first.alias),
        expressions::read_alias(&second.alias),
    ];
    let [first_alias, second_alias] = &aliases;
    if aliases.contains(&ReadAlias::Unaliased) || first_alias == second_alias {
        return None;
    }
    let mut read: HashSet<ReadAlias> = HashSet::new();
    for item in operator_catalog::items(items) {
        read.extend(expressions::aliases_read(&item.value));
    }
    if policy == JoinTestPolicy::Required {
        let both = match &select.condition {
            RowCondition::Every => false,
            RowCondition::Tested(condition) => expressions::conjuncts(condition.as_ref())
                .into_iter()
                .any(|test| {
                    let reads = expressions::aliases_read(test);
                    aliases.iter().all(|alias| reads.contains(alias))
                }),
        };
        if !both {
            return None;
        }
    }
    let mut only = read.into_iter();
    match (only.next(), only.next()) {
        (Some(alias), None) if &alias == first_alias => Some(KeptSource::First),
        (Some(alias), None) if &alias == second_alias => Some(KeptSource::Second),
        (Some(_) | None, Some(_) | None) => None,
    }
}

/// Find two-source selects whose readers cannot observe duplicate rows.
#[derive(Debug)]
pub(crate) struct SemijoinAnalysis<I> {
    /// Shared with the enclosing semijoin pass.
    instruments: I,
}

impl<I: Instruments> SemijoinAnalysis<I> {
    /// Bind the adapter for all packs.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }

    /// Follow readers once per pack and return only eligible probe sides.
    pub(crate) fn find_probes(&self, steps: &Steps) -> Vec<ProbePatch> {
        let point = concat!(module_path!(), stringify!(::find_probes)).into();
        self.instruments.measure(point, || {
            let all_calls = expansion::calls(steps);
            let mut memo = vec![Worked::Open; all_calls.len()];
            all_calls
                .iter()
                .enumerate()
                .filter_map(|(place, step)| {
                    let OperatorCall::Select(select) = step else {
                        return None;
                    };
                    let step_number = StepNumber::from(place);
                    let kept = kept_source(select, JoinTestPolicy::Required)?;
                    if multiplicity_view(steps, &mut memo, step_number) != MultiplicityView::Blind {
                        return None;
                    }
                    Some(ProbePatch {
                        step: step_number,
                        probed: probed_source(kept),
                    })
                })
                .collect()
        })
    }
}
