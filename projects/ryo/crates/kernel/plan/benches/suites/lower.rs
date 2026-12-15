//! Replay lowering, logical program merging, and typed query judgment across the four corpora.

use crate::builder::matches_rows;
use crate::builder::{build_worker_rules, lower_rows, verify_scan};
use crate::fixtures::{Environment, service};
use crate::suites::kind_check::{CorpusInputs, default_inputs, expected_lines, load_inputs, text};
use crate::suites::typing::check_queries;
use instrumentation::{Instruments, Off};
use ryo_operators::PlanNodeId;
use ryo_plan::expansion::{service::calls, types::Steps};
use ryo_plan::lower::service::step_nodes_map;
use ryo_plan::{
    LowerService,
    lower::errors::PlanError,
    lower::interface::Lower as _,
    lower::types::{BindingNumber, JudgedQuery, LowerRequest, Plan, StepNodes, WorkerRule},
};
use ryo_relations::description::types::KindVocabularies;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_ryoql::CheckedQuery;
use ryo_table::table::types::Count;
use std::collections::BTreeSet;
use std::hint::black_box;
use std::marker::PhantomData;

/// Base iteration count for paired Divan growth benchmarks; large size is `4 * BASE_INPUTS`.
pub(crate) const BASE_INPUTS: u16 = 4;

/// Replay case measuring full pack lowering, passes, kind checking, and partitioning.
pub(crate) struct LowerReplay<I>(PhantomData<I>);

/// Prepared state for [`LowerReplay`].
pub(crate) struct LowerInput<I>
where
    I: Instruments,
{
    /// Lowering service bound to the active recording kit.
    pub(crate) service: LowerService<Environment<I>>,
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

impl<Owner: ?Sized> ryo_replay::Counterexample<Owner> for LowerExpected {
    fn change(&mut self) -> Result<(), ReplayError> {
        crate::fixtures::change_cut(&mut self.capture)
    }
}

impl<I> ReplayCase<I> for LowerReplay<I>
where
    I: Instruments,
{
    const OPERATION: OperationId = OperationId::new("plan.lower");
    type Prepared = LowerInput<I>;
    type Expected = LowerExpected;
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
            return Err(ReplayError::new("expected one lower load operation"));
        }
        let expected = LowerExpected {
            capture: text(capture, "expected.capture")?.to_owned(),
            rule_ids: inputs.rule_ids.clone(),
        };
        Ok(Preparation {
            prepared: LowerInput {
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
        let rows = lower_rows(&actual, &expected.rule_ids);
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
            matches_rows(checks, check_name, &wanted, &found);
        }
    }
}

/// Replay case measuring logical program merging across planned corpus rules.
pub(crate) struct LogicalReplay<I>(PhantomData<I>);

/// Prepared state for [`LogicalReplay`].
pub(crate) struct LogicalInput<I>
where
    I: Instruments,
{
    /// Lowering service bound to the active recording kit.
    service: LowerService<Environment<I>>,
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

impl<Owner: ?Sized> ryo_replay::Counterexample<Owner> for LogicalExpected {
    fn change(&mut self) -> Result<(), ReplayError> {
        crate::fixtures::change_merged_nodes(&mut self.rows)
    }
}

impl<I> ReplayCase<I> for LogicalReplay<I>
where
    I: Instruments,
{
    const OPERATION: OperationId = OperationId::new("plan.logical");
    type Prepared = LogicalInput<I>;
    type Expected = LogicalExpected;
    type Output<'a>
        = StepNodes
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_logical(capture, kit, Self::OPERATION)
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state
            .service
            .logical(&state.plan, &state.worker_rules, |_program, nodes| nodes)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let mut unique_nodes: BTreeSet<PlanNodeId> = BTreeSet::new();
        let mut mapped_steps = 0_usize;
        let bindings = step_nodes_map(&actual);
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
        matches_rows(checks, "logical-merged-nodes", &expected.rows, &found);
    }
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
    fn kit(kit: ryo_replay::RecordingKit) -> Self::Kit;
}

/// Observe the complete judgment with all its nested events.
pub(crate) struct FullJudgment;
impl JudgeTarget for FullJudgment {
    const OPERATION: OperationId = OperationId::new("plan.judge");
    const PRIMARY_ONLY: bool = false;
    type Kit = ryo_replay::RecordingKit;
    fn kit(kit: ryo_replay::RecordingKit) -> Self::Kit {
        kit
    }
}

/// Count the distinct dependencies of each emitted result.
pub(crate) struct ReachableSteps;
impl JudgeTarget for ReachableSteps {
    const OPERATION: OperationId = OperationId::new("plan.reachable-steps");
    const PRIMARY_ONLY: bool = true;
    type Kit = ryo_replay::ComponentKit;
    fn kit(kit: ryo_replay::RecordingKit) -> Self::Kit {
        kit.at_point("ryo_plan::lower::concepts::split::service::count_reachable_steps")
    }
}

/// Assemble the declarations, parameters and program of a standalone query.
pub(crate) struct QueryPack;
impl JudgeTarget for QueryPack {
    const OPERATION: OperationId = OperationId::new("plan.query-pack");
    const PRIMARY_ONLY: bool = true;
    type Kit = ryo_replay::ComponentKit;
    fn kit(kit: ryo_replay::RecordingKit) -> Self::Kit {
        kit.at_point("ryo_plan::lower::concepts::judge::service::build_judge_pack")
    }
}

/// Replay a typed query judgment over checked corpus queries.
pub(crate) struct JudgeReplay<I>(PhantomData<I>);

/// Prepared state for [`JudgeReplay`].
pub(crate) struct JudgeInput<I>
where
    I: Instruments,
{
    /// Lowering service bound to the active recording kit.
    service: LowerService<Environment<I>>,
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

impl<Owner: ?Sized> ryo_replay::Counterexample<Owner> for JudgeExpected {
    fn change(&mut self) -> Result<(), ReplayError> {
        crate::fixtures::change_heading(&mut self.rows)
    }
}

impl<T: JudgeTarget> ReplayCase<ryo_replay::RecordingKit> for JudgeReplay<T> {
    const OPERATION: OperationId = T::OPERATION;
    type Prepared = JudgeInput<T::Kit>;
    type Expected = JudgeExpected;
    type Output<'a>
        = Vec<Result<JudgedQuery, PlanError>>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let mut inputs = load_inputs(capture)?;
        let mut rows = expected_lines(capture, "JUDGE\t")?;
        if T::PRIMARY_ONLY {
            inputs.requests.truncate(1);
            inputs.rule_ids.truncate(1);
            rows.truncate(1);
        }
        let checked = check_queries(&inputs.requests)?;
        if u64::try_from(checked.len()).ok() != Some(capture.operation_count(Self::OPERATION)?) {
            return Err(ReplayError::new("judge query count differs from capture"));
        }
        Ok(Preparation {
            prepared: JudgeInput {
                service: service(T::kit(kit)),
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
        matches_rows(checks, "judge-steps-and-headings", &expected.rows, &found);
    }
}

/// Measure [`LowerService::lower`] per pack across `size` iterations.
pub(crate) fn lower(bencher: divan::Bencher<'_, '_>, size: u16) -> Result<(), ReplayError> {
    let inputs = default_inputs()?;
    let planner = service(Off);
    bencher.bench_local(|| {
        for _iteration in 0..size {
            let plan = planner.lower(LowerRequest {
                packs: black_box(std::slice::from_ref(&inputs.pack)),
                hosted: &[],
                declared: black_box(&inputs.declared),
                kinds: black_box(&inputs.kinds),
            });
            drop(black_box(plan));
        }
    });
    Ok(())
}

/// Measure [`LowerService::logical`] per merge across `size` iterations.
pub(crate) fn logical(bencher: divan::Bencher<'_, '_>, size: u16) -> Result<(), ReplayError> {
    let inputs = default_inputs()?;
    let planner = service(Off);
    let plan = planner.lower(LowerRequest {
        packs: std::slice::from_ref(&inputs.pack),
        hosted: &[],
        declared: &inputs.declared,
        kinds: &inputs.kinds,
    });
    let (worker_rules, _) = build_worker_rules(&plan);
    bencher.bench_local(|| {
        for _iteration in 0..size {
            let nodes = planner.logical(
                black_box(&plan),
                black_box(&worker_rules),
                |program, map| {
                    let _program = black_box(program);
                    map
                },
            );
            drop(black_box(nodes));
        }
    });
    Ok(())
}

/// Measure [`LowerService::judge`] across `size` checked queries.
pub(crate) fn judge(bencher: divan::Bencher<'_, '_>, size: u16) -> Result<(), ReplayError> {
    let inputs = default_inputs()?;
    let checked = check_queries(&inputs.requests)?;
    let planner = service(Off);
    bencher.bench_local(|| {
        for query in checked.iter().cycle().take(usize::from(size)) {
            let verdict = planner.judge(black_box(query), black_box(&inputs.kinds));
            drop(black_box(verdict));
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

impl<Owner: ?Sized> ryo_replay::Counterexample<Owner> for PrimaryExpected {
    fn change(&mut self) -> Result<(), ReplayError> {
        crate::fixtures::change_cut(
            self.rule
                .first_mut()
                .ok_or_else(|| ReplayError::new("no captured rule cut"))?,
        )
    }
}

/// Restore inputs and independent archive rows for the primary workload.
pub(crate) fn prepare_primary(
    capture: &Capture,
    kit: ryo_replay::ComponentKit,
) -> Result<Preparation<LowerInput<ryo_replay::ComponentKit>, PrimaryExpected>, ReplayError> {
    let mut inputs = load_inputs(capture)?;
    inputs.pack.rules.truncate(1);
    inputs.rule_ids.truncate(1);
    Ok(Preparation {
        expected: PrimaryExpected {
            rule: expected_lines(capture, "RULE\t0\t")?,
            partition: expected_lines(capture, "PARTITION\t0\t")?,
            rule_ids: inputs.rule_ids.clone(),
        },
        prepared: LowerInput {
            service: service(kit),
            inputs,
        },
    })
}

/// Check the primary workload outside the measured call.
pub(crate) fn verify_primary(expected: &PrimaryExpected, actual: &Plan, checks: &mut OracleChecks) {
    let partition = crate::builder::partition_rows(actual, &expected.rule_ids);
    let rules: Vec<_> = lower_rows(actual, &expected.rule_ids)
        .into_iter()
        .filter(|row| row.starts_with("RULE\t"))
        .collect();
    matches_rows(checks, "primary-rule", &expected.rule, &rules);
    matches_rows(checks, "primary-partition", &expected.partition, &partition);
}

/// Check every syntax kind in the primary rule against its linked vocabulary.
pub(crate) struct CheckKindsReplay;

impl ReplayCase<ryo_replay::RecordingKit> for CheckKindsReplay {
    const OPERATION: OperationId = OperationId::new("plan.check-kinds");
    type Prepared = LowerInput<ryo_replay::ComponentKit>;
    type Expected = PrimaryExpected;
    type Output<'a> = Plan;

    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_primary(capture, kit.at_point("plan.kind_check"))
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

/// Lower one scan through an unfiltered projection with renamed columns.
fn prepare_scan(
    capture: &Capture,
    path: &str,
    kit: ryo_replay::ComponentKit,
) -> Result<Preparation<LowerInput<ryo_replay::ComponentKit>, Vec<String>>, ReplayError> {
    Ok(Preparation {
        prepared: LowerInput {
            inputs: crate::suites::kind_check::control_inputs(capture, path)?,
            service: service(kit),
        },
        expected: expected_lines(capture, "SCAN\t")?,
    })
}

/// Unfold one-to-one projections before interning each batch of steps.
pub(crate) struct BaseProjectionsReplay;

impl ReplayCase<ryo_replay::RecordingKit> for BaseProjectionsReplay {
    const OPERATION: OperationId = OperationId::new("plan.unfold");
    type Prepared = LowerInput<ryo_replay::ComponentKit>;
    type Expected = Vec<String>;
    type Output<'a> = Plan;
    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_scan(
            capture,
            "controls/projection.ryoql",
            kit.at_point("ryo_plan::lower::concepts::unfold::service::unfold_base_projections"),
        )
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        LowerReplay::<ryo_replay::ComponentKit>::run(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let steps = match actual.rules.as_slice() {
            [rule] => rule.steps.as_slice(),
            _ => &[],
        };
        verify_scan("normalized-scan", "SCAN", expected, steps, checks);
    }
}

/// Intern literals and normalize select aliases for a batch of steps.
pub(crate) struct StepInternerReplay;

impl ReplayCase<ryo_replay::RecordingKit> for StepInternerReplay {
    const OPERATION: OperationId = OperationId::new("plan.intern");
    type Prepared = LowerInput<ryo_replay::ComponentKit>;
    type Expected = Vec<String>;
    type Output<'a> = Plan;
    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        Ok(Preparation {
            prepared: LowerInput {
                inputs: crate::suites::kind_check::control_pack(
                    capture,
                    &["controls/projection.ryoql", "controls/direct.ryoql"],
                )?,
                service: service(
                    kit.at_point("ryo_plan::lower::concepts::intern::service::intern_steps"),
                ),
            },
            expected: expected_lines(capture, "SHARED\t")?,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        LowerReplay::<ryo_replay::ComponentKit>::run(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        crate::builder::verify_shared(expected, &actual, checks);
    }
}

/// The unique native id makes the helper projection safe to remove.
pub(crate) struct BaseKeysReplay;

impl ReplayCase<ryo_replay::RecordingKit> for BaseKeysReplay {
    const OPERATION: OperationId = OperationId::new("plan.base-keys");
    type Prepared = LowerInput<ryo_replay::ComponentKit>;
    type Expected = Vec<String>;
    type Output<'a> = Plan;
    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        Ok(Preparation {
            prepared: LowerInput {
                inputs: crate::suites::kind_check::control_inputs(
                    capture,
                    "controls/native-key.ryoql",
                )?,
                service: service(
                    kit.at_point("ryo_plan::lower::concepts::bases::service::collect_unique_keys"),
                ),
            },
            expected: expected_lines(capture, "KEY-SCAN\t")?,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        LowerReplay::<ryo_replay::ComponentKit>::run(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let steps = match actual.rules.as_slice() {
            [rule] => rule.steps.get(..2).unwrap_or_default(),
            _ => &[],
        };
        verify_scan("normalized-scan", "KEY-SCAN", expected, steps, checks);
    }
}

/// Capture a lowered pack outside the selected logical operation.
fn prepare_logical<I>(
    capture: &Capture,
    kit: I,
    operation: OperationId,
) -> Result<Preparation<LogicalInput<I>, LogicalExpected>, ReplayError>
where
    I: Instruments,
{
    let inputs = load_inputs(capture)?;
    if capture.operation_count(operation)? != 1_u64 {
        return Err(ReplayError::new("expected one logical merge operation"));
    }
    let prep = service(Off);
    let plan = prep.lower(LowerRequest {
        packs: std::slice::from_ref(&inputs.pack),
        hosted: &[],
        declared: &inputs.declared,
        kinds: &inputs.kinds,
    });
    let (worker_rules, step_counts) = build_worker_rules(&plan);
    let rows = expected_lines(capture, "LOGICAL\t")?;
    Ok(Preparation {
        prepared: LogicalInput {
            service: service(kit),
            plan,
            worker_rules,
        },
        expected: LogicalExpected { rows, step_counts },
    })
}

/// Price the worker graph merge before assembling the borrowed logical program.
pub(crate) struct WorkerMergeReplay;

impl ReplayCase<ryo_replay::RecordingKit> for WorkerMergeReplay {
    const OPERATION: OperationId = OperationId::new("plan.worker-merge");
    type Prepared = LogicalInput<ryo_replay::ComponentKit>;
    type Expected = LogicalExpected;
    type Output<'a> = StepNodes;
    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_logical(
            capture,
            kit.at_point("ryo_plan::lower::concepts::merge::service::build_logical_plan"),
            Self::OPERATION,
        )
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        LogicalReplay::<ryo_replay::ComponentKit>::run(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        LogicalReplay::<ryo_replay::ComponentKit>::verify(expected, actual, checks);
    }
}

/// Merge a direct scan with a pair of narrower and aliased scans.
pub(crate) struct WidenReplay;

impl ReplayCase<ryo_replay::RecordingKit> for WidenReplay {
    const OPERATION: OperationId = OperationId::new("plan.widen");
    type Prepared = LogicalInput<ryo_replay::ComponentKit>;
    type Expected = Vec<String>;
    type Output<'a> = ryo_operators::prepare::types::OwnedLogicalProgram;
    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let inputs = crate::suites::kind_check::control_pack(
            capture,
            &["controls/direct.ryoql", "controls/widen.ryoql"],
        )?;
        let plan = service(Off).lower(LowerRequest {
            packs: std::slice::from_ref(&inputs.pack),
            hosted: &[],
            declared: &inputs.declared,
            kinds: &inputs.kinds,
        });
        let (worker_rules, _counts) = build_worker_rules(&plan);
        if worker_rules.len() != 2 {
            return Err(ReplayError::new("widening requires both captured scans"));
        }
        Ok(Preparation {
            prepared: LogicalInput {
                service: service(
                    kit.at_point("ryo_plan::lower::concepts::cse::service::build_widen_plan"),
                ),
                plan,
                worker_rules,
            },
            expected: expected_lines(capture, "WIDENED\t")?,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state
            .service
            .logical(&state.plan, &state.worker_rules, |program, _nodes| {
                ryo_operators::prepare::service::capture_logical(program)
            })
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        crate::builder::verify_widening(expected, &actual, checks);
    }
}

/// Normalize one explicitly aliased scan of the captured syntax kind.
pub(crate) struct NormalizeSelectReplay;

impl ReplayCase<ryo_replay::RecordingKit> for NormalizeSelectReplay {
    const OPERATION: OperationId = OperationId::new("plan.normalize-select");
    type Prepared = (LowerInput<ryo_replay::ComponentKit>, Steps);
    // Challenge the normalized answer. The pre-pass graph is supporting evidence.
    type Expected = (Vec<String>, Vec<String>);
    type Output<'a> = (Plan, &'a Steps);
    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        use ryo_plan::passes::interface::Passes as _;
        let inputs = crate::suites::kind_check::control_inputs(capture, "controls/direct.ryoql")?;
        let mut before = crate::suites::passes::capture_steps(&inputs)?.pack;
        ryo_plan::passes::service::PassesService::new(Off).mark(&mut before);
        Ok(Preparation {
            prepared: (
                LowerInput {
                    inputs,
                    service: service(kit.at_point(
                        "ryo_plan::lower::concepts::canonical::service::normalize_select",
                    )),
                },
                before,
            ),
            expected: (
                expected_lines(capture, "DIRECT-OUTPUT\t")?,
                expected_lines(capture, "DIRECT-INPUT\t")?,
            ),
        })
    }
    fn run((input, before): &mut Self::Prepared) -> Self::Output<'_> {
        (LowerReplay::<ryo_replay::ComponentKit>::run(input), before)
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
        verify_scan("written-scan", "DIRECT-INPUT", input, calls(before), checks);
        verify_scan("normalized-scan", "DIRECT-OUTPUT", output, steps, checks);
    }
}
