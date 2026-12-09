//! Owner-side binding service, `BoundPrograms` constructor, and read-only selectors.

use super::constants::{ACCEPTED, REFUSED, ROWS_IN, ROWS_OUT};
use super::interface::Bind;
use super::types::{
    BindEntry, BindLanguage, BindRequest, BoundCrossing, BoundEmit, BoundPrograms, BoundRule,
    BoundState, InputSource, RuleReads,
};
use crate::bind::concepts::classification::service::{
    classify_binding, fill_remaining_ordinary_inputs,
};
use crate::bind::concepts::classification::types::{BindAccum, CatalogFacts, PreparedAttempt};
use crate::bind::concepts::merge::service::{publish_entries, relation_index};
use crate::bind::concepts::merge::types::{BindingSlot, MergedBuild};
use crate::load::types::{Programs, ProgramsPoint, RuleRefusal};
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use ryo_operators::{PlanNodeId, Prepare, PreparedProgram, RelationInput, RuleOrdinal, StepNumber};
use ryo_plan::{BindingNumber, Lower, RuleCut, StepNodes, WorkerRule};
use ryo_relations::Catalog;
use ryo_symbols::Intern;
use ryo_table::Count;
use std::collections::BTreeMap;

/// Collaborator environment injected into [`BindService`].
pub trait BindEnv: Send + Sync {
    /// Plan's logical merger for combining surviving bindings into one shared graph.
    type Lower: Lower;
    /// Operators' prepare, which compiles the merged graph once for all workers.
    type Prepare: Prepare + Send;
    /// Relations' catalog for scope, tree reading, and fact form lookup.
    type Catalog: Catalog + Send + Sync;
    /// The measuring adapter.
    type Instruments: Instruments;
}

/// Concrete [`Bind`] service holding its injected collaborators.
#[derive(Debug)]
pub struct BindService<E: BindEnv> {
    /// Plan lowering/merging collaborator.
    lower: E::Lower,
    /// Operators preparation collaborator.
    prepare: E::Prepare,
    /// Relations catalog collaborator.
    catalog: E::Catalog,
    /// Measuring adapter.
    instruments: E::Instruments,
}

impl<E: BindEnv> BindService<E> {
    /// Receives the dependencies used to merge, prepare, classify, and measure a bind.
    #[must_use = "Constructing BindService has no effect unless Bind::bind is called."]
    pub fn new(
        lower: E::Lower,
        prepare: E::Prepare,
        catalog: E::Catalog,
        instruments: E::Instruments,
    ) -> Self {
        Self {
            lower,
            prepare,
            catalog,
            instruments,
        }
    }
}

/// Build `rows_in` and `rows_out` measurement counts.
fn row_counts(input: Count, output: Count) -> [MeasurementCount; 2] {
    [
        MeasurementCount {
            name: ROWS_IN,
            value: CountAmount::from(u64::try_from(usize::from(input)).unwrap_or(u64::MAX)),
        },
        MeasurementCount {
            name: ROWS_OUT,
            value: CountAmount::from(u64::try_from(usize::from(output)).unwrap_or(u64::MAX)),
        },
    ]
}

impl<E: BindEnv> Bind for BindService<E> {
    fn bind(
        &self,
        programs: &Programs,
        request: BindRequest<'_>,
        words: &mut impl Intern,
    ) -> BoundPrograms {
        let bind_start = self.instruments.enter(ProgramsPoint::Bind.into());
        let active_plan = programs.as_ref().catalogs.first();
        let relation_count = active_plan.map_or(0, |plan| plan.relations.len());
        let mut accum = BindAccum {
            merge_plan: active_plan,
            inputs: vec![InputSource::Absent; relation_count],
        };
        let mut slots = Vec::with_capacity(request.bindings.len());
        let mut attempts: Vec<PreparedAttempt> = Vec::new();
        let mut merge_rules: Vec<WorkerRule> = Vec::new();

        let catalog_facts = |relation| CatalogFacts {
            scope: self.catalog.scope_of(relation),
            reading: self.catalog.tree_reading(relation),
            form: self.catalog.fact_form(relation),
        };
        for worker in request.bindings {
            let rule_start = self.instruments.enter(ProgramsPoint::BindRule.into());
            match classify_binding(
                programs,
                worker,
                request.language,
                words,
                &mut accum,
                &catalog_facts,
            ) {
                Ok(attempt) => {
                    let dense = Count::from(attempts.len());
                    attempts.push(attempt);
                    merge_rules.push(worker.clone());
                    slots.push(BindingSlot::Attempted {
                        dense,
                        rule: worker.rule,
                        binding: worker.binding,
                    });
                }
                Err(refusal) => {
                    slots.push(BindingSlot::Refused {
                        rule: worker.rule,
                        binding: worker.binding,
                        refusal,
                    });
                }
            }
            self.instruments.leave(rule_start, &[]);
        }

        if let Some(plan) = accum.merge_plan {
            fill_remaining_ordinary_inputs(
                plan,
                request.language,
                &mut accum.inputs,
                &|relation| self.catalog.scope_of(relation),
            );
        }

        let kind_words = match request.language {
            BindLanguage::Claimed(_) => request.kind_words,
            BindLanguage::Unclaimed => &[],
        };
        let build = match accum.merge_plan {
            Some(plan) if !merge_rules.is_empty() => {
                self.lower
                    .logical(plan, &merge_rules, |logical, step_nodes| {
                        let prepared = self.prepare.prepare(logical, kind_words, words);
                        MergedBuild {
                            prepared,
                            nodes: step_nodes,
                        }
                    })
            }
            _ => MergedBuild {
                prepared: Ok(PreparedProgram::default()),
                nodes: ryo_plan::lower::service::step_nodes(BTreeMap::new()),
            },
        };

        let entries = publish_entries(slots, attempts, &build.prepared, &build.nodes);
        for entry in &entries {
            let outcome = if entry.result.is_ok() {
                ACCEPTED
            } else {
                REFUSED
            };
            self.instruments
                .outcome(ProgramsPoint::BindRule.into(), outcome);
        }
        let accepted_count =
            Count::from(entries.iter().filter(|entry| entry.result.is_ok()).count());
        let final_plan = build.prepared.unwrap_or_default();
        let bound = bound_programs(final_plan, build.nodes, accum.inputs, entries);
        self.instruments.leave(
            bind_start,
            &row_counts(Count::from(request.bindings.len()), accepted_count),
        );
        bound
    }
}

/// Owns the merged graph, binding step map, input classifications, and ordered binding outcomes.
#[must_use = "Keep the constructed BoundPrograms value for workers and screen to read."]
pub fn bound_programs(
    plan: PreparedProgram,
    nodes: StepNodes,
    inputs: Vec<InputSource>,
    bindings: Vec<BindEntry>,
) -> BoundPrograms {
    let mut refusals = BTreeMap::new();
    let mut bound_rules = Vec::new();
    let mut bound_index = BTreeMap::new();
    let mut grouped: BTreeMap<RuleOrdinal, Vec<BindingNumber>> = BTreeMap::new();
    for entry in bindings {
        match entry.result {
            Ok(rule) => {
                let pos = Count::from(bound_rules.len());
                bound_rules.push(rule);
                let _prev = bound_index.insert(entry.binding, pos);
                grouped.entry(entry.rule).or_default().push(entry.binding);
            }
            Err(refusal) => {
                let _prev = refusals.insert(entry.binding, refusal);
            }
        }
    }
    let by_rule = grouped
        .into_iter()
        .map(|(rule, list)| (rule, list.into_boxed_slice()))
        .collect();
    BoundPrograms::from(BoundState {
        plan,
        nodes,
        inputs,
        refusals,
        bound_rules,
        bound_index,
        by_rule,
    })
}

/// Borrow the successful [`BoundRule`] recorded for a binding number.
///
/// # Panics
///
/// Panics if `binding` is unknown or was refused.
fn bound_rule(bound_programs: &BoundPrograms, binding: BindingNumber) -> &BoundRule {
    let state = bound_programs.as_ref();
    let position = std::ops::Index::index(&state.bound_index, &binding);
    std::ops::Index::index(&state.bound_rules, usize::from(*position))
}

/// Lends the prepared merged graph shared by workers.
#[must_use = "Borrow the merged PreparedProgram to evaluate worker nodes."]
pub fn plan(bound_programs: &BoundPrograms) -> &PreparedProgram {
    &bound_programs.as_ref().plan
}

/// Effective cut for this binding, used by screen to choose roots.
///
/// # Panics
///
/// Panics if `binding` is unknown or was refused.
#[must_use = "Inspect the effective RuleCut to select screen roots."]
pub fn cut(bound_programs: &BoundPrograms, binding: BindingNumber) -> &RuleCut {
    &bound_rule(bound_programs, binding).cut
}

/// Maps a step of the original rule through its actual binding.
#[must_use = "Use the returned PlanNodeId to address the merged graph node."]
pub fn node(
    bound_programs: &BoundPrograms,
    binding: BindingNumber,
    step: StepNumber,
) -> PlanNodeId {
    ryo_plan::lower::service::node(&bound_programs.as_ref().nodes, binding, step)
}

/// Lends a successful binding's output.
///
/// # Panics
///
/// Panics if `binding` is unknown or was refused.
#[must_use = "Use the returned BoundEmit to read findings from the merged graph."]
pub fn emit(bound_programs: &BoundPrograms, binding: BindingNumber) -> &BoundEmit {
    &bound_rule(bound_programs, binding).emit
}

/// Lends the binding's selected file reads or its retained refusal.
///
/// # Errors
///
/// Returns the retained [`RuleRefusal`] when this binding was refused at load or bind time.
///
/// # Panics
///
/// Panics if `binding` was not part of `bound_programs`.
pub fn reads(
    bound_programs: &BoundPrograms,
    binding: BindingNumber,
) -> Result<&RuleReads, &RuleRefusal> {
    let state = bound_programs.as_ref();
    if let Some(&position) = state.bound_index.get(&binding) {
        return Ok(&std::ops::Index::index(&state.bound_rules, usize::from(position)).reads);
    }
    Err(std::ops::Index::index(&state.refusals, &binding))
}

/// Resolves an ordinary unaliased input.
#[must_use = "Inspect the returned InputSource to supply rows for this relation input."]
pub fn input(bound_programs: &BoundPrograms, input: RelationInput) -> InputSource {
    bound_programs
        .as_ref()
        .inputs
        .get(usize::from(relation_index(input)))
        .cloned()
        .unwrap_or(InputSource::Absent)
}

/// Lends the key filters for the binding's crossings.
///
/// # Panics
///
/// Panics if `binding` is unknown or was refused.
#[must_use = "Use the returned BoundCrossing slice to filter crossing rows."]
pub fn crossings(bound_programs: &BoundPrograms, binding: BindingNumber) -> &[BoundCrossing] {
    &bound_rule(bound_programs, binding).crossings
}

/// Lists successful bindings of this load ordinal in call order.
#[must_use = "Inspect the returned BindingNumber slice to visit accepted bindings."]
pub fn bindings(bound_programs: &BoundPrograms, rule: RuleOrdinal) -> &[BindingNumber] {
    bound_programs
        .as_ref()
        .by_rule
        .get(&rule)
        .map_or(&[], |list| list)
}
