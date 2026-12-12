//! Replay file/cross-file cut analysis directly over real captured rule steps.

use crate::suites::expansion::{format_cut, format_slice};
use crate::suites::kind_check::{
    CorpusInputs, default_inputs, expected_lines, load_inputs, matches_rows,
};
use crate::suites::passes::capture_steps;
use instrumentation::{Instruments, Off};
use ryo_operators::{CompareService, OperatorCatalogService, RuleOrdinal, StepScope};
use ryo_plan::expansion::types::Steps;
use ryo_plan::lower::service::LowerEnv;
use ryo_plan::partition::interface::Partition;
use ryo_plan::partition::service::PartitionService;
use ryo_plan::partition::types::PartitionedRule;
use ryo_plan::passes::service::PassesService;
use ryo_plan::{Lower as _, LowerParts, LowerRequest, LowerService, Plan};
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
    type Expand = ryo_plan::ExpansionService<CatalogService, OperatorCatalogService<Off>, Off>;
    type KindCheck = ryo_plan::KindCheckService<CatalogService, CompareService<Off>, Off>;
    type Typing = ryo_plan::TypingService<CatalogService, DescriptionService, TermsService, Off>;
    type Passes = PassesService<Off>;
    type Partition = ReplayPartition;
    type Instruments = Off;
}

/// Unpack typed [`RuleCut`], [`RuleSlice`], and scopes from precomputed [`PartitionedRule`] values.
fn unpack_partitions(inputs: &CorpusInputs, results: Vec<PartitionedRule>) -> Plan {
    let runner = LowerService::<UnpackEnv>::new(LowerParts {
        catalog: CatalogService,
        operators: OperatorCatalogService::new(Off),
        expand: ryo_plan::ExpansionService::new(
            CatalogService,
            OperatorCatalogService::new(Off),
            Off,
        ),
        kind_check: ryo_plan::KindCheckService::new(CatalogService, CompareService::new(Off), Off),
        typing: ryo_plan::TypingService::new(CatalogService, DescriptionService, TermsService, Off),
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
    /// Marked per-rule steps captured during preparation.
    rule_steps: Vec<(RuleOrdinal, Steps)>,
}

/// Expected oracle lines and unpacking inputs for [`PartitionReplay`].
pub(crate) struct PartitionExpected {
    /// Expected `PARTITION` lines.
    rows: Vec<String>,
    /// Restored corpus inputs used outside timing to unpack typed cut fields.
    inputs: CorpusInputs,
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
    let captured = capture_steps(&inputs)?;
    if u64::try_from(captured.rules.len()).ok() != Some(capture.operation_count(operation)?) {
        return Err(ReplayError::new(
            "partition rule count differs from capture",
        ));
    }
    let rule_steps = captured
        .rules
        .into_iter()
        .map(|(ordinal, _, steps)| (ordinal, steps))
        .collect();
    let rows = expected_lines(capture, "PARTITION\t")?;
    Ok(Preparation {
        prepared: PartitionInput {
            partition: PartitionService::new(kit),
            rule_steps,
        },
        expected: PartitionExpected { rows, inputs },
    })
}

/// Execute [`PartitionService::cut`] across all captured rules.
fn run_partition<I>(state: &mut PartitionInput<I>) -> Vec<PartitionedRule>
where
    I: Instruments,
{
    state
        .rule_steps
        .iter()
        .map(|(ordinal, steps)| state.partition.cut(steps, *ordinal))
        .collect()
}

/// Verify unpacked partition cuts, slices, and scopes against captured `PARTITION` oracle rows.
fn verify_partition(
    check_name: &str,
    expected: &PartitionExpected,
    actual: Vec<PartitionedRule>,
    checks: &mut OracleChecks,
) {
    let unpacked = unpack_partitions(&expected.inputs, actual);
    let found = partition_rows(&unpacked, &expected.inputs.rule_ids);
    matches_rows(checks, check_name, &expected.rows, &found);
}

/// Format the admitted rule's cut, slicing decision and observed step scopes.
pub(crate) fn partition_rows(plan: &Plan, rule_ids: &[String]) -> Vec<String> {
    let mut found = Vec::with_capacity(plan.rules.len());
    for rule in &plan.rules {
        let ordinal = u32::from(rule.rule);
        let index = usize::try_from(ordinal).unwrap_or(usize::MAX);
        let name = rule_ids.get(index).map_or("unknown", String::as_str);
        let mut per_file = 0_usize;
        let mut cross_file = 0_usize;
        for scope in &rule.scopes {
            match scope {
                StepScope::PerFile => per_file += 1_usize,
                StepScope::CrossFile => cross_file += 1_usize,
            }
        }
        found.push(format!(
            "PARTITION\t{ordinal}\t{name}\tcut={}\tslice={}\tscopes={per_file}:{cross_file}",
            format_cut(&rule.cut),
            format_slice(&rule.slice),
        ));
    }
    found
}

impl<I> ReplayCase<I> for PartitionReplay<I>
where
    I: Instruments,
{
    const OPERATION: OperationId = OperationId::new("plan.partition");
    type Prepared = PartitionInput<I>;
    type Expected = PartitionExpected;
    type Output<'a>
        = Vec<PartitionedRule>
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
pub(crate) fn partition_cut(
    bencher: divan::Bencher<'_, '_>,
    size: u16,
) -> Result<(), Box<dyn std::error::Error>> {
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
