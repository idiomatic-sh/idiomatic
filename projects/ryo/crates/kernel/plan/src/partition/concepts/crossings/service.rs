//! Rule cut construction and backward file-subject column propagation.

use crate::expansion::service::{calls, emit, shape};
use crate::expansion::types::Steps;
use crate::lower::types::RuleEmit;
use crate::partition::concepts::anchors::service::{all_bases_scope_only, has_unsliced_host};
use crate::partition::concepts::anchors::types::{ScopeOnly, UnslicedHost};
use crate::partition::concepts::columns::service::{
    find_column_index, locality_at, reach_at, select_output_column, shape_column, step_inputs_of,
};
use crate::partition::concepts::columns::types::{Locality, StepReach};
use crate::partition::concepts::crossings::types::SubjectUse;
use crate::partition::concepts::demand::service::{CrossingDemand, collect_ancestor_domains};
use crate::partition::concepts::filters::service::CrossingFilters;
use crate::partition::types::{Crossing, CrossingBound, Cut, RuleCut};
use instrumentation::Instruments;
use ryo_operators::{OperatorCall, RuleOrdinal, StepNumber, StepScope, SubjectScope};
use ryo_table::{CellKind, ColumnNumber, NameText};
use std::collections::BTreeSet;

/// Determine the cut and the dependencies that cross the file boundary.
#[derive(Debug)]
pub(crate) struct RuleCuts<I> {
    /// Infer node bounds on inputs consumed across the cut.
    demand: CrossingDemand<I>,
    /// Projection and key analysis for each crossing.
    filters: CrossingFilters<I>,
    /// Shared with the enclosing partition service.
    instruments: I,
}

impl<I: Instruments> RuleCuts<I> {
    /// Bind the recorder once for the lifetime of the planner.
    pub(crate) fn new(instruments: I) -> Self {
        Self {
            demand: CrossingDemand::new(instruments.clone()),
            filters: CrossingFilters::new(instruments.clone()),
            instruments,
        }
    }

    /// Compute `RuleCut::{FileLocal, ProjectOnly, Split}` and all crossings for one rule.
    pub(crate) fn compute_rule_cut(
        &self,
        steps: &Steps,
        rule: RuleOrdinal,
        local: &[Locality],
        scopes: &[StepScope],
    ) -> RuleCut {
        self.instruments.measure(
            concat!(module_path!(), stringify!(::compute_rule_cut)).into(),
            || {
                let RuleEmit::Written(written_emit) = emit(steps, rule) else {
                    return RuleCut::ProjectOnly;
                };
                if all_bases_scope_only(steps) == ScopeOnly::Yes {
                    return RuleCut::ProjectOnly;
                }
                let emit_step = written_emit.step;
                let cross_emit = locality_at(local, emit_step) != Locality::Local;
                let wide = cross_emit || has_unsliced_host(steps, local) == UnslicedHost::Present;
                if !wide {
                    return RuleCut::FileLocal;
                }
                let count = calls(steps).len();
                let mut reached = vec![StepReach::Unreached; count];
                if let Some(slot) = reached.get_mut(usize::from(emit_step)) {
                    *slot = StepReach::Reached;
                }
                for place in (0..count).rev() {
                    let step_num = StepNumber::from(place);
                    if reach_at(&reached, step_num) == StepReach::Reached
                        && locality_at(local, step_num) != Locality::Local
                    {
                        for &src in step_inputs_of(steps, step_num) {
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
                let ancestor = collect_ancestor_domains(steps, rule, local, &reached, &input_set);
                let reach = self
                    .demand
                    .collect_reach_domains(steps, rule, local, &reached, &input_set);
                let subjects = compute_subject_scopes(steps, rule, &input_set);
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
                            shape: shape(steps, source).clone(),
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
    for place in 0..calls(steps).len() {
        let step_num = StepNumber::from(place);
        if reach_at(reached, step_num) == StepReach::Reached
            && locality_at(local, step_num) != Locality::Local
        {
            for &src in step_inputs_of(steps, step_num) {
                if locality_at(local, src) == Locality::Local {
                    let _inserted = input_set.insert(src);
                }
            }
        }
    }
    if locality_at(local, emit_step) == Locality::Local {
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
    let count = calls(steps).len();
    let mut out = vec![Vec::new(); count];
    for place in 0..count {
        let step_num = StepNumber::from(place);
        if reach_at(reached, step_num) != StepReach::Reached
            || locality_at(local, step_num) == Locality::Local
        {
            continue;
        }
        for &src in step_inputs_of(steps, step_num) {
            if let Some(list) = out.get_mut(usize::from(src))
                && list.last() != Some(&step_num)
            {
                list.push(step_num);
            }
        }
    }
    out
}

/// Merge one downstream observation into the subject-use lattice.
fn observe_subject(state: &mut SubjectUse, column: Option<ColumnNumber>) {
    let seen = column.map_or(SubjectUse::Whole, SubjectUse::File);
    *state = match (*state, seen) {
        (SubjectUse::Unseen, next) => next,
        (SubjectUse::File(prev), SubjectUse::File(next)) if prev == next => SubjectUse::File(prev),
        (SubjectUse::Whole, _)
        | (SubjectUse::File(_), SubjectUse::Whole | SubjectUse::File(_) | SubjectUse::Unseen) => {
            SubjectUse::Whole
        }
    };
}

/// Propagate final file-subject column backward to crossing inputs.
pub(crate) fn compute_subject_scopes(
    steps: &Steps,
    rule: RuleOrdinal,
    cut: &BTreeSet<StepNumber>,
) -> Vec<SubjectUse> {
    let count = calls(steps).len();
    let mut uses = vec![SubjectUse::Unseen; count];
    if let RuleEmit::Written(written) = emit(steps, rule) {
        let emit_shape = shape(steps, written.step);
        let col = find_column_index(emit_shape, NameText::from(written.subject.as_ref())).filter(
            |&found| {
                shape_column(emit_shape, found).is_some_and(|item| item.kind == CellKind::File)
            },
        );
        if let Some(slot) = uses.get_mut(usize::from(written.step)) {
            observe_subject(slot, col);
        }
    }
    for place in (0..count).rev() {
        let step_num = StepNumber::from(place);
        let step_inputs = step_inputs_of(steps, step_num);
        if cut.contains(&step_num) || step_inputs.is_empty() {
            continue;
        }
        match uses.get(place).copied().unwrap_or(SubjectUse::Unseen) {
            SubjectUse::Unseen => {}
            SubjectUse::Whole => {
                for &src in step_inputs {
                    if let Some(slot) = uses.get_mut(usize::from(src)) {
                        observe_subject(slot, None);
                    }
                }
            }
            SubjectUse::File(col) => {
                let mapped = subject_input_columns(steps, step_num, col);
                for (&src, key) in step_inputs.iter().zip(mapped) {
                    if let Some(slot) = uses.get_mut(usize::from(src)) {
                        observe_subject(slot, key);
                    }
                }
            }
        }
    }
    uses
}

/// Map a preserved file-subject output column back to each direct input step of `place`.
fn subject_input_columns(
    steps: &Steps,
    place: StepNumber,
    col: ColumnNumber,
) -> Vec<Option<ColumnNumber>> {
    let step_inputs = step_inputs_of(steps, place);
    let mut out = vec![None; step_inputs.len()];
    if step_inputs.is_empty() {
        return out;
    }
    let Some(call) = calls(steps).get(usize::from(place)) else {
        return out;
    };
    if let OperatorCall::Select(select) = call {
        if let Some(resolved) = select_output_column(steps, select, col)
            && resolved.kind == CellKind::File
            && let Some(src_entry) = select.sources.get(usize::from(resolved.source))
            && let Some(slot) = step_inputs.iter().position(|&step| step == src_entry.step)
            && let Some(cell) = out.get_mut(slot)
        {
            *cell = Some(resolved.column);
        }
        return out;
    }
    let Some(col_name) = shape_column(shape(steps, place), col)
        .map(|col_item| NameText::from(col_item.name.as_ref()))
    else {
        return out;
    };
    for (slot, &src) in step_inputs.iter().enumerate() {
        if let Some(cell) = out.get_mut(slot) {
            *cell = map_non_select_subject(steps, call, src, col, col_name);
        }
    }
    out
}

/// Map a preserved file-subject column for a non-select operator back to one input step.
fn map_non_select_subject(
    steps: &Steps,
    call: &OperatorCall,
    src: StepNumber,
    col: ColumnNumber,
    col_name: NameText<'_>,
) -> Option<ColumnNumber> {
    let src_shape = shape(steps, src);
    let inherited = || {
        find_column_index(src_shape, col_name).filter(|&found| {
            shape_column(src_shape, found).is_some_and(|item| item.kind == CellKind::File)
        })
    };
    if matches!(call, OperatorCall::Union(_) | OperatorCall::Project(_)) {
        inherited()
    } else if matches!(
        call,
        OperatorCall::Capture(_)
            | OperatorCall::Extend(_)
            | OperatorCall::SpanBounds(_)
            | OperatorCall::Words(_)
    ) {
        (shape_column(src_shape, col).map(|item| item.kind) == Some(CellKind::File)).then_some(col)
    } else if let OperatorCall::Axis(axis) = call
        && axis.from == src
        && axis.domain != src
        && axis.relation != src
    {
        inherited()
    } else if let OperatorCall::GroupCount(args) = call {
        args.keys
            .iter()
            .any(|key| NameText::from(key.as_ref()) == col_name)
            .then(inherited)
            .flatten()
    } else if let OperatorCall::GroupDigest(args) = call {
        args.keys
            .iter()
            .any(|key| NameText::from(key.as_ref()) == col_name)
            .then(inherited)
            .flatten()
    } else if let OperatorCall::Antijoin(anti) = call
        && anti.left != anti.right
    {
        if anti.left == src {
            inherited()
        } else {
            let (_, right_key) = anti
                .left_on
                .iter()
                .zip(&anti.right_on)
                .find(|(left_key, _)| NameText::from(left_key.as_ref()) == col_name)?;
            find_column_index(src_shape, NameText::from(right_key.as_ref())).filter(|&found| {
                shape_column(src_shape, found).is_some_and(|item| item.kind == CellKind::File)
            })
        }
    } else {
        None
    }
}
