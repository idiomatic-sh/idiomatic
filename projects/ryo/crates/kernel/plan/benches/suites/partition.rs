//! Replay file/cross-file cut analysis directly over real captured rule steps.

use crate::builder::matches_rows;
use crate::builder::partition_rows;
use crate::fixtures::service;
use crate::suites::kind_check::{
    CorpusInputs, control_inputs, default_inputs, expected_lines, load_inputs,
};
use crate::suites::lower::{
    LowerInput, LowerReplay, PrimaryExpected, prepare_primary, verify_primary,
};
use crate::suites::passes::capture_steps;
use instrumentation::{Instruments, Off};
use ryo_operators::{CompareService, OperatorCatalogService, RuleOrdinal};
use ryo_plan::expansion::types::Steps;
use ryo_plan::lower::service::LowerEnv;
use ryo_plan::partition::interface::Partition;
use ryo_plan::partition::service::PartitionService;
use ryo_plan::partition::types::PartitionedRule;
use ryo_plan::passes::service::PassesService;
use ryo_plan::{
    LowerParts, LowerService,
    lower::interface::Lower as _,
    lower::types::{LowerRequest, Plan},
};
use ryo_relations::{CatalogService, DescriptionService, TermsService};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use std::collections::VecDeque;
use std::hint::black_box;
use std::marker::PhantomData;
use std::sync::Mutex;

/// Stub [`Partition`] returning precomputed [`PartitionedRule`] results during verification.
struct ReplayPartition {
    /// Precomputed partition results drained in rule order.
    queue: Mutex<VecDeque<PartitionedRule>>,
    /// Fallback service if the queue is exhausted.
    fallback: PartitionService<Off>,
}

impl Partition for ReplayPartition {
    fn cut(&self, steps: &Steps, rule: RuleOrdinal) -> PartitionedRule {
        let next = self
            .queue
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .pop_front();
        next.unwrap_or_else(|| self.fallback.cut(steps, rule))
    }
}

/// Environment replaying precomputed [`PartitionedRule`] values to unpack typed fields.
struct UnpackEnv;

impl LowerEnv for UnpackEnv {
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<Off>;
    type Expand = <crate::fixtures::Environment<Off> as LowerEnv>::Expand;
    type KindCheck = ryo_plan::KindCheckService<CatalogService, CompareService<Off>, Off>;
    type Typing = <crate::fixtures::Environment<Off> as LowerEnv>::Typing;
    type Passes = PassesService<Off>;
    type Partition = ReplayPartition;
    type Instruments = Off;
}

/// Unpack typed [`RuleCut`], [`RuleSlice`], and scopes from precomputed [`PartitionedRule`] values.
fn unpack_partitions(inputs: &CorpusInputs, results: Vec<PartitionedRule>) -> Plan {
    let operators = OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off);
    let compare = CompareService::new(ryo_operators::FunctionItems::all(), Off);
    let runner = LowerService::<UnpackEnv>::new(LowerParts {
        catalog: CatalogService,
        operators: operators.clone(),
        expand: crate::fixtures::build_expansion(CatalogService, operators, Off),
        kind_check: ryo_plan::KindCheckService::new(CatalogService, compare, Off),
        typing: ryo_plan::factory::new(
            CatalogService,
            DescriptionService,
            TermsService,
            ryo_plan::factory::QuerySessions(Off),
        ),
        passes: PassesService::new(Off),
        partition: ReplayPartition {
            queue: Mutex::new(results.into()),
            fallback: PartitionService::new(Off),
        },
        instruments: Off,
    });
    runner.lower(LowerRequest {
        packs: std::slice::from_ref(&inputs.pack),
        hosted: &[],
        declared: &inputs.declared,
        kinds: &inputs.kinds,
    })
}

/// Replay case measuring [`PartitionService::cut`] over each split corpus rule.
pub(crate) struct PartitionReplay<I>(PhantomData<I>);

/// Prepared state for [`PartitionReplay`] and cut sub-concept replays.
pub(crate) struct PartitionInput<I>
where
    I: Instruments,
{
    /// Partition service bound to the active recording kit.
    partition: PartitionService<I>,
    /// Restored corpus inputs used outside timing to unpack typed cut fields.
    inputs: CorpusInputs,
    /// Marked per-rule steps captured during preparation.
    rule_steps: Vec<(RuleOrdinal, Steps)>,
}

/// Expected oracle lines for [`PartitionReplay`].
#[derive(Eq, PartialEq)]
pub(crate) struct PartitionExpected {
    /// Expected `PARTITION` lines.
    rows: Vec<String>,
}

impl<Owner: ?Sized> ryo_replay::Counterexample<Owner> for PartitionExpected {
    fn change(&mut self) -> Result<(), ReplayError> {
        crate::fixtures::change_cut(
            self.rows
                .first_mut()
                .ok_or_else(|| ReplayError::new("no captured rule cut"))?,
        )
    }
}

/// Prepare captured per-rule steps for a partition replay operation.
fn prepare_partition<I>(
    capture: &Capture,
    kit: I,
    operation: OperationId,
) -> Result<Preparation<PartitionInput<I>, PartitionExpected>, ReplayError>
where
    I: Instruments,
{
    let inputs = load_inputs(capture)?;
    let rows = expected_lines(capture, "PARTITION\t")?;
    prepare_cuts(inputs, rows, kit, capture.operation_count(operation)?)
}

/// Capture each admitted rule ahead of timing.
fn prepare_cuts<I>(
    inputs: CorpusInputs,
    rows: Vec<String>,
    kit: I,
    count: u64,
) -> Result<Preparation<PartitionInput<I>, PartitionExpected>, ReplayError>
where
    I: Instruments,
{
    let captured = capture_steps(&inputs)?;
    if u64::try_from(captured.rules.len()).ok() != Some(count) {
        return Err(ReplayError::new(
            "partition rule count differs from capture",
        ));
    }
    let rule_steps = captured
        .rules
        .into_iter()
        .map(|(ordinal, _, steps)| (ordinal, steps))
        .collect();
    Ok(Preparation {
        prepared: PartitionInput {
            partition: PartitionService::new(kit),
            rule_steps,
            inputs,
        },
        expected: PartitionExpected { rows },
    })
}

/// Execute [`PartitionService::cut`] across all captured rules.
fn run_partition<I>(state: &mut PartitionInput<I>) -> (&CorpusInputs, Vec<PartitionedRule>)
where
    I: Instruments,
{
    let results = state
        .rule_steps
        .iter()
        .map(|(ordinal, steps)| state.partition.cut(steps, *ordinal))
        .collect();
    (&state.inputs, results)
}

/// Verify unpacked partition cuts, slices, and scopes against captured `PARTITION` oracle rows.
fn verify_partition(
    check_name: &str,
    expected: &PartitionExpected,
    (inputs, actual): (&CorpusInputs, Vec<PartitionedRule>),
    checks: &mut OracleChecks,
) {
    if actual.len() != expected.rows.len() {
        checks.check(
            check_name,
            Err(ReplayError::new(
                "measured partition count differs from the archive",
            )),
        );
        return;
    }
    let unpacked = unpack_partitions(inputs, actual);
    let found = partition_rows(&unpacked, &inputs.rule_ids);
    matches_rows(checks, check_name, &expected.rows, &found);
}

impl<I> ReplayCase<I> for PartitionReplay<I>
where
    I: Instruments,
{
    const OPERATION: OperationId = OperationId::new("plan.partition");
    type Prepared = PartitionInput<I>;
    type Expected = PartitionExpected;
    type Output<'a>
        = (&'a CorpusInputs, Vec<PartitionedRule>)
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_partition(capture, kit, Self::OPERATION)
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        run_partition(state)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verify_partition("partition-cuts-and-slices", expected, actual, checks);
    }
}

/// Measure [`PartitionService::cut`] across `size` rule cuts.
pub(crate) fn partition_cut(bencher: divan::Bencher<'_, '_>, size: u16) -> Result<(), ReplayError> {
    let inputs = default_inputs()?;
    let captured = capture_steps(&inputs)?;
    let partition = PartitionService::new(Off);
    bencher.bench_local(|| {
        for (ordinal, _, steps) in captured.rules.iter().cycle().take(usize::from(size)) {
            let partitioned = partition.cut(black_box(steps), black_box(*ordinal));
            drop(black_box(partitioned));
        }
    });
    Ok(())
}

/// Restore inputs and independent archive rows for the crossing workload.
fn prepare_crossing(
    capture: &Capture,
    kit: ryo_replay::ComponentKit,
) -> Result<Preparation<LowerInput<ryo_replay::ComponentKit>, Vec<String>>, ReplayError> {
    let inputs = control_inputs(capture, "controls/dependency.ryoql")?;
    Ok(Preparation {
        prepared: LowerInput {
            service: service(kit),
            inputs,
        },
        expected: expected_lines(capture, "CROSSING\t")?,
    })
}

/// Check the crossing workload outside the measured call.
fn verify_crossing(expected: &[String], actual: &Plan, checks: &mut OracleChecks) {
    let mut found = Vec::new();
    if let [rule] = actual.rules.as_slice()
        && let ryo_plan::partition::types::RuleCut::Split(cut) = &rule.cut
        && cut.emit == ryo_operators::StepScope::CrossFile
        && cut.steps == rule.scopes
        && let [crossing] = cut.crossing.as_slice()
        && crossing.keys.is_empty()
        && crossing.bound == ryo_plan::partition::types::CrossingBound::All
        && let ryo_operators::SubjectScope::AdmittedBy(subject) = crossing.subject
    {
        let names = ryo_table::table::service::columns(&crossing.shape)
            .iter()
            .map(|column| column.name.as_ref())
            .collect::<Vec<_>>()
            .join(",");
        let retained = crossing
            .columns
            .0
            .iter()
            .map(|number| u32::from(*number).to_string())
            .collect::<Vec<_>>()
            .join(",");
        found.push(format!(
            "CROSSING\tstep={}\tshape={names}\tretained={retained}\tsubject={}",
            usize::from(crossing.step),
            u32::from(subject)
        ));
    }
    matches_rows(checks, "dependency-crossing", expected, &found);
}

/// Cut a corpus query whose emitted rows feed a project dependency join.
pub(crate) struct DependencyCutReplay;

impl ReplayCase<ryo_replay::RecordingKit> for DependencyCutReplay {
    const OPERATION: OperationId = OperationId::new("plan.dependency-cut");
    type Prepared = LowerInput<ryo_replay::ComponentKit>;
    type Expected = Vec<String>;
    type Output<'a> = Plan;

    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_crossing(
            capture,
            kit.at_point("ryo_plan::partition::concepts::crossings::service::compute_rule_cut"),
        )
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        LowerReplay::<ryo_replay::ComponentKit>::run(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verify_crossing(expected, &actual, checks);
    }
}

/// Collect just the columns and key predicates that cross the cut.
pub(crate) struct ProjectCrossingReplay;

impl ReplayCase<ryo_replay::RecordingKit> for ProjectCrossingReplay {
    const OPERATION: OperationId = OperationId::new("plan.project-crossing");
    type Prepared = LowerInput<ryo_replay::ComponentKit>;
    type Expected = Vec<String>;
    type Output<'a> = Plan;

    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_crossing(
            capture,
            kit.at_point("ryo_plan::partition::concepts::filters::service::project_crossing"),
        )
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        LowerReplay::<ryo_replay::ComponentKit>::run(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verify_crossing(expected, &actual, checks);
    }
}

/// Track the file subject back to the local input.
pub(crate) struct SubjectColumnsReplay;

impl ReplayCase<ryo_replay::RecordingKit> for SubjectColumnsReplay {
    const OPERATION: OperationId = OperationId::new("plan.subject-columns");
    type Prepared = LowerInput<ryo_replay::ComponentKit>;
    type Expected = Vec<String>;
    type Output<'a> = Plan;

    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_crossing(
            capture,
            kit.at_point("ryo_plan::partition::concepts::columns::service::compute_subject_scopes"),
        )
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        LowerReplay::<ryo_replay::ComponentKit>::run(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verify_crossing(expected, &actual, checks);
    }
}

/// Restore inputs and independent archive rows for the demand workload.
fn prepare_demand(
    capture: &Capture,
    kit: ryo_replay::ComponentKit,
) -> Result<Preparation<LowerInput<ryo_replay::ComponentKit>, Vec<String>>, ReplayError> {
    Ok(Preparation {
        prepared: LowerInput {
            service: service(kit),
            inputs: control_inputs(capture, "controls/children.ryoql")?,
        },
        expected: expected_lines(capture, "KEYED\t")?,
    })
}

/// Check the demand workload outside the measured call.
fn verify_demand(expected: &[String], actual: &Plan, checks: &mut OracleChecks) {
    let mut found = Vec::new();
    if let [rule] = actual.rules.as_slice()
        && let ryo_plan::partition::types::RuleCut::Split(cut) = &rule.cut
    {
        for crossing in &cut.crossing {
            if let [parent, child, ..] = ryo_table::table::service::columns(&crossing.shape)
                && parent.name.as_ref() == "parent"
                && child.name.as_ref() == "child"
                && let ryo_plan::partition::types::CrossingBound::KeyedBy {
                    column,
                    nodes:
                        ryo_plan::partition::types::NodeDemand::Column {
                            step,
                            column: origin,
                            keys,
                        },
                } = &crossing.bound
            {
                found.push(format!(
                    "KEYED\tcolumn={}\tstep={}\torigin={}\tkeys={}",
                    u32::from(*column),
                    usize::from(*step),
                    u32::from(*origin),
                    keys.len()
                ));
            }
        }
    }
    matches_rows(checks, "parent-column-demand", expected, &found);
}

/// Prove which parent rows a cross-file join can consume.
pub(crate) struct KeyedDemandReplay;

impl ReplayCase<ryo_replay::RecordingKit> for KeyedDemandReplay {
    const OPERATION: OperationId = OperationId::new("plan.keyed-demand");
    type Prepared = LowerInput<ryo_replay::ComponentKit>;
    type Expected = Vec<String>;
    type Output<'a> = Plan;

    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_demand(
            capture,
            kit.at_point("ryo_plan::partition::concepts::demand::service::collect_keyed_domains"),
        )
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        LowerReplay::<ryo_replay::ComponentKit>::run(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verify_demand(expected, &actual, checks);
    }
}

/// Trace the file-local source of a projected node identifier.
pub(crate) struct NodeOriginReplay;

impl ReplayCase<ryo_replay::RecordingKit> for NodeOriginReplay {
    const OPERATION: OperationId = OperationId::new("plan.node-origin");
    type Prepared = LowerInput<ryo_replay::ComponentKit>;
    type Expected = Vec<String>;
    type Output<'a> = Plan;

    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_demand(
            capture,
            kit.at_point("ryo_plan::partition::concepts::origin::service::node_origin"),
        )
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        LowerReplay::<ryo_replay::ComponentKit>::run(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verify_demand(expected, &actual, checks);
    }
}

/// Price one rewrite of a local predicate in a cross-file join.
pub(crate) struct FilterReplay;

impl ReplayCase<ryo_replay::RecordingKit> for FilterReplay {
    const OPERATION: OperationId = OperationId::new("plan.pushdown");
    type Prepared = LowerInput<ryo_replay::ComponentKit>;
    type Expected = Vec<String>;
    type Output<'a> = Plan;

    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let inputs = control_inputs(capture, "controls/filtered.ryoql")?;
        Ok(Preparation {
            prepared: LowerInput {
                service: service(kit.at_point(
                    "ryo_plan::partition::concepts::pushdown::service::pushdown_cut_filters",
                )),
                inputs,
            },
            expected: expected_lines(capture, "FILTER\t")?,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        LowerReplay::<ryo_replay::ComponentKit>::run(state)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        use ryo_operators::compare::service::expression;
        use ryo_operators::{Comparator, OperatorCall, PlanExpression, RowCondition, StepScope};
        let mut found = Vec::new();
        if let [rule] = actual.rules.as_slice()
            && let ryo_plan::partition::types::RuleCut::Split(cut) = &rule.cut
            && let [crossing] = cut.crossing.as_slice()
            && rule.scopes.get(usize::from(crossing.step)) == Some(&StepScope::PerFile)
            && let Some(OperatorCall::Select(filter)) = rule.steps.get(usize::from(crossing.step))
            && let [input] = filter.sources.as_slice()
            && let RowCondition::Tested(term) = &filter.condition
            && let PlanExpression::Compare(test) = expression(term)
            && test.comparator == Comparator::Equal
            && test.left == test.right
            && let PlanExpression::Column(column) = test.left.as_ref()
        {
            found.push(format!(
                "FILTER\tsource={}\tequal={}",
                usize::from(input.step),
                column.column.as_ref()
            ));
        }
        matches_rows(checks, "pushed-predicate", expected, &found);
    }
}

/// Resolve the held catalog relation for a file-keyed project join.
pub(crate) struct SliceReplay;

impl ReplayCase<ryo_replay::RecordingKit> for SliceReplay {
    const OPERATION: OperationId = OperationId::new("plan.project-relations");
    type Prepared = LowerInput<ryo_replay::ComponentKit>;
    type Expected = Vec<String>;
    type Output<'a> = Plan;

    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let inputs = control_inputs(capture, "controls/sliced.ryoql")?;
        Ok(Preparation {
            prepared: LowerInput {
                service: service(kit.at_point(
                    "ryo_plan::partition::concepts::anchors::service::project_catalog_relations",
                )),
                inputs,
            },
            expected: expected_lines(capture, "SLICE\t")?,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        LowerReplay::<ryo_replay::ComponentKit>::run(state)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let mut found = Vec::new();
        if let [rule] = actual.rules.as_slice()
            && let ryo_plan::partition::types::RuleSlice::Sliced(slice) = &rule.slice
            && slice.steps.len() == rule.steps.len()
            && slice
                .steps
                .iter()
                .all(|scope| *scope == ryo_operators::StepScope::PerFile)
        {
            for relation in &slice.relations {
                found.push(format!("SLICE\trelation={relation:?}"));
            }
        }
        matches_rows(checks, "held-relations", expected, &found);
    }
}

/// Measure one topological pass over the marked primary rule.
pub(crate) struct TopologicalReplay;
impl ReplayCase<ryo_replay::RecordingKit> for TopologicalReplay {
    const OPERATION: OperationId = OperationId::new("plan.classify-steps");
    type Prepared = PartitionInput<ryo_replay::ComponentKit>;
    type Expected = PartitionExpected;
    type Output<'a> = (&'a CorpusInputs, Vec<PartitionedRule>);

    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let mut inputs = load_inputs(capture)?;
        inputs.pack.rules.truncate(1);
        inputs.rule_ids.truncate(1);
        let rows = expected_lines(capture, "PARTITION\t0\t")?;
        prepare_cuts(
            inputs,
            rows,
            kit.at_point("ryo_plan::partition::concepts::classify::service::classify"),
            capture.operation_count(Self::OPERATION)?,
        )
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        run_partition(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verify_partition("topological-scopes", expected, actual, checks);
    }
}

/// Class keys may be compared locally but cannot escape a per-file result.
fn verify_class(
    prefix: &str,
    expected: &PartitionExpected,
    (inputs, actual): (&CorpusInputs, Vec<PartitionedRule>),
    checks: &mut OracleChecks,
) {
    let mut found = Vec::new();
    if actual.len() == 1 {
        let plan = unpack_partitions(inputs, actual);
        if let [rule] = plan.rules.as_slice() {
            for (call, scope) in rule.steps.iter().zip(&rule.scopes) {
                if matches!(call, ryo_operators::OperatorCall::SubtreeClass(_)) {
                    found.push(format!(
                        "{prefix}\tscope={scope:?}\tcut={}",
                        crate::builder::format_cut(&rule.cut)
                    ));
                }
            }
        }
    }
    matches_rows(checks, "class-confinement", &expected.rows, &found);
}

/// Discard the class column after a same-class join.
pub(crate) struct ConfinedClassReplay;
impl ReplayCase<ryo_replay::RecordingKit> for ConfinedClassReplay {
    const OPERATION: OperationId = OperationId::new("plan.class-local");
    type Prepared = PartitionInput<ryo_replay::ComponentKit>;
    type Expected = PartitionExpected;
    type Output<'a> = (&'a CorpusInputs, Vec<PartitionedRule>);
    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let inputs = control_inputs(capture, "controls/class-local.ryoql")?;
        let rows = expected_lines(capture, "CLASS-LOCAL\t")?;
        prepare_cuts(
            inputs,
            rows,
            kit.at_point("ryo_plan::partition::concepts::subtree::service::is_local_class"),
            capture.operation_count(Self::OPERATION)?,
        )
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        run_partition(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verify_class("CLASS-LOCAL", expected, actual, checks);
    }
}

/// Keep the class column in the emitted result.
pub(crate) struct EscapedClassReplay;
impl ReplayCase<ryo_replay::RecordingKit> for EscapedClassReplay {
    const OPERATION: OperationId = OperationId::new("plan.class-escaped");
    type Prepared = PartitionInput<ryo_replay::ComponentKit>;
    type Expected = PartitionExpected;
    type Output<'a> = (&'a CorpusInputs, Vec<PartitionedRule>);
    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let inputs = control_inputs(capture, "controls/class-escaped.ryoql")?;
        let rows = expected_lines(capture, "CLASS-ESCAPED\t")?;
        prepare_cuts(
            inputs,
            rows,
            kit.at_point("ryo_plan::partition::concepts::subtree::service::is_local_class"),
            capture.operation_count(Self::OPERATION)?,
        )
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        run_partition(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verify_class("CLASS-ESCAPED", expected, actual, checks);
    }
}

/// Cut the primary rule into per-file and cross-file work.
pub(crate) struct PartitionRuleReplay;

impl ReplayCase<ryo_replay::RecordingKit> for PartitionRuleReplay {
    const OPERATION: OperationId = OperationId::new("plan.partition-rule");
    type Prepared = LowerInput<ryo_replay::ComponentKit>;
    type Expected = PrimaryExpected;
    type Output<'a> = Plan;

    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_primary(capture, kit.at_point("plan.partition"))
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        LowerReplay::<ryo_replay::ComponentKit>::run(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verify_primary(expected, &actual, checks);
    }
}

/// Classify ordinary step locality and convert it to worker scopes.
pub(crate) struct ClassifyScopesReplay;

impl ReplayCase<ryo_replay::RecordingKit> for ClassifyScopesReplay {
    const OPERATION: OperationId = OperationId::new("plan.classify-scopes");
    type Prepared = LowerInput<ryo_replay::ComponentKit>;
    type Expected = PrimaryExpected;
    type Output<'a> = Plan;

    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_primary(
            capture,
            kit.at_point("ryo_plan::partition::concepts::locality::service::classify_scopes"),
        )
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        LowerReplay::<ryo_replay::ComponentKit>::run(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verify_primary(expected, &actual, checks);
    }
}

/// Determine the cut and the dependencies that cross the file boundary.
pub(crate) struct RuleCutReplay;

impl ReplayCase<ryo_replay::RecordingKit> for RuleCutReplay {
    const OPERATION: OperationId = OperationId::new("plan.rule-cut");
    type Prepared = LowerInput<ryo_replay::ComponentKit>;
    type Expected = PrimaryExpected;
    type Output<'a> = Plan;

    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_primary(
            capture,
            kit.at_point("ryo_plan::partition::concepts::crossings::service::compute_rule_cut"),
        )
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        LowerReplay::<ryo_replay::ComponentKit>::run(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verify_primary(expected, &actual, checks);
    }
}
