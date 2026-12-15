//! Replay file/cross-file cut analysis directly over real captured rule steps.
use crate::builder;
use crate::suites::kind_check::CorpusInputs;
use crate::suites::lower::{LowerInput, LowerReplay, PrimaryExpected};
use crate::suites::{kind_check, lower, passes};
use divan::Bencher;
use instrumentation::{Instruments, Off};
use ryo_operators::{
    Comparator, CompareService, FunctionItems, OperatorCall, OperatorCatalogService, OperatorItems,
    PlanExpression, RowCondition, RuleOrdinal, StepScope, SubjectScope,
};
use ryo_plan::KindCheckService;
use ryo_plan::expansion::types::Steps;
use ryo_plan::lower::interface::{LowerServicePort, MergeServicePort, MergeSessionsServicePort};
use ryo_plan::lower::types::{LowerParts, LowerRequest, Plan};
use ryo_plan::partition::interface::PartitionServicePort;
use ryo_plan::partition::types::{CrossingBound, NodeDemand, PartitionedRule, RuleCut, RuleSlice};
use ryo_plan::passes::service::PassesService;
use ryo_relations::CatalogService;
use ryo_replay::{
    Capture, ComponentKit, Counterexample, OperationId, OracleChecks, Preparation, RecordingKit,
    ReplayCase, ReplayError,
};
use ryo_table::table::schema::Shape;
use std::collections::VecDeque;
use std::hint;
use std::marker::PhantomData;
use std::sync::{Mutex, PoisonError};

/// Stub [`PartitionServicePort`] returning precomputed [`PartitionedRule`] results during verification.
struct ReplayPartition<P> {
    /// Precomputed partition results drained in rule order.
    queue: Mutex<VecDeque<PartitionedRule>>,
    /// Fallback service if the queue is exhausted.
    fallback: P,
}

impl<P: PartitionServicePort> PartitionServicePort for ReplayPartition<P> {
    fn cut(&self, steps: &Steps, rule: RuleOrdinal) -> PartitionedRule {
        let next = self
            .queue
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop_front();
        next.unwrap_or_else(|| self.fallback.cut(steps, rule))
    }
}

/// Environment replaying precomputed [`PartitionedRule`] values to unpack typed fields.
struct UnpackEnv {
    /// Source of relation descriptions.
    catalog: CatalogService,
    /// Operators available for logical merging.
    operators: OperatorCatalogService<Off>,
    /// Recorder for merge and normalization.
    instruments: Off,
}

impl MergeSessionsServicePort for UnpackEnv {
    fn merge(&self) -> impl MergeServicePort {
        let normalization = ryo_plan::factory::new(&self.instruments).canonical();
        ryo_plan::factory::new((
            &self.catalog,
            &self.operators,
            &self.instruments,
            normalization,
        ))
        .merge()
    }
}

/// Unpack typed [`RuleCut`], [`RuleSlice`], and scopes from precomputed [`PartitionedRule`] values.
fn unpack_partitions(inputs: &CorpusInputs, results: Vec<PartitionedRule>) -> Plan {
    let operators = OperatorCatalogService::new(OperatorItems::all(), Off);
    let compare = CompareService::new(FunctionItems::all(), Off);
    let runner = ryo_plan::factory::new(LowerParts {
        sessions: UnpackEnv {
            catalog: CatalogService,
            operators: operators.clone(),
            instruments: Off,
        },
        expand: crate::fixtures::build_expansion(CatalogService, operators, Off),
        kind_check: KindCheckService::new(CatalogService, compare, Off),
        typing: ryo_plan::factory::new((
            ryo_relations::factory::new(Off),
            ryo_plan::factory::new(Off).sessions(),
        ))
        .typing(),
        passes: PassesService::new(Off),
        partition: ReplayPartition {
            queue: Mutex::new(results.into()),
            fallback: ryo_plan::factory::new(Off).partition(),
        },
        instruments: Off,
    })
    .lower();
    runner.lower(LowerRequest {
        packs: std::slice::from_ref(&inputs.pack),
        hosted: &[],
        declared: &inputs.declared,
        kinds: &inputs.kinds,
    })
}

/// Replay case measuring [`PartitionServicePort::cut`] over each split corpus rule.
pub(crate) struct PartitionReplay<I>(PhantomData<I>);

/// Prepared state for [`PartitionReplay`] and cut sub-concept replays.
pub(crate) struct PartitionInput<P>
where
    P: PartitionServicePort,
{
    /// Partitioner bound to the active recording kit.
    partition: P,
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

impl<Owner: ?Sized> Counterexample<Owner> for PartitionExpected {
    fn change(&mut self) -> Result<(), ReplayError> {
        crate::fixtures::change_cut(
            self.rows
                .first_mut()
                .ok_or_else(|| ReplayError::new("no captured rule cut"))?,
        )
    }
}

/// Prepare captured per-rule steps for a partition replay operation.
fn prepare_partition<P>(
    capture: &Capture,
    partition: P,
    operation: OperationId,
) -> Result<Preparation<PartitionInput<P>, PartitionExpected>, ReplayError>
where
    P: PartitionServicePort,
{
    let inputs = kind_check::load_inputs(capture)?;
    let rows = kind_check::expected_lines(capture, "PARTITION\t")?;
    prepare_cuts(inputs, rows, partition, capture.operation_count(operation)?)
}

/// Capture each admitted rule ahead of timing.
fn prepare_cuts<P>(
    inputs: CorpusInputs,
    rows: Vec<String>,
    partition: P,
    count: u64,
) -> Result<Preparation<PartitionInput<P>, PartitionExpected>, ReplayError>
where
    P: PartitionServicePort,
{
    let captured = passes::capture_steps(&inputs)?;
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
            partition,
            inputs,
            rule_steps,
        },
        expected: PartitionExpected { rows },
    })
}

/// Execute [`PartitionServicePort::cut`] across all captured rules.
fn run_partition<P>(state: &mut PartitionInput<P>) -> (&CorpusInputs, Vec<PartitionedRule>)
where
    P: PartitionServicePort,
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
    let found = builder::partition_rows(&unpacked, &inputs.rule_ids);
    builder::matches_rows(checks, check_name, &expected.rows, &found);
}

impl<I, P: PartitionServicePort + 'static> ReplayCase<I, P> for PartitionReplay<I>
where
    I: Instruments,
{
    const OPERATION: OperationId = OperationId::new("plan.partition");
    type Prepared = PartitionInput<P>;
    type Expected = PartitionExpected;
    type Output<'a>
        = (&'a CorpusInputs, Vec<PartitionedRule>)
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: P,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_partition(capture, kit, <Self as ReplayCase<I, P>>::OPERATION)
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

/// Measure [`PartitionServicePort::cut`] across `size` rule cuts.
pub(crate) fn partition_cut(bencher: Bencher<'_, '_>, size: u16) -> Result<(), ReplayError> {
    let inputs = kind_check::default_inputs()?;
    let captured = passes::capture_steps(&inputs)?;
    let partition = ryo_plan::factory::new(Off).partition();
    bencher.bench_local(|| {
        for (ordinal, _, steps) in captured.rules.iter().cycle().take(usize::from(size)) {
            let partitioned = partition.cut(hint::black_box(steps), hint::black_box(*ordinal));
            drop(hint::black_box(partitioned));
        }
    });
    Ok(())
}

/// Restore inputs and independent archive rows for the crossing workload.
fn prepare_crossing<L>(
    capture: &Capture,
    kit: L,
) -> Result<Preparation<LowerInput<L>, Vec<String>>, ReplayError>
where
    L: LowerServicePort,
{
    let inputs = kind_check::control_inputs(capture, "controls/dependency.ryoql")?;
    Ok(Preparation {
        prepared: LowerInput {
            service: kit,
            inputs,
        },
        expected: kind_check::expected_lines(capture, "CROSSING\t")?,
    })
}

/// Check the crossing workload outside the measured call.
fn verify_crossing(expected: &[String], actual: &Plan, checks: &mut OracleChecks) {
    let mut found = Vec::new();
    if let [rule] = actual.rules.as_slice()
        && let RuleCut::Split(cut) = &rule.cut
        && cut.emit == StepScope::CrossFile
        && cut.steps == rule.scopes
        && let [crossing] = cut.crossing.as_slice()
        && crossing.keys.is_empty()
        && crossing.bound == CrossingBound::All
        && let SubjectScope::AdmittedBy(subject) = crossing.subject
    {
        let names = Shape::as_ref(&crossing.shape)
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
    builder::matches_rows(checks, "dependency-crossing", expected, &found);
}

/// Cut a corpus query whose emitted rows feed a project dependency join.
pub(crate) struct DependencyCutReplay;

impl<L: LowerServicePort + 'static> ReplayCase<RecordingKit, L> for DependencyCutReplay {
    const OPERATION: OperationId = OperationId::new("plan.dependency-cut");
    type Prepared = LowerInput<L>;
    type Expected = Vec<String>;
    type Output<'a> = Plan;

    fn prepare(
        capture: &Capture,
        kit: L,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_crossing(capture, kit)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        <LowerReplay<ComponentKit> as ReplayCase<ComponentKit, L>>::run(state)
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

impl<L: LowerServicePort + 'static> ReplayCase<RecordingKit, L> for ProjectCrossingReplay {
    const OPERATION: OperationId = OperationId::new("plan.project-crossing");
    type Prepared = LowerInput<L>;
    type Expected = Vec<String>;
    type Output<'a> = Plan;

    fn prepare(
        capture: &Capture,
        kit: L,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_crossing(capture, kit)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        <LowerReplay<ComponentKit> as ReplayCase<ComponentKit, L>>::run(state)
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

impl<L: LowerServicePort + 'static> ReplayCase<RecordingKit, L> for SubjectColumnsReplay {
    const OPERATION: OperationId = OperationId::new("plan.subject-columns");
    type Prepared = LowerInput<L>;
    type Expected = Vec<String>;
    type Output<'a> = Plan;

    fn prepare(
        capture: &Capture,
        kit: L,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_crossing(capture, kit)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        <LowerReplay<ComponentKit> as ReplayCase<ComponentKit, L>>::run(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verify_crossing(expected, &actual, checks);
    }
}

/// Restore inputs and independent archive rows for the demand workload.
fn prepare_demand<L>(
    capture: &Capture,
    kit: L,
) -> Result<Preparation<LowerInput<L>, Vec<String>>, ReplayError>
where
    L: LowerServicePort,
{
    Ok(Preparation {
        prepared: LowerInput {
            service: kit,
            inputs: kind_check::control_inputs(capture, "controls/children.ryoql")?,
        },
        expected: kind_check::expected_lines(capture, "KEYED\t")?,
    })
}

/// Check the demand workload outside the measured call.
fn verify_demand(expected: &[String], actual: &Plan, checks: &mut OracleChecks) {
    let mut found = Vec::new();
    if let [rule] = actual.rules.as_slice()
        && let RuleCut::Split(cut) = &rule.cut
    {
        for crossing in &cut.crossing {
            if let [parent, child, ..] = Shape::as_ref(&crossing.shape)
                && parent.name.as_ref() == "parent"
                && child.name.as_ref() == "child"
                && let CrossingBound::KeyedBy {
                    column,
                    nodes:
                        NodeDemand::Column {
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
    builder::matches_rows(checks, "parent-column-demand", expected, &found);
}

/// Prove which parent rows a cross-file join can consume.
pub(crate) struct KeyedDemandReplay;

impl<L: LowerServicePort + 'static> ReplayCase<RecordingKit, L> for KeyedDemandReplay {
    const OPERATION: OperationId = OperationId::new("plan.keyed-demand");
    type Prepared = LowerInput<L>;
    type Expected = Vec<String>;
    type Output<'a> = Plan;

    fn prepare(
        capture: &Capture,
        kit: L,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_demand(capture, kit)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        <LowerReplay<ComponentKit> as ReplayCase<ComponentKit, L>>::run(state)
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

impl<L: LowerServicePort + 'static> ReplayCase<RecordingKit, L> for NodeOriginReplay {
    const OPERATION: OperationId = OperationId::new("plan.node-origin");
    type Prepared = LowerInput<L>;
    type Expected = Vec<String>;
    type Output<'a> = Plan;

    fn prepare(
        capture: &Capture,
        kit: L,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_demand(capture, kit)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        <LowerReplay<ComponentKit> as ReplayCase<ComponentKit, L>>::run(state)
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

impl<L: LowerServicePort + 'static> ReplayCase<RecordingKit, L> for FilterReplay {
    const OPERATION: OperationId = OperationId::new("plan.pushdown");
    type Prepared = LowerInput<L>;
    type Expected = Vec<String>;
    type Output<'a> = Plan;

    fn prepare(
        capture: &Capture,
        kit: L,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let inputs = kind_check::control_inputs(capture, "controls/filtered.ryoql")?;
        Ok(Preparation {
            prepared: LowerInput {
                service: kit,
                inputs,
            },
            expected: kind_check::expected_lines(capture, "FILTER\t")?,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        <LowerReplay<ComponentKit> as ReplayCase<ComponentKit, L>>::run(state)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let mut found = Vec::new();
        if let [rule] = actual.rules.as_slice()
            && let RuleCut::Split(cut) = &rule.cut
            && let [crossing] = cut.crossing.as_slice()
            && rule.scopes.get(usize::from(crossing.step)) == Some(&StepScope::PerFile)
            && let Some(OperatorCall::Select(filter)) = rule.steps.get(usize::from(crossing.step))
            && let [input] = filter.sources.as_slice()
            && let RowCondition::Tested(term) = &filter.condition
            && let PlanExpression::Compare(test) = term.as_ref()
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
        builder::matches_rows(checks, "pushed-predicate", expected, &found);
    }
}

/// Resolve the held catalog relation for a file-keyed project join.
pub(crate) struct SliceReplay;

impl<L: LowerServicePort + 'static> ReplayCase<RecordingKit, L> for SliceReplay {
    const OPERATION: OperationId = OperationId::new("plan.project-relations");
    type Prepared = LowerInput<L>;
    type Expected = Vec<String>;
    type Output<'a> = Plan;

    fn prepare(
        capture: &Capture,
        kit: L,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let inputs = kind_check::control_inputs(capture, "controls/sliced.ryoql")?;
        Ok(Preparation {
            prepared: LowerInput {
                service: kit,
                inputs,
            },
            expected: kind_check::expected_lines(capture, "SLICE\t")?,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        <LowerReplay<ComponentKit> as ReplayCase<ComponentKit, L>>::run(state)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let mut found = Vec::new();
        if let [rule] = actual.rules.as_slice()
            && let RuleSlice::Sliced(slice) = &rule.slice
            && slice.steps.len() == rule.steps.len()
            && slice.steps.iter().all(|scope| *scope == StepScope::PerFile)
        {
            for relation in &slice.relations {
                found.push(format!("SLICE\trelation={relation:?}"));
            }
        }
        builder::matches_rows(checks, "held-relations", expected, &found);
    }
}

/// Measure one topological pass over the marked primary rule.
pub(crate) struct TopologicalReplay;
impl<P: PartitionServicePort + 'static> ReplayCase<RecordingKit, P> for TopologicalReplay {
    const OPERATION: OperationId = OperationId::new("plan.classify-steps");
    type Prepared = PartitionInput<P>;
    type Expected = PartitionExpected;
    type Output<'a> = (&'a CorpusInputs, Vec<PartitionedRule>);

    fn prepare(
        capture: &Capture,
        kit: P,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let mut inputs = kind_check::load_inputs(capture)?;
        inputs.pack.rules.truncate(1);
        inputs.rule_ids.truncate(1);
        let rows = kind_check::expected_lines(capture, "PARTITION\t0\t")?;
        prepare_cuts(
            inputs,
            rows,
            kit,
            capture.operation_count(<Self as ReplayCase<RecordingKit, P>>::OPERATION)?,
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
                if matches!(call, OperatorCall::SubtreeClass(_)) {
                    found.push(format!(
                        "{prefix}\tscope={scope:?}\tcut={}",
                        builder::format_cut(&rule.cut)
                    ));
                }
            }
        }
    }
    builder::matches_rows(checks, "class-confinement", &expected.rows, &found);
}

/// Discard the class column after a same-class join.
pub(crate) struct ConfinedClassReplay;
impl<P: PartitionServicePort + 'static> ReplayCase<RecordingKit, P> for ConfinedClassReplay {
    const OPERATION: OperationId = OperationId::new("plan.class-local");
    type Prepared = PartitionInput<P>;
    type Expected = PartitionExpected;
    type Output<'a> = (&'a CorpusInputs, Vec<PartitionedRule>);
    fn prepare(
        capture: &Capture,
        kit: P,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let inputs = kind_check::control_inputs(capture, "controls/class-local.ryoql")?;
        let rows = kind_check::expected_lines(capture, "CLASS-LOCAL\t")?;
        prepare_cuts(
            inputs,
            rows,
            kit,
            capture.operation_count(<Self as ReplayCase<RecordingKit, P>>::OPERATION)?,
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
impl<P: PartitionServicePort + 'static> ReplayCase<RecordingKit, P> for EscapedClassReplay {
    const OPERATION: OperationId = OperationId::new("plan.class-escaped");
    type Prepared = PartitionInput<P>;
    type Expected = PartitionExpected;
    type Output<'a> = (&'a CorpusInputs, Vec<PartitionedRule>);
    fn prepare(
        capture: &Capture,
        kit: P,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let inputs = kind_check::control_inputs(capture, "controls/class-escaped.ryoql")?;
        let rows = kind_check::expected_lines(capture, "CLASS-ESCAPED\t")?;
        prepare_cuts(
            inputs,
            rows,
            kit,
            capture.operation_count(<Self as ReplayCase<RecordingKit, P>>::OPERATION)?,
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

impl<L: LowerServicePort + 'static> ReplayCase<RecordingKit, L> for PartitionRuleReplay {
    const OPERATION: OperationId = OperationId::new("plan.partition-rule");
    type Prepared = LowerInput<L>;
    type Expected = PrimaryExpected;
    type Output<'a> = Plan;

    fn prepare(
        capture: &Capture,
        kit: L,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        lower::prepare_primary(capture, kit)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        <LowerReplay<ComponentKit> as ReplayCase<ComponentKit, L>>::run(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        lower::verify_primary(expected, &actual, checks);
    }
}

/// Classify ordinary step locality and convert it to worker scopes.
pub(crate) struct ClassifyScopesReplay;

impl<L: LowerServicePort + 'static> ReplayCase<RecordingKit, L> for ClassifyScopesReplay {
    const OPERATION: OperationId = OperationId::new("plan.classify-scopes");
    type Prepared = LowerInput<L>;
    type Expected = PrimaryExpected;
    type Output<'a> = Plan;

    fn prepare(
        capture: &Capture,
        kit: L,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        lower::prepare_primary(capture, kit)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        <LowerReplay<ComponentKit> as ReplayCase<ComponentKit, L>>::run(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        lower::verify_primary(expected, &actual, checks);
    }
}

/// Determine the cut and the dependencies that cross the file boundary.
pub(crate) struct RuleCutReplay;

impl<L: LowerServicePort + 'static> ReplayCase<RecordingKit, L> for RuleCutReplay {
    const OPERATION: OperationId = OperationId::new("plan.rule-cut");
    type Prepared = LowerInput<L>;
    type Expected = PrimaryExpected;
    type Output<'a> = Plan;

    fn prepare(
        capture: &Capture,
        kit: L,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        lower::prepare_primary(capture, kit)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        <LowerReplay<ComponentKit> as ReplayCase<ComponentKit, L>>::run(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        lower::verify_primary(expected, &actual, checks);
    }
}
