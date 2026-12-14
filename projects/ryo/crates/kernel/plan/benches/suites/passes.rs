//! Replay marking passes directly over real captured expanded steps.

use crate::builder::matches_rows;
use crate::suites::kind_check::{CorpusInputs, default_inputs, expected_lines, load_inputs};
use instrumentation::{Instruments, Off};
use ryo_operators::{
    CompareService, CountMark, ExistsMark, OperatorCall, OperatorCatalogService, ProbeMark,
    RuleOrdinal,
};
use ryo_plan::expansion::service::calls;
use ryo_plan::expansion::types::Steps;
use ryo_plan::lower::service::LowerEnv;
use ryo_plan::partition::interface::Partition;
use ryo_plan::partition::service::PartitionService;
use ryo_plan::partition::types::PartitionedRule;
use ryo_plan::passes::interface::Passes;
use ryo_plan::passes::service::PassesService;
use ryo_plan::{LowerParts, lower::interface::Lower as _, lower::types::LowerRequest};
use ryo_relations::{CatalogService, DescriptionService, TermsService};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use std::hint::black_box;
use std::marker::PhantomData;
use std::sync::{Arc, Mutex};

/// Real intermediate [`Steps`] captured outside timing for direct pass and partition replay.
pub(crate) struct CapturedSteps {
    /// Unmarked pack steps handed to [`Passes::mark`].
    pub pack: Steps,
    /// Marked per-rule steps handed to [`Partition::cut`] with rule ordinal and name.
    pub rules: Vec<(RuleOrdinal, String, Steps)>,
}

/// Capturing [`Passes`] adapter recording unmarked pack steps before running passes.
struct CapturePasses {
    /// Captured unmarked pack steps.
    saved: Arc<Mutex<Option<Steps>>>,
    /// Real marking service executed after cloning.
    inner: PassesService<Off>,
}

impl Passes for CapturePasses {
    fn mark(&self, steps: &mut Steps) {
        let mut guard = self
            .saved
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *guard = Some(steps.clone());
        drop(guard);
        self.inner.mark(steps);
    }
}

/// Capturing [`Partition`] adapter recording each marked rule's steps before cutting.
struct CapturePartition {
    /// Captured `(RuleOrdinal, Steps)` entries in cut order.
    saved: Arc<Mutex<Vec<(RuleOrdinal, Steps)>>>,
    /// Real partition service executed after cloning.
    inner: PartitionService<Off>,
}

impl Partition for CapturePartition {
    fn cut(&self, steps: &Steps, rule: RuleOrdinal) -> PartitionedRule {
        let mut guard = self
            .saved
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.push((rule, steps.clone()));
        drop(guard);
        self.inner.cut(steps, rule)
    }
}

/// Environment capturing real intermediate [`Steps`] without recording instrumentation.
struct CaptureEnv {
    /// Source of relation descriptions.
    catalog: CatalogService,
    /// Operators available for logical merging.
    operators: OperatorCatalogService<Off>,
    /// Recorder for merge and normalization.
    instruments: Off,
}

impl LowerEnv for CaptureEnv {
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<Off>;
    type Expand = <crate::fixtures::Environment<Off> as LowerEnv>::Expand;
    type KindCheck = ryo_plan::KindCheckService<CatalogService, CompareService<Off>, Off>;
    type Typing = <crate::fixtures::Environment<Off> as LowerEnv>::Typing;
    type Passes = CapturePasses;
    type Partition = CapturePartition;
    type Instruments = Off;

    fn merge(&self) -> impl ryo_plan::lower::interface::MergeServicePort {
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

/// Capture the real unmarked pack [`Steps`] and marked per-rule [`Steps`] outside timing.
pub(crate) fn capture_steps(inputs: &CorpusInputs) -> Result<CapturedSteps, ReplayError> {
    let saved_pack = Arc::new(Mutex::new(None));
    let saved_rules = Arc::new(Mutex::new(Vec::new()));
    let runner = ryo_plan::factory::new(LowerParts {
        sessions: CaptureEnv {
            catalog: CatalogService,
            operators: OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
            instruments: Off,
        },
        expand: crate::fixtures::build_expansion(
            CatalogService,
            OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
            Off,
        ),
        kind_check: ryo_plan::KindCheckService::new(
            CatalogService,
            CompareService::new(ryo_operators::FunctionItems::all(), Off),
            Off,
        ),
        typing: ryo_plan::factory::new((
            CatalogService,
            DescriptionService,
            TermsService,
            ryo_plan::factory::QuerySessions(Off),
        ))
        .typing(),
        passes: CapturePasses {
            saved: Arc::clone(&saved_pack),
            inner: PassesService::new(Off),
        },
        partition: CapturePartition {
            saved: Arc::clone(&saved_rules),
            inner: PartitionService::new(Off),
        },
        instruments: Off,
    })
    .lower();
    let plan = runner.lower(LowerRequest {
        packs: std::slice::from_ref(&inputs.pack),
        hosted: &[],
        declared: &inputs.declared,
        kinds: &inputs.kinds,
    });
    if !plan.unplanned.is_empty() {
        return Err(ReplayError::new(format!(
            "corpus pack had {} unplanned rules during setup",
            plan.unplanned.len()
        )));
    }
    let pack = saved_pack
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take()
        .ok_or_else(|| ReplayError::new("failed to capture pack steps"))?;
    let raw_rules = std::mem::take(
        &mut *saved_rules
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    );
    let mut rules = Vec::with_capacity(raw_rules.len());
    for (ordinal, steps) in raw_rules {
        let index = usize::try_from(u32::from(ordinal))
            .map_err(|error| ReplayError::new(error.to_string()))?;
        let name = inputs
            .rule_ids
            .get(index)
            .cloned()
            .ok_or_else(|| ReplayError::new("missing rule identifier for captured ordinal"))?;
        rules.push((ordinal, name, steps));
    }
    Ok(CapturedSteps { pack, rules })
}

/// Replay case measuring [`PassesService::mark`] over unmarked pack steps.
pub(crate) struct PassesReplay<I>(PhantomData<I>);

/// Prepared state for [`PassesReplay`] and pass sub-concept replays.
pub(crate) struct PassesInput<I>
where
    I: Instruments,
{
    /// Marking passes service bound to the active recording kit.
    passes: PassesService<I>,
    /// Unmarked expanded pack steps captured during preparation.
    steps: Steps,
}

/// Prepare unmarked captured steps for a passes replay operation.
fn prepare_passes<I>(
    capture: &Capture,
    kit: I,
    operation: OperationId,
) -> Result<Preparation<PassesInput<I>, Vec<String>>, ReplayError>
where
    I: Instruments,
{
    let inputs = load_inputs(capture)?;
    if capture.operation_count(operation)? != 1_u64 {
        return Err(ReplayError::new("expected one passes mark operation"));
    }
    let captured = capture_steps(&inputs)?;
    let expected = expected_lines(capture, "PASSES\t")?;
    Ok(Preparation {
        prepared: PassesInput {
            passes: PassesService::new(kit),
            steps: captured.pack,
        },
        expected,
    })
}

/// Run [`PassesService::mark`] over the prepared steps.
fn run_passes<I>(state: &mut PassesInput<I>) -> &Steps
where
    I: Instruments,
{
    state.passes.mark(&mut state.steps);
    &state.steps
}

/// Verify pass marks summary against the captured `PASSES` oracle row.
fn verify_passes(check_name: &str, expected: &[String], actual: &Steps, checks: &mut OracleChecks) {
    let step_calls = calls(actual);
    let mut selects = 0_usize;
    let mut probed = 0_usize;
    let mut filtered = 0_usize;
    let mut counted = 0_usize;
    let mut exists = 0_usize;
    for call in step_calls {
        match call {
            OperatorCall::Select(select) => {
                selects += 1;
                match select.probe {
                    ProbeMark::Probed(_) => probed += 1_usize,
                    ProbeMark::Filtered(_) => filtered += 1_usize,
                    ProbeMark::Unmarked => {}
                }
                if select.count == CountMark::Counted {
                    counted += 1_usize;
                }
            }
            OperatorCall::Axis(axis) => {
                if axis.exists == ExistsMark::Marked {
                    exists += 1_usize;
                }
            }
            OperatorCall::Base(_)
            | OperatorCall::Union(_)
            | OperatorCall::Antijoin(_)
            | OperatorCall::AsOf(_)
            | OperatorCall::OrderedMatch(_)
            | OperatorCall::Closure(_)
            | OperatorCall::Follow(_)
            | OperatorCall::Cycles(_)
            | OperatorCall::OrderedDfs(_)
            | OperatorCall::Worklist(_)
            | OperatorCall::GroupCount(_)
            | OperatorCall::GroupDigest(_)
            | OperatorCall::GroupMin(_)
            | OperatorCall::GroupMax(_)
            | OperatorCall::GroupOrdinal(_)
            | OperatorCall::Order(_)
            | OperatorCall::Project(_)
            | OperatorCall::Extend(_)
            | OperatorCall::Difference(_)
            | OperatorCall::Intersection(_)
            | OperatorCall::Rank(_)
            | OperatorCall::Words(_)
            | OperatorCall::SpanBounds(_)
            | OperatorCall::SpanBetween(_)
            | OperatorCall::Replace(_)
            | OperatorCall::SourceMatches(_)
            | OperatorCall::FitsRendered(_)
            | OperatorCall::RenderSyntax(_)
            | OperatorCall::Prefixes(_)
            | OperatorCall::SubtreeClass(_)
            | OperatorCall::Capture(_)
            | OperatorCall::Rows(_) => {}
        }
    }
    let found = vec![format!(
        "PASSES\tsteps={}\tprobed={probed}\tfiltered={filtered}\tcounted={counted}\texists={exists}\tselects={selects}",
        step_calls.len(),
    )];
    matches_rows(checks, check_name, expected, &found);
}

impl<I> ReplayCase<I> for PassesReplay<I>
where
    I: Instruments,
{
    const OPERATION: OperationId = OperationId::new("plan.passes");
    type Prepared = PassesInput<I>;
    type Expected = Vec<String>;
    type Output<'a>
        = &'a Steps
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_passes(capture, kit, Self::OPERATION)
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        run_passes(state)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verify_passes("passes-marks-summary", expected, actual, checks);
    }
}

/// Measure [`PassesService::mark`] on freshly cloned unmarked steps across `size` iterations.
pub(crate) fn passes_mark(bencher: divan::Bencher<'_, '_>, size: u16) -> Result<(), ReplayError> {
    let inputs = default_inputs()?;
    let captured = capture_steps(&inputs)?;
    let passes = PassesService::new(Off);
    bencher
        .with_inputs(|| vec![captured.pack.clone(); usize::from(size)])
        .bench_local_values(|mut batch| {
            for steps in &mut batch {
                passes.mark(black_box(steps));
            }
            drop(black_box(batch));
        });
    Ok(())
}

/// Archived mark counts and probe sides derived from the unmarked graph.
#[derive(Eq, PartialEq)]
pub(crate) struct ProbeExpected {
    /// Captured pass counters.
    summary: Vec<String>,
    /// Independent probe side for each eligible step.
    probes: Vec<String>,
}

impl<Owner: ?Sized> ryo_replay::Counterexample<Owner> for ProbeExpected {
    fn change(&mut self) -> Result<(), ReplayError> {
        let probe = self
            .probes
            .first_mut()
            .ok_or_else(|| ReplayError::new("no probe side"))?;
        let (step, side) = probe
            .split_once(':')
            .ok_or_else(|| ReplayError::new("missing probe side"))?;
        let opposite = match side {
            "0" => "1",
            "1" => "0",
            _ => return Err(ReplayError::new("invalid probe side")),
        };
        *probe = format!("{step}:{opposite}");
        Ok(())
    }
}

/// Price only the semijoin analysis within the production pass sequence.
pub(crate) struct SemijoinsReplay;

impl ReplayCase<ryo_replay::RecordingKit> for SemijoinsReplay {
    const OPERATION: OperationId = OperationId::new("plan.passes.semijoins");
    type Prepared = PassesInput<ryo_replay::ComponentKit>;
    type Expected = ProbeExpected;
    type Output<'a> = &'a Steps;

    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_semijoins(
            capture,
            kit.at_point("plan.passes.semijoins"),
            Self::OPERATION,
        )
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        run_passes(state)
    }

    fn verify<'a>(
        ProbeExpected { summary, probes }: &Self::Expected,
        actual: Self::Output<'a>,
        checks: &mut OracleChecks,
    ) where
        Self::Prepared: 'a,
    {
        verify_passes("archived-mark-counts", summary, actual, checks);
        let found = calls(actual)
            .iter()
            .enumerate()
            .filter_map(|(index, call)| {
                let OperatorCall::Select(select) = call else {
                    return None;
                };
                let ProbeMark::Probed(side) = select.probe else {
                    return None;
                };
                Some(format!("{index}:{}", usize::from(side)))
            })
            .collect::<Vec<_>>();
        matches_rows(checks, "semijoin-probe-sides", probes, &found);
    }
}

/// These packs have two ordering barriers for probes. Work backwards from the
/// ordering inputs through their row-preserving paths in the unmarked DAG.
fn ordering_inputs(steps: &Steps) -> std::collections::BTreeSet<usize> {
    use ryo_plan::expansion::service::readers;
    let mut observed = std::collections::BTreeSet::new();
    let graph = calls(steps);
    for index in (0..graph.len()).rev() {
        let step = index.into();
        let feeds_order = readers(steps, step).iter().any(|reader| {
            let target = usize::from(*reader);
            let Some(consumer) = graph.get(target) else {
                return false;
            };
            matches!(
                consumer,
                OperatorCall::GroupMax(_)
                    | OperatorCall::GroupMin(_)
                    | OperatorCall::OrderedMatch(_)
            ) || (observed.contains(&target)
                && (matches!(
                    consumer,
                    OperatorCall::Select(_)
                        | OperatorCall::SpanBetween(_)
                        | OperatorCall::SourceMatches(_)
                ) || matches!(consumer, OperatorCall::Antijoin(join) if join.left == step)))
        });
        if feeds_order {
            let _added = observed.insert(index);
        }
    }
    observed
}

/// Outside the ordering inputs, the other source of a two-way column join
/// supplies existence only. Derive its ordinal before any passes run.
fn projected_probes(steps: &Steps) -> Vec<String> {
    use ryo_operators::operator_catalog::service::items;
    use ryo_operators::{PlanExpression, RowCondition, SelectedColumns};
    let observed = ordering_inputs(steps);
    calls(steps)
        .iter()
        .enumerate()
        .filter_map(|(index, call)| {
            let OperatorCall::Select(select) = call else {
                return None;
            };
            let [left, right] = select.sources.as_slice() else {
                return None;
            };
            let SelectedColumns::Items(columns) = &select.columns else {
                return None;
            };
            let RowCondition::Tested(_) = &select.condition else {
                return None;
            };
            let columns = items(columns);
            let mut aliases = columns.iter().filter_map(|item| {
                if let PlanExpression::Column(column) = &item.value {
                    Some(&column.alias)
                } else {
                    None
                }
            });
            if observed.contains(&index) {
                return None;
            }
            let first = aliases.next()?;
            if !aliases.all(|other| other == first) {
                return None;
            }
            let probe: usize = if first == &left.alias {
                1
            } else if first == &right.alias {
                0
            } else {
                return None;
            };
            Some(format!("{index}:{probe}"))
        })
        .collect()
}

/// Determine expected probe sides from unmarked steps before executing the pass.
fn prepare_semijoins(
    capture: &Capture,
    kit: ryo_replay::ComponentKit,
    operation: OperationId,
) -> Result<Preparation<PassesInput<ryo_replay::ComponentKit>, ProbeExpected>, ReplayError> {
    let Preparation { prepared, expected } = prepare_passes(capture, kit, operation)?;
    let probes = projected_probes(&prepared.steps);
    Ok(Preparation {
        prepared,
        expected: ProbeExpected {
            summary: expected,
            probes,
        },
    })
}

/// Measure candidate analysis before semijoin rewrites begin.
pub(crate) struct ProbeAnalysisReplay;
impl ReplayCase<ryo_replay::RecordingKit> for ProbeAnalysisReplay {
    const OPERATION: OperationId = OperationId::new("plan.passes.probe-analysis");
    type Prepared = PassesInput<ryo_replay::ComponentKit>;
    type Expected = ProbeExpected;
    type Output<'a> = &'a Steps;
    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_semijoins(
            capture,
            kit.at_point("ryo_plan::passes::concepts::reachability::service::find_probes"),
            Self::OPERATION,
        )
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        run_passes(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        SemijoinsReplay::verify(expected, actual, checks);
    }
}

/// Restore an unmarked graph from a captured control query.
fn control_passes(
    capture: &Capture,
    path: &str,
    prefix: &str,
    kit: ryo_replay::ComponentKit,
) -> Result<Preparation<PassesInput<ryo_replay::ComponentKit>, Vec<String>>, ReplayError> {
    let inputs = crate::suites::kind_check::control_inputs(capture, path)?;
    let captured = capture_steps(&inputs)?;
    Ok(Preparation {
        prepared: PassesInput {
            passes: PassesService::new(kit),
            steps: captured.pack,
        },
        expected: expected_lines(capture, prefix)?,
    })
}

/// Discarded ancestor identities permit existence tests. Returned descendants require all rows.
pub(crate) struct AxisExistsReplay;
impl ReplayCase<ryo_replay::RecordingKit> for AxisExistsReplay {
    const OPERATION: OperationId = OperationId::new("plan.passes.axis-exists");
    type Prepared = PassesInput<ryo_replay::ComponentKit>;
    type Expected = Vec<String>;
    type Output<'a> = &'a Steps;
    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        control_passes(
            capture,
            "controls/axes.ryoql",
            "AXIS\t",
            kit.at_point("ryo_plan::passes::concepts::axis_marks::service::mark_axes"),
        )
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        run_passes(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let mut found = Vec::new();
        for call in calls(actual) {
            if let OperatorCall::Axis(axis) = call {
                found.push(format!(
                    "AXIS\tdirection={:?}\texists={:?}",
                    axis.direction, axis.exists
                ));
            }
        }
        matches_rows(checks, "related-column-use", expected, &found);
    }
}

/// Check both sides of the translated equality and the scalar predicate on the right source.
pub(crate) struct FilterExpressionsReplay;
impl ReplayCase<ryo_replay::RecordingKit> for FilterExpressionsReplay {
    const OPERATION: OperationId = OperationId::new("plan.passes.filter-expressions");
    type Prepared = PassesInput<ryo_replay::ComponentKit>;
    type Expected = Vec<String>;
    type Output<'a> = &'a Steps;
    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        control_passes(
            capture,
            "controls/filters.ryoql",
            "JOIN-FILTER\t",
            kit.at_point("ryo_plan::passes::concepts::expressions::service::mark_pushdowns"),
        )
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        run_passes(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        use ryo_operators::{Comparator, PlanConstant, PlanExpression, SourceAlias};
        let mut found = Vec::new();
        for call in calls(actual) {
            let OperatorCall::Select(join) = call else {
                continue;
            };
            let ProbeMark::Filtered(filter) = &join.probe else {
                continue;
            };
            let row = if let PlanExpression::And(pair) = filter.as_ref()
                && let (PlanExpression::Compare(key), PlanExpression::Compare(test)) =
                    (pair.left.as_ref(), pair.right.as_ref())
                && key.comparator == Comparator::Equal
                && test.comparator == Comparator::Equal
                && let (PlanExpression::Column(lhs), PlanExpression::Column(rhs)) =
                    (key.left.as_ref(), key.right.as_ref())
                && let (
                    PlanExpression::Column(column),
                    PlanExpression::Literal(PlanConstant::Text(kind)),
                ) = (test.left.as_ref(), test.right.as_ref())
                && let [left, right] = join.sources.as_slice()
                && lhs.alias == left.alias
                && rhs.alias == right.alias
                && column.alias == right.alias
                && let (SourceAlias::Written(left_alias), SourceAlias::Written(right_alias)) =
                    (&left.alias, &right.alias)
            {
                format!(
                    "JOIN-FILTER\tkey={}.{}={}.{}\ttest={}.{}={}",
                    left_alias.as_ref(),
                    lhs.column.as_ref(),
                    right_alias.as_ref(),
                    rhs.column.as_ref(),
                    right_alias.as_ref(),
                    column.column.as_ref(),
                    kind.as_ref()
                )
            } else {
                String::from("unexpected filtered predicate")
            };
            found.push(row);
        }
        matches_rows(checks, "translated-filter", expected, &found);
    }
}
