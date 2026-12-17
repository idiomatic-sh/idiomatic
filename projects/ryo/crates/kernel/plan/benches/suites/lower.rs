//! Replay lowering, logical program merging, and typed query judgment across the four corpora.

use crate::builder;
use crate::fixtures;
use crate::graph as setup;
use crate::suites::kind_check;
use crate::suites::kind_check::CorpusInputs;
use crate::suites::typing;
use divan::Bencher;
use instrumentation::Instruments;
use instrumentation::Off;
use ryo_operators::prepare::types::{LogicalProgram, OwnedLogicalProgram};
use ryo_operators::steps::types::PlanNodeId;
use ryo_plan::expansion::types::Steps;
use ryo_plan::lower::errors::PlanError;
use ryo_plan::lower::interface::LowerServicePort;
use ryo_plan::lower::types::BindingNumber;
use ryo_plan::lower::types::JudgedQuery;
use ryo_plan::lower::types::LowerRequest;
use ryo_plan::lower::types::Plan;
use ryo_plan::lower::types::StepNodes;
use ryo_plan::lower::types::WorkerRule;
use ryo_plan::passes::interface::PassesServicePort as _;
use ryo_relations::description::types::KindVocabularies;
use ryo_replay::Capture;
use ryo_replay::ComponentKit;
use ryo_replay::Counterexample;
use ryo_replay::OperationId;
use ryo_replay::OracleChecks;
use ryo_replay::Preparation;
use ryo_replay::RecordingKit;
use ryo_replay::ReplayCase;
use ryo_replay::ReplayError;
use ryo_ryoql::check::types::CheckedQuery;
use ryo_table::table::types::Count;
use std::collections::BTreeSet;
use std::hint;
use std::marker::PhantomData;

use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort as _;
use ryo_plan::lower::types::LogicalInputs;

/// Base iteration count for paired Divan growth benchmarks; large size is `4 * BASE_INPUTS`.
pub(crate) const BASE_INPUTS: u16 = 4;

/// Replay case measuring full pack lowering, passes, kind checking, and partitioning.
pub(crate) struct LowerReplay<I>(PhantomData<I>);

/// Prepared state for [`LowerReplay`].
pub(crate) struct LowerInput<L> {
    /// Lowering service bound to the active recording kit.
    pub(crate) service: L,
    /// Restored corpus inputs.
    pub(crate) inputs: CorpusInputs,
}

/// Expected oracle lines and rule labels for [`LowerReplay`].
#[derive(Eq, PartialEq)]
pub(crate) struct LowerExpected {
    /// Complete expected capture text.
    capture: String,
    /// Rule identifiers in ordinal order.
    rule_ids: Vec<String>,
}

impl<Owner: ?Sized> Counterexample<Owner> for LowerExpected {
    fn change(&mut self) -> Result<(), ReplayError> {
        fixtures::change_cut(&mut self.capture)
    }
}

impl<I, L: LowerServicePort + 'static> ReplayCase<I, L> for LowerReplay<I>
where
    I: Instruments,
{
    const OPERATION: OperationId = OperationId::new("plan.lower");
    type Prepared = LowerInput<L>;
    type Expected = LowerExpected;
    type Output<'a>
        = Plan
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: L,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let inputs = kind_check::load_inputs(capture)?;
        if capture.operation_count(<Self as ReplayCase<I, L>>::OPERATION)? != 1_u64 {
            return Err(ReplayError::new("expected one lower load operation"));
        }
        let expected = LowerExpected {
            capture: kind_check::text(capture, "expected.capture")?.to_owned(),
            rule_ids: inputs.rule_ids.clone(),
        };
        Ok(Preparation {
            prepared: LowerInput {
                service: kit,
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
        let rows = builder::lower_rows(&actual, &expected.rule_ids);
        for (prefix, check_name) in [
            ("SUMMARY\t", "lower-summary"),
            ("RULE\t", "lower-planned-rules"),
            ("RELATION\t", "lower-relations"),
        ] {
            let wanted: Vec<String> = expected
                .capture
                .lines()
                .filter(|line| line.starts_with(prefix))
                .map(str::to_owned)
                .collect();
            let found: Vec<String> = rows
                .iter()
                .filter(|line| line.starts_with(prefix))
                .cloned()
                .collect();
            builder::matches_rows(checks, check_name, &wanted, &found);
        }
    }
}

/// Replay case measuring logical program merging across planned corpus rules.
pub(crate) struct LogicalReplay<I>(PhantomData<I>);

/// Prepared state for [`LogicalReplay`].
pub(crate) struct LogicalInput<L> {
    /// Lowering service bound to the active recording kit.
    service: L,
    /// Lowered plan prepared outside timing.
    plan: Plan,
    /// Worker rule bindings merged during timing.
    worker_rules: Vec<WorkerRule>,
}

/// Expected oracle lines and per-binding step counts for [`LogicalReplay`].
#[derive(Eq, PartialEq)]
pub(crate) struct LogicalExpected {
    /// Expected `LOGICAL` lines.
    rows: Vec<String>,
    /// Step counts for each bound rule in binding order.
    step_counts: Vec<usize>,
}

impl<Owner: ?Sized> Counterexample<Owner> for LogicalExpected {
    fn change(&mut self) -> Result<(), ReplayError> {
        fixtures::change_merged_nodes(&mut self.rows)
    }
}

impl<I, L: LowerServicePort + 'static> ReplayCase<I, L> for LogicalReplay<I>
where
    I: Instruments,
{
    const OPERATION: OperationId = OperationId::new("plan.logical");
    type Prepared = LogicalInput<L>;
    type Expected = LogicalExpected;
    type Output<'a>
        = Result<StepNodes, ReplayError>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: L,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_logical(capture, kit, <Self as ReplayCase<I, L>>::OPERATION)
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let logical = state.service.logical(&state.plan, &state.worker_rules);
        let lists = LogicalInputs::from(&logical);
        let program = state.service.program(&logical, &lists);
        if program == LogicalProgram::default() {
            return Err(ReplayError::new("missing logical program for corpus rules"));
        }
        Ok(StepNodes::from(logical))
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(nodes) => verify_bindings(expected, &nodes, checks),
            Err(error) => checks.check("logical-merged-nodes", Err(error)),
        }
    }
}

/// Compare every binding's merged nodes against the captured counts.
fn verify_bindings(expected: &LogicalExpected, actual: &StepNodes, checks: &mut OracleChecks) {
    let mut unique_nodes: BTreeSet<PlanNodeId> = BTreeSet::new();
    let mut mapped_steps = 0_usize;
    let bindings = actual.as_ref();
    if bindings.len() != expected.step_counts.len() {
        checks.check(
            "logical-merged-nodes",
            Err(ReplayError::new("unexpected worker binding count")),
        );
        return;
    }
    for (binding_index, &steps) in expected.step_counts.iter().enumerate() {
        let binding = BindingNumber(Count::from(binding_index));
        let Some(mapped) = bindings.get(&binding).filter(|nodes| nodes.len() == steps) else {
            checks.check(
                "logical-merged-nodes",
                Err(ReplayError::new("missing or incomplete binding")),
            );
            return;
        };
        unique_nodes.extend(mapped.iter().copied());
        mapped_steps += mapped.len();
    }
    let found = vec![format!(
        "LOGICAL\trules={}\tnodes={}\tmapped_steps={mapped_steps}",
        expected.step_counts.len(),
        unique_nodes.len(),
    )];
    builder::matches_rows(checks, "logical-merged-nodes", &expected.rows, &found);
}

/// Select the complete judgment or a single production entry inside it.
pub(crate) trait JudgeTarget {
    /// Manifest operation for this measurement.
    const OPERATION: OperationId;
    /// Select just the first root (the corpus rule) for a single component dispatch.
    const PRIMARY_ONLY: bool;
    /// Recorder injected through the production constructor.
    type Kit: Instruments;
    /// Bind the target before running the checked queries.
    fn kit(kit: RecordingKit) -> Self::Kit;
}

/// Observe the complete judgment with all its nested events.
pub(crate) struct FullJudgment;
impl JudgeTarget for FullJudgment {
    const OPERATION: OperationId = OperationId::new("plan.judge");
    const PRIMARY_ONLY: bool = false;
    type Kit = RecordingKit;
    fn kit(kit: RecordingKit) -> Self::Kit {
        kit
    }
}

/// Count the distinct dependencies of each emitted result.
pub(crate) struct ReachableSteps;
impl JudgeTarget for ReachableSteps {
    const OPERATION: OperationId = OperationId::new("plan.reachable-steps");
    const PRIMARY_ONLY: bool = true;
    type Kit = ComponentKit;
    fn kit(kit: RecordingKit) -> Self::Kit {
        kit.at_point("ryo_plan::lower::concepts::split::service::count_reachable_steps")
    }
}

/// Assemble the declarations, parameters and program of a standalone query.
pub(crate) struct QueryPack;
impl JudgeTarget for QueryPack {
    const OPERATION: OperationId = OperationId::new("plan.query-pack");
    const PRIMARY_ONLY: bool = true;
    type Kit = ComponentKit;
    fn kit(kit: RecordingKit) -> Self::Kit {
        kit.at_point("ryo_plan::lower::concepts::judge::service::build_judge_pack")
    }
}

/// Replay a typed query judgment over checked corpus queries.
pub(crate) struct JudgeReplay<I>(PhantomData<I>);

/// Prepared state for [`JudgeReplay`].
pub(crate) struct JudgeInput<L> {
    /// Lowering service bound to the active recording kit.
    service: L,
    /// Front-checked corpus queries.
    checked: Vec<CheckedQuery>,
    /// Corpus syntax kind vocabulary.
    kinds: KindVocabularies,
}

/// Expected oracle lines and rule labels for [`JudgeReplay`].
#[derive(Eq, PartialEq)]
pub(crate) struct JudgeExpected {
    /// Expected `JUDGE` lines.
    rows: Vec<String>,
    /// Rule identifiers matching query order.
    rule_ids: Vec<String>,
}

impl<Owner: ?Sized> Counterexample<Owner> for JudgeExpected {
    fn change(&mut self) -> Result<(), ReplayError> {
        fixtures::change_heading(&mut self.rows)
    }
}

impl<T: JudgeTarget, L: LowerServicePort + 'static> ReplayCase<RecordingKit, L> for JudgeReplay<T> {
    const OPERATION: OperationId = T::OPERATION;
    type Prepared = JudgeInput<L>;
    type Expected = JudgeExpected;
    type Output<'a>
        = Vec<Result<JudgedQuery, PlanError>>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: L,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let mut inputs = kind_check::load_inputs(capture)?;
        let mut rows = kind_check::expected_lines(capture, "JUDGE\t")?;
        if T::PRIMARY_ONLY {
            inputs.requests.truncate(1);
            inputs.rule_ids.truncate(1);
            rows.truncate(1);
        }
        let checked = typing::check_queries(&inputs.requests)?;
        if u64::try_from(checked.len()).ok()
            != Some(capture.operation_count(<Self as ReplayCase<RecordingKit, L>>::OPERATION)?)
        {
            return Err(ReplayError::new("judge query count differs from capture"));
        }
        Ok(Preparation {
            prepared: JudgeInput {
                service: kit,
                checked,
                kinds: inputs.kinds,
            },
            expected: JudgeExpected {
                rows,
                rule_ids: inputs.rule_ids,
            },
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state
            .checked
            .iter()
            .map(|query| state.service.judge(query, &state.kinds))
            .collect()
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let mut found = Vec::with_capacity(actual.len());
        for (rule_id, verdict) in expected.rule_ids.iter().zip(actual) {
            match verdict {
                Ok(judged) => {
                    let headings = judged
                        .headings
                        .iter()
                        .map(AsRef::as_ref)
                        .collect::<Vec<_>>()
                        .join(",");
                    found.push(format!(
                        "JUDGE\t{rule_id}\tsteps={}\theadings={headings}",
                        u64::from(judged.steps),
                    ));
                }
                Err(error) => found.push(format!("JUDGE\t{rule_id}\trefused={error}")),
            }
        }
        builder::matches_rows(checks, "judge-steps-and-headings", &expected.rows, &found);
    }
}

/// Measure [`LowerServicePort::lower`] per pack across `size` iterations.
pub(crate) fn lower(bencher: Bencher<'_, '_>, size: u16) -> Result<(), ReplayError> {
    let inputs = kind_check::default_inputs()?;
    let planner = fixtures::service(Off);
    bencher.bench_local(|| {
        for _iteration in 0..size {
            let plan = planner.lower(LowerRequest {
                packs: hint::black_box(std::slice::from_ref(&inputs.pack)),
                hosted: &[],
                declared: hint::black_box(&inputs.declared),
                kinds: hint::black_box(&inputs.kinds),
            });
            drop(hint::black_box(plan));
        }
    });
    Ok(())
}

/// Measure [`LowerServicePort::logical`] per merge across `size` iterations.
pub(crate) fn logical(bencher: Bencher<'_, '_>, size: u16) -> Result<(), ReplayError> {
    let inputs = kind_check::default_inputs()?;
    let planner = fixtures::service(Off);
    let plan = planner.lower(LowerRequest {
        packs: std::slice::from_ref(&inputs.pack),
        hosted: &[],
        declared: &inputs.declared,
        kinds: &inputs.kinds,
    });
    let (worker_rules, _) = builder::build_worker_rules(&plan);
    bencher.bench_local(|| {
        for _iteration in 0..size {
            let nodes = {
                let logical =
                    planner.logical(hint::black_box(&plan), hint::black_box(&worker_rules));
                let lists = LogicalInputs::from(&logical);
                let _program = hint::black_box(planner.program(&logical, &lists));
                StepNodes::from(logical)
            };
            drop(hint::black_box(nodes));
        }
    });
    Ok(())
}

/// Measure [`LowerServicePort::judge`] across `size` checked queries.
pub(crate) fn judge(bencher: Bencher<'_, '_>, size: u16) -> Result<(), ReplayError> {
    let inputs = kind_check::default_inputs()?;
    let checked = typing::check_queries(&inputs.requests)?;
    let planner = fixtures::service(Off);
    bencher.bench_local(|| {
        for query in checked.iter().cycle().take(usize::from(size)) {
            let verdict = planner.judge(hint::black_box(query), hint::black_box(&inputs.kinds));
            drop(hint::black_box(verdict));
        }
    });
    Ok(())
}

/// The archive contains both the emitted rule and its partition decision.
#[derive(Eq, PartialEq)]
pub(crate) struct PrimaryExpected {
    /// Root identities in pack order.
    rule_ids: Vec<String>,
    /// Archived steps and dense emit position.
    rule: Vec<String>,
    /// Archived cut, slice and scope counts.
    partition: Vec<String>,
}

impl<Owner: ?Sized> Counterexample<Owner> for PrimaryExpected {
    fn change(&mut self) -> Result<(), ReplayError> {
        fixtures::change_cut(
            self.rule
                .first_mut()
                .ok_or_else(|| ReplayError::new("no captured rule cut"))?,
        )
    }
}

/// Restore inputs and independent archive rows for the primary workload.
pub(crate) fn prepare_primary<L>(
    capture: &Capture,
    kit: L,
) -> Result<Preparation<LowerInput<L>, PrimaryExpected>, ReplayError>
where
    L: LowerServicePort,
{
    let mut inputs = kind_check::load_inputs(capture)?;
    inputs.pack.rules.truncate(1);
    inputs.rule_ids.truncate(1);
    Ok(Preparation {
        expected: PrimaryExpected {
            rule: kind_check::expected_lines(capture, "RULE\t0\t")?,
            partition: kind_check::expected_lines(capture, "PARTITION\t0\t")?,
            rule_ids: inputs.rule_ids.clone(),
        },
        prepared: LowerInput {
            service: kit,
            inputs,
        },
    })
}

/// Check the primary workload outside the measured call.
pub(crate) fn verify_primary(expected: &PrimaryExpected, actual: &Plan, checks: &mut OracleChecks) {
    let partition = builder::partition_rows(actual, &expected.rule_ids);
    let rules: Vec<_> = builder::lower_rows(actual, &expected.rule_ids)
        .into_iter()
        .filter(|row| row.starts_with("RULE\t"))
        .collect();
    builder::matches_rows(checks, "primary-rule", &expected.rule, &rules);
    builder::matches_rows(checks, "primary-partition", &expected.partition, &partition);
}

/// Check every syntax kind in the primary rule against its linked vocabulary.
pub(crate) struct CheckKindsReplay;

impl<L: LowerServicePort + 'static> ReplayCase<RecordingKit, L> for CheckKindsReplay {
    const OPERATION: OperationId = OperationId::new("plan.check-kinds");
    type Prepared = LowerInput<L>;
    type Expected = PrimaryExpected;
    type Output<'a> = Plan;

    fn prepare(
        capture: &Capture,
        kit: L,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_primary(capture, kit)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        <LowerReplay<ComponentKit> as ReplayCase<ComponentKit, L>>::run(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verify_primary(expected, &actual, checks);
    }
}

/// Lower one scan through an unfiltered projection with renamed columns.
fn prepare_scan<L>(
    capture: &Capture,
    path: &str,
    kit: L,
) -> Result<Preparation<LowerInput<L>, Vec<String>>, ReplayError>
where
    L: LowerServicePort,
{
    Ok(Preparation {
        prepared: LowerInput {
            inputs: kind_check::control_inputs(capture, path)?,
            service: kit,
        },
        expected: kind_check::expected_lines(capture, "SCAN\t")?,
    })
}

/// Unfold one-to-one projections before interning each batch of steps.
pub(crate) struct BaseProjectionsReplay;

impl<L: LowerServicePort + 'static> ReplayCase<RecordingKit, L> for BaseProjectionsReplay {
    const OPERATION: OperationId = OperationId::new("plan.unfold");
    type Prepared = LowerInput<L>;
    type Expected = Vec<String>;
    type Output<'a> = Plan;
    fn prepare(
        capture: &Capture,
        kit: L,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_scan(capture, "controls/projection.ryoql", kit)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        <LowerReplay<ComponentKit> as ReplayCase<ComponentKit, L>>::run(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let steps = match actual.rules.as_slice() {
            [rule] => rule.steps.as_slice(),
            _ => &[],
        };
        builder::verify_scan("normalized-scan", "SCAN", expected, steps, checks);
    }
}

/// Intern literals and normalize select aliases for a batch of steps.
pub(crate) struct StepInternerReplay;

impl<L: LowerServicePort + 'static> ReplayCase<RecordingKit, L> for StepInternerReplay {
    const OPERATION: OperationId = OperationId::new("plan.intern");
    type Prepared = LowerInput<L>;
    type Expected = Vec<String>;
    type Output<'a> = Plan;
    fn prepare(
        capture: &Capture,
        kit: L,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        Ok(Preparation {
            prepared: LowerInput {
                inputs: kind_check::control_pack(
                    capture,
                    &["controls/projection.ryoql", "controls/direct.ryoql"],
                )?,
                service: kit,
            },
            expected: kind_check::expected_lines(capture, "SHARED\t")?,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        <LowerReplay<ComponentKit> as ReplayCase<ComponentKit, L>>::run(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        builder::verify_shared(expected, &actual, checks);
    }
}

/// The unique native id makes the helper projection safe to remove.
pub(crate) struct BaseKeysReplay;

impl<L: LowerServicePort + 'static> ReplayCase<RecordingKit, L> for BaseKeysReplay {
    const OPERATION: OperationId = OperationId::new("plan.base-keys");
    type Prepared = LowerInput<L>;
    type Expected = Vec<String>;
    type Output<'a> = Plan;
    fn prepare(
        capture: &Capture,
        kit: L,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        Ok(Preparation {
            prepared: LowerInput {
                inputs: kind_check::control_inputs(capture, "controls/native-key.ryoql")?,
                service: kit,
            },
            expected: kind_check::expected_lines(capture, "KEY-SCAN\t")?,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        <LowerReplay<ComponentKit> as ReplayCase<ComponentKit, L>>::run(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let steps = match actual.rules.as_slice() {
            [rule] => rule.steps.get(..2).unwrap_or_default(),
            _ => &[],
        };
        builder::verify_scan("normalized-scan", "KEY-SCAN", expected, steps, checks);
    }
}

/// Capture a lowered pack outside the selected logical operation.
fn prepare_logical<L>(
    capture: &Capture,
    kit: L,
    operation: OperationId,
) -> Result<Preparation<LogicalInput<L>, LogicalExpected>, ReplayError>
where
    L: LowerServicePort,
{
    let inputs = kind_check::load_inputs(capture)?;
    if capture.operation_count(operation)? != 1_u64 {
        return Err(ReplayError::new("expected one logical merge operation"));
    }
    let prep = fixtures::service(Off);
    let plan = prep.lower(LowerRequest {
        packs: std::slice::from_ref(&inputs.pack),
        hosted: &[],
        declared: &inputs.declared,
        kinds: &inputs.kinds,
    });
    let (worker_rules, step_counts) = builder::build_worker_rules(&plan);
    let rows = kind_check::expected_lines(capture, "LOGICAL\t")?;
    Ok(Preparation {
        prepared: LogicalInput {
            service: kit,
            plan,
            worker_rules,
        },
        expected: LogicalExpected { rows, step_counts },
    })
}

/// Price the worker graph merge before assembling the borrowed logical program.
pub(crate) struct WorkerMergeReplay;

impl<L: LowerServicePort + 'static> ReplayCase<RecordingKit, L> for WorkerMergeReplay {
    const OPERATION: OperationId = OperationId::new("plan.worker-merge");
    type Prepared = LogicalInput<L>;
    type Expected = LogicalExpected;
    type Output<'a> = StepNodes;
    fn prepare(
        capture: &Capture,
        kit: L,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_logical(
            capture,
            kit,
            <Self as ReplayCase<RecordingKit, L>>::OPERATION,
        )
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        StepNodes::from(state.service.logical(&state.plan, &state.worker_rules))
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verify_bindings(expected, &actual, checks);
    }
}

/// Merge a direct scan with a pair of narrower and aliased scans.
pub(crate) struct WidenReplay;

impl<L: LowerServicePort + 'static> ReplayCase<RecordingKit, L> for WidenReplay {
    const OPERATION: OperationId = OperationId::new("plan.widen");
    type Prepared = LogicalInput<L>;
    type Expected = Vec<String>;
    type Output<'a> = OwnedLogicalProgram;
    fn prepare(
        capture: &Capture,
        kit: L,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let inputs =
            kind_check::control_pack(capture, &["controls/direct.ryoql", "controls/widen.ryoql"])?;
        let plan = fixtures::service(Off).lower(LowerRequest {
            packs: std::slice::from_ref(&inputs.pack),
            hosted: &[],
            declared: &inputs.declared,
            kinds: &inputs.kinds,
        });
        let (worker_rules, _counts) = builder::build_worker_rules(&plan);
        if worker_rules.len() != 2 {
            return Err(ReplayError::new("widening requires both captured scans"));
        }
        Ok(Preparation {
            prepared: LogicalInput {
                service: kit,
                plan,
                worker_rules,
            },
            expected: kind_check::expected_lines(capture, "WIDENED\t")?,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let logical = state.service.logical(&state.plan, &state.worker_rules);
        let lists = LogicalInputs::from(&logical);
        let program = state.service.program(&logical, &lists);
        ryo_operators::prepare::concepts::logical_program::factory::new(Off)
            .capture_logical(&program)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        builder::verify_widening(expected, &actual, checks);
    }
}

/// Normalize one explicitly aliased scan of the captured syntax kind.
pub(crate) struct NormalizeSelectReplay;

impl<L: LowerServicePort + 'static> ReplayCase<RecordingKit, L> for NormalizeSelectReplay {
    const OPERATION: OperationId = OperationId::new("plan.normalize-select");
    type Prepared = (LowerInput<L>, Steps);
    // Challenge the normalized answer. The pre-pass graph is supporting evidence.
    type Expected = (Vec<String>, Vec<String>);
    type Output<'a> = (Plan, &'a Steps);
    fn prepare(
        capture: &Capture,
        kit: L,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let inputs = kind_check::control_inputs(capture, "controls/direct.ryoql")?;
        let mut before = crate::suites::passes::capture_steps(&inputs)?.pack;
        setup::passes(Off).mark(&mut before);
        Ok(Preparation {
            prepared: (
                LowerInput {
                    inputs,
                    service: kit,
                },
                before,
            ),
            expected: (
                kind_check::expected_lines(capture, "DIRECT-OUTPUT\t")?,
                kind_check::expected_lines(capture, "DIRECT-INPUT\t")?,
            ),
        })
    }
    fn run((input, before): &mut Self::Prepared) -> Self::Output<'_> {
        (
            <LowerReplay<ComponentKit> as ReplayCase<ComponentKit, L>>::run(input),
            before,
        )
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let (plan, before) = actual;
        let steps = match plan.rules.as_slice() {
            [rule] => rule.steps.as_slice(),
            _ => &[],
        };
        let (output, input) = expected;
        builder::verify_scan("written-scan", "DIRECT-INPUT", input, &before[..], checks);
        builder::verify_scan("normalized-scan", "DIRECT-OUTPUT", output, steps, checks);
    }
}
