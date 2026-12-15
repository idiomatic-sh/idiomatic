//! Replay typed query checks (accepted corpus queries and a type-mismatch refusal) via `judge`.

use crate::builder::matches_rows;
use crate::suites::kind_check::{PrepSyntaxEnv, expected_lines, load_inputs};
use instrumentation::{Instruments, Off};
use ryo_operators::OperatorCatalogService;
use ryo_plan::typing::interface::TypingServicePort;
use ryo_plan::typing::types::{LocatedFault, TypedQuery};
use ryo_plan::{
    lower::errors::PlanError, lower::interface::LowerServicePort, lower::types::JudgedQuery,
};
use ryo_relations::{CatalogService, description::types::KindVocabularies};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_ryoql::ryo_ql_syntax::service::{query_module_catalog_try_new, with_modules};
use ryo_ryoql::{
    Check as _, CheckEnv, CheckService, CheckedQuery, QueryRequest, RyoQlSyntaxService,
};
use std::marker::PhantomData;

/// Query with a deliberate type mismatch (`kind` compared to a number) used to verify refusal.
const TYPE_MISMATCH_QUERY: &str = "let hits = select id, file, span from \"syntax-tree\" where kind = 1;\nemit hits subject \"file\" key(\"span\");";

/// Check environment with zero-cost instrumentation for fixture preparation.
struct PrepCheckEnv;

impl CheckEnv for PrepCheckEnv {
    type Syntax = RyoQlSyntaxService<PrepSyntaxEnv>;
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<Off>;
    type Instruments = Off;
    type Conditions = ryo_ryoql::ConditionSitesService<Self::Instruments>;
    type ObservationInputs = ryo_ryoql::ObservationInputsService<Self::Instruments>;
    type Validation =
        ryo_ryoql::ValidationService<Self::Catalog, Self::Operators, Self::Instruments>;
}

/// Front-check a single request outside the timed measurement region.
pub(crate) fn check_one(request: QueryRequest) -> Result<CheckedQuery, ReplayError> {
    let checker = CheckService::<PrepCheckEnv>::new(
        RyoQlSyntaxService::new(super::kind_check::grammar(), Off),
        CatalogService,
        OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
        ryo_ryoql::ConditionSitesService::new(Off),
        ryo_ryoql::ObservationInputsService::new(Off),
        ryo_ryoql::ValidationService::new(
            CatalogService,
            OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
            Off,
        ),
        Off,
    );
    checker
        .check(request)
        .map_err(|error| ReplayError::new(error.to_string()))
}

/// Front-check every root request outside the timed measurement region.
pub(crate) fn check_queries(requests: &[QueryRequest]) -> Result<Vec<CheckedQuery>, ReplayError> {
    requests.iter().cloned().map(check_one).collect()
}

/// Restore the corpus queries followed by the recorded type-mismatch control.
fn typing_queries(requests: &[QueryRequest]) -> Result<Vec<CheckedQuery>, ReplayError> {
    let mut checked = check_queries(requests)?;
    let empty_modules =
        query_module_catalog_try_new([]).map_err(|error| ReplayError::new(error.to_string()))?;
    let bad_request = QueryRequest {
        text: with_modules(
            "typing-control".into(),
            TYPE_MISMATCH_QUERY.into(),
            &empty_modules,
        )
        .map_err(|error| ReplayError::new(error.to_string()))?,
        named: Vec::new(),
        hosted: Vec::new(),
        observations: Vec::new(),
    };
    let bad_checked = check_one(bad_request)?;
    checked.push(bad_checked);
    Ok(checked)
}

/// Replay case verifying accepted and refused typed judgments through [`LowerServicePort::judge`].
pub(crate) struct TypingReplay<I>(PhantomData<I>);

/// Prepared state for [`TypingReplay`].
pub(crate) struct TypingInput<L> {
    /// Lowering service bound to the active recording kit.
    service: L,
    /// Corpus queries followed by one type-mismatch control query.
    checked: Vec<CheckedQuery>,
    /// Corpus syntax kind vocabulary.
    kinds: KindVocabularies,
}

impl<I, L: LowerServicePort + 'static> ReplayCase<I, L> for TypingReplay<I>
where
    I: Instruments,
{
    const OPERATION: OperationId = OperationId::new("plan.typing");
    type Prepared = TypingInput<L>;
    type Expected = Vec<String>;
    type Output<'a>
        = Vec<Result<JudgedQuery, PlanError>>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: L,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let inputs = load_inputs(capture)?;
        let checked = typing_queries(&inputs.requests)?;
        if u64::try_from(checked.len()).ok()
            != Some(capture.operation_count(<Self as ReplayCase<I, L>>::OPERATION)?)
        {
            return Err(ReplayError::new("typing query count differs from capture"));
        }
        let expected = expected_lines(capture, "TYPING\t")?;
        Ok(Preparation {
            prepared: TypingInput {
                service: kit,
                checked,
                kinds: inputs.kinds,
            },
            expected,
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
        let accepted = actual.iter().filter(|verdict| verdict.is_ok()).count();
        let refused = actual
            .iter()
            .filter(|verdict| matches!(verdict, Err(PlanError::Refused(_))))
            .count();
        let found = vec![format!("TYPING\taccepted={accepted}\trefused={refused}")];
        matches_rows(checks, "typing-accepted-and-refused", expected, &found);
    }
}

/// Directly check typed constraints without lowering or judging a plan.
pub(crate) struct CheckTypingReplay;

impl<I: Instruments, L: TypingServicePort + 'static> ReplayCase<I, L> for CheckTypingReplay {
    const OPERATION: OperationId = OperationId::new("plan.typing.check");
    type Prepared = (L, Vec<CheckedQuery>);
    type Expected = Vec<String>;
    type Output<'a>
        = Vec<Result<TypedQuery, Box<LocatedFault>>>
    where
        I: 'a;

    fn prepare(
        capture: &Capture,
        kit: L,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let inputs = load_inputs(capture)?;
        let queries = typing_queries(&inputs.requests)?;
        if u64::try_from(queries.len()).ok()
            != Some(capture.operation_count(<Self as ReplayCase<I, L>>::OPERATION)?)
        {
            return Err(ReplayError::new(
                "typing corpus and control count differ from reference",
            ));
        }
        let service = kit;
        Ok(Preparation {
            prepared: (service, queries),
            expected: expected_lines(capture, "TYPING\t")?,
        })
    }

    fn run((service, queries): &mut Self::Prepared) -> Self::Output<'_> {
        queries.iter().map(|query| service.check(query)).collect()
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let accepted = actual.iter().filter(|result| result.is_ok()).count();
        let refused = actual.len() - accepted;
        let found = vec![format!("TYPING\taccepted={accepted}\trefused={refused}")];
        matches_rows(checks, "captured-typed-verdicts", expected, &found);
        checks.check(
            "type-mismatch-control",
            if actual.last().is_some_and(Result::is_err) {
                Ok(())
            } else {
                Err(ReplayError::new(
                    "the type-mismatch control must be refused",
                ))
            },
        );
    }
}

/// One front-checked query and a typing owner restricted to the selected clock.
pub(crate) struct TypedControl<L> {
    /// Inject the selected instruments at the typing composition root.
    pub(super) service: L,
    /// Front-checked outside measurement.
    pub(super) query: CheckedQuery,
}

/// Front-check and restore a single query and its independently declared verdict.
pub(super) fn prepare_typed<L>(
    capture: &Capture,
    path: &str,
    prefix: &str,
    kit: L,
) -> Result<Preparation<TypedControl<L>, Vec<String>>, ReplayError>
where
    L: TypingServicePort,
{
    let modules =
        query_module_catalog_try_new([]).map_err(|error| ReplayError::new(error.to_string()))?;
    let text = crate::suites::kind_check::text(capture, path)?;
    let query = check_one(QueryRequest {
        text: with_modules("typed-control".into(), text.into(), &modules)
            .map_err(|error| ReplayError::new(error.to_string()))?,
        named: Vec::new(),
        hosted: Vec::new(),
        observations: Vec::new(),
    })?;
    Ok(Preparation {
        prepared: TypedControl {
            service: kit,
            query,
        },
        expected: expected_lines(capture, prefix)?,
    })
}

/// Check the exact typed step count and every ordered output heading.
pub(super) fn verify_typed(
    label: &str,
    prefix: &str,
    expected: &[String],
    actual: &Result<TypedQuery, Box<LocatedFault>>,
    checks: &mut OracleChecks,
) {
    let row = match actual {
        Ok(typed) => {
            let names = typed
                .headings
                .iter()
                .map(AsRef::as_ref)
                .collect::<Vec<_>>()
                .join(",");
            format!(
                "{prefix}\tsteps={}\theadings={names}",
                u64::from(typed.steps)
            )
        }
        Err(fault) => format!("{prefix}\trefused={}", fault.error),
    };
    matches_rows(checks, label, expected, &[row]);
}

/// Check the ordered headings of a filtered syntax selection.
pub(crate) struct SelectTypesReplay;

impl<L: TypingServicePort + 'static> ReplayCase<ryo_replay::RecordingKit, L> for SelectTypesReplay {
    const OPERATION: OperationId = OperationId::new("plan.typing.select");
    type Prepared = TypedControl<L>;
    type Output<'a> = Result<TypedQuery, Box<LocatedFault>>;
    type Expected = Vec<String>;
    fn prepare(
        capture: &Capture,
        kit: L,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_typed(capture, "controls/direct.ryoql", "TYPED-SELECT\t", kit)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state.service.check(&state.query)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verify_typed("select-headings", "TYPED-SELECT", expected, &actual, checks);
    }
}

/// Measure one statement pass from source selection through projection and emit.
pub(crate) struct StatementTypesReplay;

impl<L: TypingServicePort + 'static> ReplayCase<ryo_replay::RecordingKit, L>
    for StatementTypesReplay
{
    const OPERATION: OperationId = OperationId::new("plan.typing.statements");
    type Prepared = TypedControl<L>;
    type Output<'a> = Result<TypedQuery, Box<LocatedFault>>;
    type Expected = Vec<String>;
    fn prepare(
        capture: &Capture,
        kit: L,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_typed(capture, "controls/project.ryoql", "TYPED-PROJECT\t", kit)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state.service.check(&state.query)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verify_typed(
            "statement-program",
            "TYPED-PROJECT",
            expected,
            &actual,
            checks,
        );
    }
}

/// Verify a projection call resolves step count and non-default heading order.
pub(crate) struct CallTypesReplay;

impl<L: TypingServicePort + 'static> ReplayCase<ryo_replay::RecordingKit, L> for CallTypesReplay {
    const OPERATION: OperationId = OperationId::new("plan.typing.call");
    type Prepared = TypedControl<L>;
    type Output<'a> = Result<TypedQuery, Box<LocatedFault>>;
    type Expected = Vec<String>;
    fn prepare(
        capture: &Capture,
        kit: L,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_typed(capture, "controls/project.ryoql", "TYPED-PROJECT\t", kit)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state.service.check(&state.query)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verify_typed("typed-call", "TYPED-PROJECT", expected, &actual, checks);
    }
}

/// Check refusal for comparing a symbolic kind to a number.
pub(crate) struct ConditionTypesReplay;

impl<L: TypingServicePort + 'static> ReplayCase<ryo_replay::RecordingKit, L>
    for ConditionTypesReplay
{
    const OPERATION: OperationId = OperationId::new("plan.typing.condition");
    type Prepared = TypedControl<L>;
    type Output<'a> = Result<TypedQuery, Box<LocatedFault>>;
    type Expected = Vec<String>;
    fn prepare(
        capture: &Capture,
        kit: L,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_typed(capture, "controls/mismatch.ryoql", "TYPED-CONDITION\t", kit)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state.service.check(&state.query)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let row = match actual {
            Err(fault)
                if matches!(
                    fault.error,
                    ryo_plan::typing::errors::TypingError::KindMismatch { .. }
                ) =>
            {
                String::from("TYPED-CONDITION\trefusal=KindMismatch")
            }
            Err(fault) => format!("unexpected refusal: {}", fault.error),
            Ok(_) => String::from("unexpected success"),
        };
        matches_rows(checks, "condition-refusal", expected, &[row]);
    }
}

/// Verify the complete catalog heading in source order.
pub(crate) struct SourceTypesReplay;

impl<L: TypingServicePort + 'static> ReplayCase<ryo_replay::RecordingKit, L> for SourceTypesReplay {
    const OPERATION: OperationId = OperationId::new("plan.typing.source");
    type Prepared = TypedControl<L>;
    type Output<'a> = Result<TypedQuery, Box<LocatedFault>>;
    type Expected = Vec<String>;
    fn prepare(
        capture: &Capture,
        kit: L,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_typed(capture, "controls/all-columns.ryoql", "TYPED-SOURCE\t", kit)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state.service.check(&state.query)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verify_typed(
            "resolved-heading",
            "TYPED-SOURCE",
            expected,
            &actual,
            checks,
        );
    }
}

/// Check the emitted subject and key and retain the projected order.
pub(crate) struct OutputChecksReplay;

impl<L: TypingServicePort + 'static> ReplayCase<ryo_replay::RecordingKit, L>
    for OutputChecksReplay
{
    const OPERATION: OperationId = OperationId::new("plan.typing.headings");
    type Prepared = TypedControl<L>;
    type Output<'a> = Result<TypedQuery, Box<LocatedFault>>;
    type Expected = Vec<String>;
    fn prepare(
        capture: &Capture,
        kit: L,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_typed(capture, "controls/project.ryoql", "TYPED-PROJECT\t", kit)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state.service.check(&state.query)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verify_typed(
            "output-headings",
            "TYPED-PROJECT",
            expected,
            &actual,
            checks,
        );
    }
}

/// Type an extension and check that its new column follows the input columns.
pub(crate) struct ReshapeTypesReplay;

impl<L: TypingServicePort + 'static> ReplayCase<ryo_replay::RecordingKit, L>
    for ReshapeTypesReplay
{
    const OPERATION: OperationId = OperationId::new("plan.typing.reshape");
    type Prepared = TypedControl<L>;
    type Output<'a> = Result<TypedQuery, Box<LocatedFault>>;
    type Expected = Vec<String>;
    fn prepare(
        capture: &Capture,
        kit: L,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_typed(capture, "controls/extend.ryoql", "TYPED-EXTEND\t", kit)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state.service.check(&state.query)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verify_typed(
            "extended-headings",
            "TYPED-EXTEND",
            expected,
            &actual,
            checks,
        );
    }
}

/// Check both numeric columns produced by a span projection.
pub(crate) struct BoundsTypesReplay;

impl<L: TypingServicePort + 'static> ReplayCase<ryo_replay::RecordingKit, L> for BoundsTypesReplay {
    const OPERATION: OperationId = OperationId::new("plan.typing.bounds");
    type Prepared = TypedControl<L>;
    type Output<'a> = Result<TypedQuery, Box<LocatedFault>>;
    type Expected = Vec<String>;
    fn prepare(
        capture: &Capture,
        kit: L,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_typed(capture, "controls/bounds.ryoql", "TYPED-BOUNDS\t", kit)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state.service.check(&state.query)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verify_typed("bounds-headings", "TYPED-BOUNDS", expected, &actual, checks);
    }
}

/// Check the related node heading added by an ancestor axis.
pub(crate) struct AxisTypesReplay;

impl<L: TypingServicePort + 'static> ReplayCase<ryo_replay::RecordingKit, L> for AxisTypesReplay {
    const OPERATION: OperationId = OperationId::new("plan.typing.axis");
    type Prepared = TypedControl<L>;
    type Output<'a> = Result<TypedQuery, Box<LocatedFault>>;
    type Expected = Vec<String>;
    fn prepare(
        capture: &Capture,
        kit: L,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_typed(capture, "controls/axis.ryoql", "TYPED-AXIS\t", kit)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state.service.check(&state.query)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verify_typed("axis-headings", "TYPED-AXIS", expected, &actual, checks);
    }
}

/// Check regex replacement typing and its appended text column.
pub(crate) struct ReplaceTypesReplay;

impl<L: TypingServicePort + 'static> ReplayCase<ryo_replay::RecordingKit, L>
    for ReplaceTypesReplay
{
    const OPERATION: OperationId = OperationId::new("plan.typing.replace");
    type Prepared = TypedControl<L>;
    type Output<'a> = Result<TypedQuery, Box<LocatedFault>>;
    type Expected = Vec<String>;
    fn prepare(
        capture: &Capture,
        kit: L,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_typed(capture, "controls/replace.ryoql", "TYPED-REPLACE\t", kit)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state.service.check(&state.query)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verify_typed(
            "replacement-headings",
            "TYPED-REPLACE",
            expected,
            &actual,
            checks,
        );
    }
}

/// Construct a checker at the selected replay point.
pub(crate) fn typing_service(kit: impl Instruments) -> impl TypingServicePort {
    ryo_plan::factory::new((
        CatalogService,
        ryo_relations::DescriptionService,
        ryo_relations::TermsService,
        ryo_plan::factory::new(kit).sessions(),
    ))
    .typing()
}
