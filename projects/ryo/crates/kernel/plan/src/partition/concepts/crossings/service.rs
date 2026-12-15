//! Rule cut construction and crossing assembly.
use super::interface::CrossingsServicePort;
use crate::expansion::service as expansion;
use crate::expansion::types::Steps;
use crate::lower::types::RuleEmit;
use crate::partition::concepts::anchors::service as anchors;
use crate::partition::concepts::anchors::types::{ScopeOnly, UnslicedHost};
use crate::partition::concepts::columns::interface::ColumnsServicePort;
use crate::partition::concepts::columns::service as columns;
use crate::partition::concepts::columns::types::{Locality, StepReach, SubjectUse};
use crate::partition::concepts::demand::interface::DemandServicePort;
use crate::partition::concepts::demand::service as demand;
use crate::partition::concepts::filters::interface::FiltersServicePort;
use crate::partition::types::{Crossing, CrossingBound, Cut, RuleCut};
use instrumentation::Instruments;
use ryo_operators::{RuleOrdinal, StepNumber, StepScope, SubjectScope};
use std::collections::BTreeSet;

/// Determine the cut and the dependencies that cross the file boundary.
#[derive(Debug)]
pub(super) struct CrossingsService<I, Demand, Subjects, Filters> {
    /// Infer node bounds on inputs consumed across the cut.
    demand: Demand,
    /// Track file columns through the rule.
    subjects: Subjects,
    /// Projection and key analysis for each crossing.
    filters: Filters,
    /// Shared with the enclosing partition service.
    instruments: I,
}

impl<
    I: Instruments,
    Demand: DemandServicePort,
    Subjects: ColumnsServicePort,
    Filters: FiltersServicePort,
> CrossingsService<I, Demand, Subjects, Filters>
{
    /// Bind the supplied recorder and direct collaborators.
    pub(super) const fn new(
        instruments: I,
        demand: Demand,
        subjects: Subjects,
        filters: Filters,
    ) -> Self {
        Self {
            demand,
            subjects,
            filters,
            instruments,
        }
    }
}

impl<
    I: Instruments,
    Demand: DemandServicePort,
    Subjects: ColumnsServicePort,
    Filters: FiltersServicePort,
> CrossingsServicePort for CrossingsService<I, Demand, Subjects, Filters>
{
    /// Compute `RuleCut::{FileLocal, ProjectOnly, Split}` and all crossings for one rule.
    fn compute_rule_cut(
        &self,
        steps: &Steps,
        rule: RuleOrdinal,
        local: &[Locality],
        scopes: &[StepScope],
    ) -> RuleCut {
        self.instruments.measure(
            concat!(module_path!(), stringify!(::compute_rule_cut)).into(),
            || {
                let RuleEmit::Written(written_emit) = expansion::emit(steps, rule) else {
                    return RuleCut::ProjectOnly;
                };
                if anchors::all_bases_scope_only(steps) == ScopeOnly::Yes {
                    return RuleCut::ProjectOnly;
                }
                let emit_step = written_emit.step;
                let cross_emit = columns::locality_at(local, emit_step) != Locality::Local;
                let wide =
                    cross_emit || anchors::has_unsliced_host(steps, local) == UnslicedHost::Present;
                if !wide {
                    return RuleCut::FileLocal;
                }
                let count = expansion::calls(steps).len();
                let mut reached = vec![StepReach::Unreached; count];
                if let Some(slot) = reached.get_mut(usize::from(emit_step)) {
                    *slot = StepReach::Reached;
                }
                for place in (0..count).rev() {
                    let step_num = StepNumber::from(place);
                    if columns::reach_at(&reached, step_num) == StepReach::Reached
                        && columns::locality_at(local, step_num) != Locality::Local
                    {
                        for &src in columns::step_inputs_of(steps, step_num) {
                            if let Some(slot) = reached.get_mut(usize::from(src)) {
                                *slot = StepReach::Reached;
                            }
                        }
                    }
                }
                let input_set = collect_crossing_inputs(steps, local, &reached, emit_step);
                if input_set.is_empty() && cross_emit {
                    return RuleCut::ProjectOnly;
                }
                let cross_readers = collect_cross_readers(steps, local, &reached);
                let keyed = self
                    .demand
                    .collect_keyed_domains(steps, rule, local, &reached, &input_set);
                let ancestor =
                    demand::collect_ancestor_domains(steps, rule, local, &reached, &input_set);
                let reach = self
                    .demand
                    .collect_reach_domains(steps, rule, local, &reached, &input_set);
                let subjects = self
                    .subjects
                    .compute_subject_scopes(steps, rule, &input_set);
                let crossing = input_set
                    .iter()
                    .map(|&source| {
                        let source_idx = usize::from(source);
                        let reader_slice =
                            cross_readers.get(source_idx).map_or(&[][..], Vec::as_slice);
                        let projection =
                            self.filters
                                .project_crossing(steps, rule, source, reader_slice);
                        let bound = if let Some(&domain) = ancestor.get(&source) {
                            CrossingBound::BelowAncestorDomain(domain)
                        } else if let Some(demand) = keyed.get(&source) {
                            CrossingBound::KeyedBy {
                                column: demand.column,
                                nodes: demand.nodes.clone(),
                            }
                        } else if let Some(nodes) = reach.get(&source) {
                            CrossingBound::Reachable(nodes.clone())
                        } else {
                            CrossingBound::All
                        };
                        let subject = match subjects
                            .get(source_idx)
                            .copied()
                            .unwrap_or(SubjectUse::Unseen)
                        {
                            SubjectUse::File(column) => SubjectScope::AdmittedBy(column),
                            SubjectUse::Unseen | SubjectUse::Whole => SubjectScope::AllRows,
                        };
                        Crossing {
                            step: source,
                            columns: projection.columns,
                            keys: projection.keys,
                            bound,
                            subject,
                            shape: expansion::shape(steps, source).clone(),
                        }
                    })
                    .collect();
                RuleCut::Split(Cut {
                    steps: scopes.to_vec(),
                    crossing,
                    emit: scopes
                        .get(usize::from(emit_step))
                        .copied()
                        .unwrap_or(StepScope::CrossFile),
                })
            },
        )
    }
}

/// Collect the sorted set of file-local steps consumed across the cut.
fn collect_crossing_inputs(
    steps: &Steps,
    local: &[Locality],
    reached: &[StepReach],
    emit_step: StepNumber,
) -> BTreeSet<StepNumber> {
    let mut input_set = BTreeSet::new();
    for place in 0..expansion::calls(steps).len() {
        let step_num = StepNumber::from(place);
        if columns::reach_at(reached, step_num) == StepReach::Reached
            && columns::locality_at(local, step_num) != Locality::Local
        {
            for &src in columns::step_inputs_of(steps, step_num) {
                if columns::locality_at(local, src) == Locality::Local {
                    let _inserted = input_set.insert(src);
                }
            }
        }
    }
    if columns::locality_at(local, emit_step) == Locality::Local {
        let _inserted = input_set.insert(emit_step);
    }
    input_set
}

/// Build per-source list of reached cross-file reader steps in step order.
fn collect_cross_readers(
    steps: &Steps,
    local: &[Locality],
    reached: &[StepReach],
) -> Vec<Vec<StepNumber>> {
    let count = expansion::calls(steps).len();
    let mut out = vec![Vec::new(); count];
    for place in 0..count {
        let step_num = StepNumber::from(place);
        if columns::reach_at(reached, step_num) != StepReach::Reached
            || columns::locality_at(local, step_num) == Locality::Local
        {
            continue;
        }
        for &src in columns::step_inputs_of(steps, step_num) {
            if let Some(list) = out.get_mut(usize::from(src))
                && list.last() != Some(&step_num)
            {
                list.push(step_num);
            }
        }
    }
    out
}
