//! Replay the `check` outbound port (`check`, `summary`, `locate`) across all four corpora.

use crate::inbound::use_cases::validate::{
    BenchCheckEnv, RuleAnswers, check_service, expected_lines, load_inputs, matches_rows,
};
use crate::lowering::lower_service;
use instrumentation::Instruments;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_ryoql::{Attribution, CheckError, CheckService, QueryRequest, QuerySummary, QueryView};
use ryo_validate::inbound::use_cases::validate::service::ValidationLanguagesService;
use ryo_validate::outbound::check::factory::ryoql as check_adapter;
use ryo_validate::outbound::check::interface::CheckPort as _;
use std::marker::PhantomData;

/// Replay case measuring `CheckPort::check`, `summary`, and `locate` via `factory::ryoql`.
pub(crate) struct CheckReplay<I, const SINGLE: bool = false>(PhantomData<I>);

/// Prepared state for [`CheckReplay`], keeping the check service concrete for static dispatch.
pub(crate) struct CheckInput<I: Instruments> {
    /// Underlying front-check service wrapped by `factory::ryoql` in `run`.
    service: Option<CheckService<BenchCheckEnv>>,
    /// Active recording kit.
    kit: I,
    /// Front-check requests moved without cloning during the timed run.
    requests: Vec<QueryRequest>,
    /// First declared syntax kind word to locate in each checked query.
    probe_word: String,
}

/// Per-rule output of checking, summarizing, and locating.
pub(crate) struct CheckOutcome {
    /// Summary collected after check succeeds.
    summary: QuerySummary,
    /// Attribution returned by `locate`.
    attribution: Attribution,
}

impl<I: Instruments + 'static, const SINGLE: bool> ReplayCase<I> for CheckReplay<I, SINGLE> {
    const OPERATION: OperationId = OperationId::new(if SINGLE {
        "validate.check.ryoql"
    } else {
        "validate.check"
    });
    type Prepared = CheckInput<I>;
    type Expected = RuleAnswers;
    type Output<'a>
        = Vec<Result<CheckOutcome, CheckError>>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let mut inputs = load_inputs(capture)?;
        let mut rows = expected_lines(capture, "CHECK\t")?;
        if inputs.check_requests.len() != inputs.rule_ids.len()
            || rows.len() != inputs.rule_ids.len()
        {
            return Err(ReplayError::new("check reference must cover every query"));
        }
        if SINGLE {
            inputs.check_requests.truncate(1);
            inputs.rule_ids.truncate(1);
            rows.truncate(1);
        }
        if u64::try_from(inputs.check_requests.len()).ok()
            != Some(capture.operation_count(Self::OPERATION)?)
        {
            return Err(ReplayError::new("check query count differs from capture"));
        }
        let probe_word = inputs
            .kinds
            .0
            .first()
            .and_then(|vocab| vocab.kinds.first())
            .map_or_else(
                || String::from("missing_kind"),
                |word| word.as_ref().to_owned(),
            );
        Ok(Preparation {
            prepared: CheckInput {
                service: Some(check_service()),
                kit,
                requests: inputs.check_requests,
                probe_word,
            },
            expected: RuleAnswers {
                rows,
                rule_ids: inputs.rule_ids,
            },
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let Some(service) = state.service.take() else {
            return Vec::new();
        };
        let adapter = check_adapter(service, state.kit.clone());
        std::mem::take(&mut state.requests)
            .into_iter()
            .map(|request| {
                let checked = adapter.check(request)?;
                let summary = adapter.summary(&checked);
                let attribution =
                    adapter.locate(&checked, QueryView::from(state.probe_word.as_str()));
                Ok(CheckOutcome {
                    summary,
                    attribution,
                })
            })
            .collect()
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        if actual.len() != expected.rule_ids.len() {
            checks.check(
                "check-summary-and-locate",
                Err(ReplayError::new("wrong number of check results")),
            );
            return;
        }
        let mut found = Vec::with_capacity(actual.len());
        for (rule_id, verdict) in expected.rule_ids.iter().zip(actual) {
            match verdict {
                Ok(outcome) => {
                    let relations = outcome
                        .summary
                        .relations
                        .iter()
                        .map(AsRef::as_ref)
                        .collect::<Vec<_>>()
                        .join(",");
                    let operators = outcome
                        .summary
                        .operators
                        .iter()
                        .map(|op| format!("{op:?}"))
                        .collect::<Vec<_>>()
                        .join(",");
                    let located = match outcome.attribution {
                        Attribution::Located(_) => "located",
                        Attribution::Unlocated => "unlocated",
                    };
                    found.push(format!(
                        "CHECK\t{rule_id}\trelations={relations}\toperators={operators}\tlocated={located}",
                    ));
                }
                Err(error) => found.push(format!("CHECK\t{rule_id}\trefused={error}")),
            }
        }
        matches_rows(checks, "check-summary-and-locate", &expected.rows, &found);
    }
}

use crate::inbound::use_cases::validate::{CorpusLanguage, text};
use ryo_ryoql::{CheckedQuery, NamedRelationSchema};
use ryo_table::{CellKind, ShapeColumn};
use ryo_validate::ValidateRequest;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase as _;
use ryo_validate::inbound::use_cases::validate::use_case::{ValidatePorts, ValidateUseCaseImpl};
use ryo_validate::outbound::judge::factory::plan as judge_adapter;
use std::sync::OnceLock;

/// Observe the value crossing the port after the merge clock has closed.
struct ObservedCheck<'a, C> {
    /// Production adapter.
    inner: C,
    /// Exact schemas received by the checker.
    received: &'a OnceLock<Vec<NamedRelationSchema>>,
}

impl<C: ryo_validate::outbound::check::interface::CheckPort>
    ryo_validate::outbound::check::interface::CheckPort for ObservedCheck<'_, C>
{
    fn check(&self, request: QueryRequest) -> Result<CheckedQuery, CheckError> {
        assert!(
            self.received.set(request.named.clone()).is_ok(),
            "single front check"
        );
        self.inner.check(request)
    }
    fn summary(&self, checked: &CheckedQuery) -> QuerySummary {
        self.inner.summary(checked)
    }
    fn locate(&self, checked: &CheckedQuery, word: QueryView<'_>) -> Attribution {
        self.inner.locate(checked, word)
    }
}

/// A single-column control with a recognizable column name and type.
fn schema(relation: &str, column: &str, kind: CellKind) -> NamedRelationSchema {
    NamedRelationSchema {
        name: relation.to_owned().into(),
        columns: vec![ShapeColumn {
            name: column.to_owned().into(),
            kind,
        }],
    }
}

/// Verify explicit precedence, duplicates, and the order of linked declarations.
pub(crate) struct DeclarationReplay;
impl ReplayCase<ryo_replay::RecordingKit> for DeclarationReplay {
    const OPERATION: OperationId = OperationId::new("validate.declarations");
    type Prepared = Option<(
        ValidateRequest,
        CorpusLanguage<ryo_replay::ComponentKit>,
        ryo_replay::ComponentKit,
    )>;
    type Expected = String;
    type Output<'a> = Option<Vec<NamedRelationSchema>>;
    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let inputs = load_inputs(capture)?;
        let first = inputs
            .check_requests
            .into_iter()
            .next()
            .ok_or_else(|| ReplayError::new("missing validation request"))?;
        let mut linked = vec![
            schema("replay-site", "linked", CellKind::Number),
            schema("replay-link", "key", CellKind::Node),
        ];
        linked.extend(inputs.declared);
        let language = CorpusLanguage::new(inputs.kinds, &linked);
        let request = ValidateRequest {
            text: first.text,
            observations: first.observations,
            hosted: first.hosted,
            named: vec![
                schema("replay-site", "anchor", CellKind::Span),
                schema("replay-site", "later", CellKind::File),
            ],
        };
        Ok(Preparation {
            prepared: Some((request, language, kit.at_point("validate.declarations"))),
            expected: text(capture, "declarations.expected")?.to_owned(),
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let (request, language, kit) = state.take()?;
        let received = OnceLock::new();
        let validator = ValidateUseCaseImpl::<ValidatePorts<_, _, _, _>>::new(
            ObservedCheck {
                inner: check_adapter(check_service(), kit.clone()),
                received: &received,
            },
            judge_adapter(lower_service(), kit.clone()),
            ValidationLanguagesService::new(language, kit.clone()),
            kit,
        );
        let _report = validator.validate(request).ok()?;
        received.into_inner()
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let result = actual
            .ok_or_else(|| ReplayError::new("validation failed or skipped front check"))
            .and_then(|schemas| {
                let mut found = String::new();
                for schema in schemas {
                    if schema.columns.is_empty() {
                        return Err(ReplayError::new("empty declaration"));
                    }
                    for column in schema.columns {
                        let kind = match column.kind {
                            CellKind::Node => "Node",
                            CellKind::Symbol => "Symbol",
                            CellKind::Number => "Number",
                            CellKind::File => "File",
                            CellKind::Span => "Span",
                            CellKind::Flag => "Flag",
                        };
                        found.push_str(schema.name.as_ref());
                        found.push('\t');
                        found.push_str(column.name.as_ref());
                        found.push('\t');
                        found.push_str(kind);
                        found.push('\n');
                    }
                }
                if &found == expected {
                    Ok(())
                } else {
                    Err(ReplayError::new(format!(
                        "expected {expected:?}, found {found:?}"
                    )))
                }
            });
        checks.check("declaration-order-and-types", result);
    }
}
