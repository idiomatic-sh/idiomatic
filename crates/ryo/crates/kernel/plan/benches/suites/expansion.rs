//! Deterministic oracle formatters and replay for pack expansion step and relation counts.

use crate::suites::kind_check::{
    CorpusInputs, Environment, expected_lines, load_inputs, matches_rows, service,
};
use instrumentation::Instruments;
use ryo_plan::{
    BindingNumber, BindingSlice, Lower as _, LowerRequest, LowerService, Plan, RelationSource,
    RuleCut, RuleEmit, RuleSlice, WorkerRule,
};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_table::Count;
use std::marker::PhantomData;

/// Format a [`RuleCut`] deterministically for oracle verification.
pub(crate) fn format_cut(cut: &RuleCut) -> String {
    match cut {
        RuleCut::FileLocal => String::from("file-local"),
        RuleCut::ProjectOnly => String::from("project-only"),
        RuleCut::Split(split) => format!("split:{}", split.crossing.len()),
    }
}

/// Format a [`RuleSlice`] deterministically for oracle verification.
pub(crate) fn format_slice(slice: &RuleSlice) -> String {
    match slice {
        RuleSlice::Sliced(sliced) => format!("sliced:{}", sliced.relations.len()),
        RuleSlice::Unsliced => String::from("unsliced"),
    }
}

/// Format a [`RelationSource`] tag deterministically for oracle verification.
pub(crate) const fn format_relation_source(source: RelationSource) -> &'static str {
    match source {
        RelationSource::Catalog(_) => "catalog",
        RelationSource::Declared => "declared",
        RelationSource::Hosted(_) => "hosted",
        RelationSource::Observation(_) => "observation",
    }
}

/// Build dense worker rule bindings and local step counts for every planned rule in `plan`.
pub(crate) fn build_worker_rules(plan: &Plan) -> (Vec<WorkerRule>, Vec<usize>) {
    let mut worker_rules = Vec::with_capacity(plan.rules.len());
    let mut step_counts = Vec::with_capacity(plan.rules.len());
    for (index, rule) in plan.rules.iter().enumerate() {
        worker_rules.push(WorkerRule {
            rule: rule.rule,
            given: Vec::new(),
            binding: BindingNumber(Count::from(index)),
            slice: BindingSlice::Ordinary,
        });
        step_counts.push(rule.steps.len());
    }
    (worker_rules, step_counts)
}

/// Format all deterministic `SUMMARY`, `RULE`, and `RELATION` oracle rows for a [`Plan`].
pub(crate) fn lower_rows(plan: &Plan, rule_ids: &[String]) -> Vec<String> {
    let mut rows = Vec::new();
    rows.push(format!(
        "SUMMARY\tplanned={}\tunplanned={}\trelations={}",
        plan.rules.len(),
        plan.unplanned.len(),
        plan.relations.len(),
    ));
    for rule in &plan.rules {
        let ordinal = u32::from(rule.rule);
        let index = usize::try_from(ordinal).unwrap_or(usize::MAX);
        let name = rule_ids.get(index).map_or("unknown", String::as_str);
        let emit = match &rule.emit {
            RuleEmit::Unwritten => String::from("none"),
            RuleEmit::Written(written) => usize::from(written.step).to_string(),
        };
        rows.push(format!(
            "RULE\t{ordinal}\t{name}\tsteps={}\temit={emit}\tcut={}\tslice={}",
            rule.steps.len(),
            format_cut(&rule.cut),
            format_slice(&rule.slice),
        ));
    }
    for (index, relation) in plan.relations.iter().enumerate() {
        rows.push(format!(
            "RELATION\t{index}\t{}\t{}",
            relation.name.as_ref(),
            format_relation_source(relation.source),
        ));
    }
    rows
}

/// Replay case verifying expanded rule steps and relation declarations through [`LowerService`].
pub(crate) struct ExpansionReplay<I>(PhantomData<I>);

/// Prepared state for [`ExpansionReplay`].
pub(crate) struct ExpansionInput<I>
where
    I: Instruments,
{
    /// Lowering service bound to the active recording kit.
    service: LowerService<Environment<I>>,
    /// Restored corpus pack inputs.
    inputs: CorpusInputs,
}

impl<I> ReplayCase<I> for ExpansionReplay<I>
where
    I: Instruments,
{
    const OPERATION: OperationId = OperationId::new("plan.expansion");
    type Prepared = ExpansionInput<I>;
    type Expected = Vec<String>;
    type Output<'a>
        = Plan
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let inputs = load_inputs(capture)?;
        if capture.operation_count(Self::OPERATION)? != 1_u64 {
            return Err(ReplayError::new("expected one expansion load operation"));
        }
        let expected = expected_lines(capture, "EXPANSION\t")?;
        Ok(Preparation {
            prepared: ExpansionInput {
                service: service(kit),
                inputs,
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state.service.lower(LowerRequest {
            packs: std::slice::from_ref(&state.inputs.pack),
            hosted: &[],
            declared: &state.inputs.declared,
            kinds: &state.inputs.kinds,
        })
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let total_rule_steps: usize = actual.rules.iter().map(|rule| rule.steps.len()).sum();
        let found = vec![format!(
            "EXPANSION\trules={}\tunplanned={}\trelations={}\ttotal_rule_steps={total_rule_steps}",
            actual.rules.len(),
            actual.unplanned.len(),
            actual.relations.len(),
        )];
        matches_rows(checks, "expansion-steps-and-relations", expected, &found);
    }
}
