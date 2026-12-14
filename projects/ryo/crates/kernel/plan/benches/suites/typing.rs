//! Replay typed query checks (accepted corpus queries and a type-mismatch refusal) via `judge`.

use crate::builder::matches_rows;
use crate::fixtures::{Environment, service};
use crate::suites::kind_check::{PrepSyntaxEnv, expected_lines, load_inputs};
use instrumentation::{Instruments, Off};
use ryo_operators::OperatorCatalogService;
use ryo_plan::{
    LowerService, lower::errors::PlanError, lower::interface::Lower as _, lower::types::JudgedQuery,
};
use ryo_relations::{CatalogService, description::types::KindVocabularies};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_ryoql::syntax::service::{query_module_catalog_try_new, with_modules};
use ryo_ryoql::{Check as _, CheckEnv, CheckService, CheckedQuery, QueryRequest, SyntaxService};
use std::marker::PhantomData;

/// Query with a deliberate type mismatch (`kind` compared to a number) used to verify refusal.
const TYPE_MISMATCH_QUERY: &str = "let hits = select id, file, span from \"syntax-tree\" where kind = 1;\nemit hits subject \"file\" key(\"span\");";

/// Check environment with zero-cost instrumentation for fixture preparation.
struct PrepCheckEnv;

impl CheckEnv for PrepCheckEnv {
    type Syntax = SyntaxService<PrepSyntaxEnv>;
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
        SyntaxService::new(super::kind_check::grammar(), Off),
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

/// Replay case verifying accepted and refused typed judgments through [`LowerService::judge`].
pub(crate) struct TypingReplay<I>(PhantomData<I>);

/// Prepared state for [`TypingReplay`].
pub(crate) struct TypingInput<I>
where
    I: Instruments,
{
    /// Lowering service bound to the active recording kit.
    service: LowerService<Environment<I>>,
    /// Corpus queries followed by one type-mismatch control query.
    checked: Vec<CheckedQuery>,
    /// Corpus syntax kind vocabulary.
    kinds: KindVocabularies,
}

impl<I> ReplayCase<I> for TypingReplay<I>
where
    I: Instruments,
{
    const OPERATION: OperationId = OperationId::new("plan.typing");
    type Prepared = TypingInput<I>;
    type Expected = Vec<String>;
    type Output<'a>
        = Vec<Result<JudgedQuery, PlanError>>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let inputs = load_inputs(capture)?;
        let checked = typing_queries(&inputs.requests)?;
        if u64::try_from(checked.len()).ok() != Some(capture.operation_count(Self::OPERATION)?) {
            return Err(ReplayError::new("typing query count differs from capture"));
        }
        let expected = expected_lines(capture, "TYPING\t")?;
        Ok(Preparation {
            prepared: TypingInput {
                service: service(kit),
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

impl<I: Instruments> ReplayCase<I> for CheckTypingReplay {
    const OPERATION: OperationId = OperationId::new("plan.typing.check");
    type Prepared = (
        ryo_plan::TypingService<
            CatalogService,
            ryo_relations::DescriptionService,
            ryo_relations::TermsService,
            ryo_plan::factory::QuerySessions<I>,
        >,
        Vec<CheckedQuery>,
    );
    type Expected = Vec<String>;
    type Output<'a>
        =
        Vec<Result<ryo_plan::typing::types::TypedQuery, Box<ryo_plan::typing::types::LocatedFault>>>
    where
        I: 'a;

    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let inputs = load_inputs(capture)?;
        let queries = typing_queries(&inputs.requests)?;
        if u64::try_from(queries.len()).ok()
            != Some(capture.operation_count(<Self as ReplayCase<I>>::OPERATION)?)
        {
            return Err(ReplayError::new(
                "typing corpus and control count differ from reference",
            ));
        }
        let service = ryo_plan::factory::new(
            CatalogService,
            ryo_relations::DescriptionService,
            ryo_relations::TermsService,
            ryo_plan::factory::QuerySessions(kit),
        );
        Ok(Preparation {
            prepared: (service, queries),
            expected: expected_lines(capture, "TYPING\t")?,
        })
    }

    fn run((service, queries): &mut Self::Prepared) -> Self::Output<'_> {
        use ryo_plan::typing::interface::Typing as _;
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
pub(crate) struct TypedControl {
    /// Inject the selected instruments at the typing composition root.
    service: ryo_plan::TypingService<
        CatalogService,
        ryo_relations::DescriptionService,
        ryo_relations::TermsService,
        ryo_plan::factory::QuerySessions<ryo_replay::ComponentKit>,
    >,
    /// Front-checked outside measurement.
    query: CheckedQuery,
}

/// Front-check and restore a single query and its independently declared verdict.
fn prepare_typed(
    capture: &Capture,
    path: &str,
    prefix: &str,
    kit: ryo_replay::ComponentKit,
) -> Result<Preparation<TypedControl, Vec<String>>, ReplayError> {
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
            service: ryo_plan::factory::new(
                CatalogService,
                ryo_relations::DescriptionService,
                ryo_relations::TermsService,
                ryo_plan::factory::QuerySessions(kit),
            ),
            query,
        },
        expected: expected_lines(capture, prefix)?,
    })
}

/// Check the exact typed step count and every ordered output heading.
fn verify_typed(
    label: &str,
    prefix: &str,
    expected: &[String],
    actual: &Result<
        ryo_plan::typing::types::TypedQuery,
        Box<ryo_plan::typing::types::LocatedFault>,
    >,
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

impl ReplayCase<ryo_replay::RecordingKit> for SelectTypesReplay {
    const OPERATION: OperationId = OperationId::new("plan.typing.select");
    type Prepared = TypedControl;
    type Output<'a> =
        Result<ryo_plan::typing::types::TypedQuery, Box<ryo_plan::typing::types::LocatedFault>>;
    type Expected = Vec<String>;
    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_typed(
            capture,
            "controls/direct.ryoql",
            "TYPED-SELECT\t",
            kit.at_point("ryo_plan::typing::concepts::select::service::type_select"),
        )
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        use ryo_plan::typing::interface::Typing as _;
        state.service.check(&state.query)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verify_typed("select-headings", "TYPED-SELECT", expected, &actual, checks);
    }
}

/// Verify a projection call resolves step count and non-default heading order.
pub(crate) struct CallTypesReplay;

impl ReplayCase<ryo_replay::RecordingKit> for CallTypesReplay {
    const OPERATION: OperationId = OperationId::new("plan.typing.call");
    type Prepared = TypedControl;
    type Output<'a> =
        Result<ryo_plan::typing::types::TypedQuery, Box<ryo_plan::typing::types::LocatedFault>>;
    type Expected = Vec<String>;
    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_typed(
            capture,
            "controls/project.ryoql",
            "TYPED-PROJECT\t",
            kit.at_point("ryo_plan::typing::concepts::calls::service::type_call"),
        )
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        use ryo_plan::typing::interface::Typing as _;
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

impl ReplayCase<ryo_replay::RecordingKit> for ConditionTypesReplay {
    const OPERATION: OperationId = OperationId::new("plan.typing.condition");
    type Prepared = TypedControl;
    type Output<'a> =
        Result<ryo_plan::typing::types::TypedQuery, Box<ryo_plan::typing::types::LocatedFault>>;
    type Expected = Vec<String>;
    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_typed(
            capture,
            "controls/mismatch.ryoql",
            "TYPED-CONDITION\t",
            kit.at_point("ryo_plan::typing::concepts::conditions::service::check_conditions"),
        )
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        use ryo_plan::typing::interface::Typing as _;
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

impl ReplayCase<ryo_replay::RecordingKit> for SourceTypesReplay {
    const OPERATION: OperationId = OperationId::new("plan.typing.source");
    type Prepared = TypedControl;
    type Output<'a> =
        Result<ryo_plan::typing::types::TypedQuery, Box<ryo_plan::typing::types::LocatedFault>>;
    type Expected = Vec<String>;
    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_typed(
            capture,
            "controls/all-columns.ryoql",
            "TYPED-SOURCE\t",
            kit.at_point("ryo_plan::typing::concepts::resolve::service::resolve_source"),
        )
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        use ryo_plan::typing::interface::Typing as _;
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

impl ReplayCase<ryo_replay::RecordingKit> for OutputChecksReplay {
    const OPERATION: OperationId = OperationId::new("plan.typing.headings");
    type Prepared = TypedControl;
    type Output<'a> =
        Result<ryo_plan::typing::types::TypedQuery, Box<ryo_plan::typing::types::LocatedFault>>;
    type Expected = Vec<String>;
    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_typed(
            capture,
            "controls/project.ryoql",
            "TYPED-PROJECT\t",
            kit.at_point("ryo_plan::typing::concepts::checks::service::output_headings"),
        )
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        use ryo_plan::typing::interface::Typing as _;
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

impl ReplayCase<ryo_replay::RecordingKit> for ReshapeTypesReplay {
    const OPERATION: OperationId = OperationId::new("plan.typing.reshape");
    type Prepared = TypedControl;
    type Output<'a> =
        Result<ryo_plan::typing::types::TypedQuery, Box<ryo_plan::typing::types::LocatedFault>>;
    type Expected = Vec<String>;
    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_typed(
            capture,
            "controls/extend.ryoql",
            "TYPED-EXTEND\t",
            kit.at_point("ryo_plan::typing::concepts::reshape::service::type_reshape"),
        )
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        use ryo_plan::typing::interface::Typing as _;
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

impl ReplayCase<ryo_replay::RecordingKit> for BoundsTypesReplay {
    const OPERATION: OperationId = OperationId::new("plan.typing.bounds");
    type Prepared = TypedControl;
    type Output<'a> =
        Result<ryo_plan::typing::types::TypedQuery, Box<ryo_plan::typing::types::LocatedFault>>;
    type Expected = Vec<String>;
    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_typed(
            capture,
            "controls/bounds.ryoql",
            "TYPED-BOUNDS\t",
            kit.at_point("ryo_plan::typing::concepts::grouping::service::type_span_bounds"),
        )
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        use ryo_plan::typing::interface::Typing as _;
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

impl ReplayCase<ryo_replay::RecordingKit> for AxisTypesReplay {
    const OPERATION: OperationId = OperationId::new("plan.typing.axis");
    type Prepared = TypedControl;
    type Output<'a> =
        Result<ryo_plan::typing::types::TypedQuery, Box<ryo_plan::typing::types::LocatedFault>>;
    type Expected = Vec<String>;
    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_typed(
            capture,
            "controls/axis.ryoql",
            "TYPED-AXIS\t",
            kit.at_point("ryo_plan::typing::concepts::graph::service::type_axis"),
        )
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        use ryo_plan::typing::interface::Typing as _;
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

impl ReplayCase<ryo_replay::RecordingKit> for ReplaceTypesReplay {
    const OPERATION: OperationId = OperationId::new("plan.typing.replace");
    type Prepared = TypedControl;
    type Output<'a> =
        Result<ryo_plan::typing::types::TypedQuery, Box<ryo_plan::typing::types::LocatedFault>>;
    type Expected = Vec<String>;
    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_typed(
            capture,
            "controls/replace.ryoql",
            "TYPED-REPLACE\t",
            kit.at_point("ryo_plan::typing::concepts::patterns::service::type_replace"),
        )
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        use ryo_plan::typing::interface::Typing as _;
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
