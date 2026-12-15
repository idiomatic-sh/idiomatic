//! Behavioral and table-driven proofs for the public validation workflow.

use super::constants::ANONYMOUS_SOURCE;
use super::errors::ValidateError;
use super::interface::ValidateUseCase as _;
use super::types::{AttributedOrigin, ValidateReport, ValidateRequest};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::validation_languages::interface::ValidationLanguagesServicePort;
use crate::domain::validation_languages::service_test::{
    connection_declaring, file_col, file_rel, named_schema,
};
use crate::factory::ValidationFactory as _;
use crate::outbound::check::fixtures::fake::{
    CallLog, CallStep, CheckFake, NoopInstruments, RootAnswer, real_check_service,
};
use crate::outbound::judge::fixtures::fake::{JudgeFake, real_lower_service};
use ryo_language::{
    FileColumn, FilePath, FileRelation, LanguageConnection, LanguageError, LanguagePort,
    LinkedNames, ManifestReading, ProjectAnswer, ProjectEntries, ProjectToRead, Symbols,
    UnknownReasons,
};
use ryo_operators::{OperatorFault, OperatorName, StepCount, StepNumber, StepScope};
use ryo_plan::{
    lower::errors::PlanError,
    lower::types::{
        JudgedQuery, PackAlias, PlanLoweringError, UnknownKind, UnplannedLine, UnplannedPack,
    },
};
use ryo_relations::description::types::{
    KindVocabularies, KindVocabulary, KindWord, LanguageName, RelationName,
};
use ryo_ryoql::syntax::service::{
    query_module_catalog_try_new, query_module_source_try_new, with_modules,
};
use ryo_ryoql::{
    Attribution, BoundObservationInput, ByteOffset, Check as _, CheckError, CheckedQuery,
    ObservationBindingName, ObservationColumn, QueryBundleError, QueryOrigin, QueryRequest,
    QuerySourceId, QuerySpan, QuerySummary, QueryText, QueryTrace, QueryView, RefusalMessage,
    RefusedQuery, RyoQlQuery,
};
use ryo_table::table::types::{CellKind, ColumnName, Count, ShapeColumn};
use std::sync::{LazyLock, PoisonError};

fn span(start: usize, end: usize) -> QuerySpan {
    QuerySpan {
        start: ByteOffset::from(start),
        end: ByteOffset::from(end),
    }
}

fn located_origin(source: &str, start: usize, end: usize) -> QueryOrigin {
    QueryOrigin {
        source_id: QuerySourceId::from(QueryView::from(source)),
        span: span(start, end),
        trace: QueryTrace::from(Vec::new()),
    }
}

struct ScriptedLanguage {
    kinds: KindVocabularies,
    connections: Vec<LanguageConnection<NoopInstruments>>,
    log: Option<CallLog>,
}

impl ScriptedLanguage {
    const fn new(
        kinds: KindVocabularies,
        connections: Vec<LanguageConnection<NoopInstruments>>,
        log: Option<CallLog>,
    ) -> Self {
        Self {
            kinds,
            connections,
            log,
        }
    }
}

impl LanguagePort for ScriptedLanguage {
    type Instruments = NoopInstruments;
    fn kind_vocabularies(&self) -> KindVocabularies {
        if let Some(entries) = &self.log {
            entries.push(CallStep::Kinds);
        }
        self.kinds.clone()
    }
    fn connections(&self) -> &[LanguageConnection<Self::Instruments>] {
        if let Some(entries) = &self.log {
            entries.push(CallStep::Connections);
        }
        &self.connections
    }
    fn linked(&self) -> LinkedNames {
        LinkedNames(Vec::new())
    }
    fn project(
        &self,
        _: &ProjectToRead<'_>,
        _: &mut Symbols,
        _: &mut ryo_language::ProjectFileRows,
    ) -> Result<ProjectAnswer, LanguageError> {
        Ok(ProjectAnswer {
            refused: Vec::new(),
            unlisted: Vec::new(),
            consulted: Vec::new(),
            observed_entries: Vec::new(),
        })
    }
    fn project_entries(&self, _: &ProjectToRead<'_>) -> ProjectEntries {
        ProjectEntries(Vec::new())
    }
    fn reads_manifest(&self, _: &FilePath) -> ManifestReading {
        ManifestReading::NotRead
    }
    fn unknown_reasons(&self) -> UnknownReasons {
        UnknownReasons(Vec::new())
    }
}

/// Standard root query text used across table cases.
const SAMPLE_ROOT: &str =
    "let nodes = select id, kind from \"syntax-tree\";\nemit nodes subject id key(id);";

/// Case input type for table-driven `CASES`.
type Input = (CheckFake, JudgeFake, ScriptedLanguage, ValidateRequest);
/// Case success type.
type Value = ValidateReport;
/// Case failure type.
type Failure = ValidateError;

/// Returns the anonymous standalone source id as UTF-8 text.
fn anonymous_source_str() -> &'static str {
    std::str::from_utf8(ANONYMOUS_SOURCE).expect("anonymous source id is UTF-8")
}

/// Builds a `RyoQlQuery` from raw source text.
fn query_from(source: &str) -> RyoQlQuery {
    RyoQlQuery::try_from(QueryView::from(source)).expect("test query text parses")
}

/// Builds a `ValidateRequest` with only root query text.
fn plain_request(source: &str) -> ValidateRequest {
    ValidateRequest {
        observations: Vec::new(),
        text: query_from(source),
        named: Vec::new(),
        hosted: Vec::new(),
    }
}

/// Builds a real `CheckedQuery` for a simple valid query.
fn checked_sample(source: &str) -> CheckedQuery {
    real_check_service()
        .check(QueryRequest {
            text: query_from(source),
            hosted: Vec::new(),
            observations: Vec::new(),
            named: Vec::new(),
        })
        .expect("sample query passes front check")
}

/// Returns the whole root byte span for [`SAMPLE_ROOT`].
fn whole_sample_span() -> QuerySpan {
    QuerySpan {
        start: ByteOffset::from(0_usize),
        end: ByteOffset::from(SAMPLE_ROOT.len()),
    }
}

/// Builds a non-empty `QueryTrace` by locating a kind comparison inside an imported module.
fn traced_origin() -> QueryOrigin {
    let module = query_module_source_try_new(
        QueryView::from("helpers/kind"),
        QueryView::from(
            "output relation<id: node, kind: symbol>;\nlet n = select id, kind from \"syntax-tree\" where kind = \"bogus_kind\";\nreturn n;",
        ),
    )
    .expect("fragment module builds");
    let catalog = query_module_catalog_try_new([module]).expect("module catalog builds");
    let root_text =
        "import find from \"helpers/kind\";\nlet out = find();\nemit out subject id key(id);";
    let bundle = with_modules(
        QueryView::from(anonymous_source_str()),
        QueryView::from(root_text),
        &catalog,
    )
    .expect("bundled query builds");
    let service = real_check_service();
    let checked = service
        .check(QueryRequest {
            text: bundle,
            hosted: Vec::new(),
            observations: Vec::new(),
            named: Vec::new(),
        })
        .expect("bundled query passes check");
    match service.locate(&checked, QueryView::from("bogus_kind")) {
        Attribution::Located(origin) => origin,
        Attribution::Unlocated => panic!("expected located origin from imported fragment"),
    }
}

/// Wraps scripted check and judge answers with an empty language port for [`SAMPLE_ROOT`].
fn sample_input(
    check_answer: Result<CheckedQuery, CheckError>,
    summaries: Vec<QuerySummary>,
    place: Attribution,
    judge_answers: Vec<Result<JudgedQuery, PlanError>>,
) -> Input {
    let check = CheckFake::scripted(None, vec![check_answer], summaries, place).into_fake();
    let judge = JudgeFake::scripted(None, judge_answers).into_fake();
    let language = ScriptedLanguage::new(KindVocabularies(Vec::new()), Vec::new(), None);
    (check, judge, language, plain_request(SAMPLE_ROOT))
}

/// Builds a standard `UnknownKind` plan error for `"bogus_kind"`.
fn bogus_unknown_kind() -> PlanError {
    PlanError::UnknownKind(UnknownKind {
        word: KindWord::from(String::from("bogus_kind")),
        languages: vec![LanguageName::from(String::from("demo"))],
    })
}

/// Runs one table case against `ValidateUseCase::validate`.
fn subject((check, judge, language, request): Input) -> Result<Value, Failure> {
    crate::factory::new((
        check,
        judge,
        crate::factory::new((language, NoopInstruments)).languages(),
        NoopInstruments,
    ))
    .validate()
    .validate(request)
}

/// Builds a service + request pair for the `succeeds` table row.
fn input_valid_report() -> Input {
    sample_input(
        Ok(checked_sample(SAMPLE_ROOT)),
        vec![QuerySummary {
            relations: vec![
                RelationName::from(String::from("syntax-tree")),
                RelationName::from(String::from("syntax-child")),
            ],
            operators: vec![OperatorName::Select, OperatorName::Project],
        }],
        Attribution::Unlocated,
        vec![Ok(JudgedQuery {
            steps: StepCount::from(5_u64),
            headings: Vec::new(),
        })],
    )
}

/// Builds a service + request pair for a front-check refusal row.
fn input_check_refusal() -> Input {
    let refusal = CheckError::Invalid {
        span: span(4, 9),
        message: RefusalMessage::from(String::from("bad relation")),
    };
    sample_input(Err(refusal), Vec::new(), Attribution::Unlocated, Vec::new())
}

/// Builds a service + request pair for a judge typed refusal row.
fn input_judge_typed_refusal() -> Input {
    let refusal = CheckError::Invalid {
        span: span(12, 18),
        message: RefusalMessage::from(String::from("column mismatch")),
    };
    sample_input(
        Ok(checked_sample(SAMPLE_ROOT)),
        Vec::new(),
        Attribution::Unlocated,
        vec![Err(PlanError::Refused(refusal))],
    )
}

/// Builds a service + request pair for `UnknownKind` located in a named module.
fn input_unknown_kind_named() -> Input {
    let place = Attribution::Located(located_origin("rules/check.ryoql", 15, 29));
    sample_input(
        Ok(checked_sample(SAMPLE_ROOT)),
        Vec::new(),
        place,
        vec![Err(bogus_unknown_kind())],
    )
}

/// Builds a service + request pair for `UnknownKind` when `locate` answers `Unlocated`.
fn input_unknown_kind_unlocated() -> Input {
    sample_input(
        Ok(checked_sample(SAMPLE_ROOT)),
        Vec::new(),
        Attribution::Unlocated,
        vec![Err(bogus_unknown_kind())],
    )
}

/// Builds a service + request pair for `UnknownKind` located at anonymous root without trace.
fn input_unknown_kind_anonymous_untraced() -> Input {
    let place = Attribution::Located(located_origin(anonymous_source_str(), 5, 11));
    sample_input(
        Ok(checked_sample(SAMPLE_ROOT)),
        Vec::new(),
        place,
        vec![Err(bogus_unknown_kind())],
    )
}

/// Builds a service + request pair for `PlanError::Unplanned`.
fn input_unplanned() -> Input {
    sample_input(
        Ok(checked_sample(SAMPLE_ROOT)),
        Vec::new(),
        Attribution::Unlocated,
        vec![Err(PlanError::Unplanned(PlanLoweringError::UnnamedColumn))],
    )
}

/// Builds a service + request pair for `PlanError::MissingEmit`.
fn input_missing_emit() -> Input {
    sample_input(
        Ok(checked_sample(SAMPLE_ROOT)),
        Vec::new(),
        Attribution::Unlocated,
        vec![Err(PlanError::MissingEmit)],
    )
}

/// Builds a service + request pair for `PlanError::UnplannedPack`.
fn input_unplanned_pack() -> Input {
    sample_input(
        Ok(checked_sample(SAMPLE_ROOT)),
        Vec::new(),
        Attribution::Unlocated,
        vec![Err(PlanError::UnplannedPack(UnplannedPack {
            lines: vec![UnplannedLine {
                alias: PackAlias::from(String::from("pack_a")),
                reason: PlanLoweringError::UnnamedColumn,
            }],
        }))],
    )
}

/// Builds a service + request pair for `PlanError::Admission` with step range `7..12`.
fn input_admission_fault() -> Input {
    let step_span = span(7, 12);
    let origin = Attribution::Located(located_origin("modules/step.ryoql", 7, 12));
    sample_input(
        Ok(checked_sample(SAMPLE_ROOT)),
        Vec::new(),
        Attribution::Unlocated,
        vec![Err(PlanError::Admission {
            step: StepNumber::from(2_usize),
            origin,
            span: step_span,
            fault: OperatorFault::MissingInput,
        })],
    )
}

/// Builds `Word::Succeeds` and `Word::Refuses` rows for the unit case table.
fn success_and_refusal_cases() -> Vec<Case<Input, Value, Failure>> {
    let unknown_reason =
        RefusalMessage::from(String::from("kind `bogus_kind` names no kind of demo"));
    let named_place = Attribution::Located(located_origin("rules/check.ryoql", 15, 29));
    let anon_place = Attribution::Located(located_origin(anonymous_source_str(), 5, 11));
    vec![
        Case {
            name: CaseName(
                "valid query returns summary relations, operators, and judge step count",
            ),
            word: Word::Succeeds,
            input: input_valid_report,
            expect: Expect::Value(ValidateReport {
                relations: vec![
                    RelationName::from(String::from("syntax-tree")),
                    RelationName::from(String::from("syntax-child")),
                ],
                operators: vec![OperatorName::Select, OperatorName::Project],
                steps: StepCount::from(5_u64),
            }),
        },
        Case {
            name: CaseName("front check refusal becomes ValidateError::Refused"),
            word: Word::Refuses,
            input: input_check_refusal,
            expect: Expect::Error(ValidateError::Refused {
                error: RefusedQuery::from(CheckError::Invalid {
                    span: span(4, 9),
                    message: RefusalMessage::from(String::from("bad relation")),
                }),
            }),
        },
        Case {
            name: CaseName("judge typed refusal becomes ValidateError::Refused"),
            word: Word::Refuses,
            input: input_judge_typed_refusal,
            expect: Expect::Error(ValidateError::Refused {
                error: RefusedQuery::from(CheckError::Invalid {
                    span: span(12, 18),
                    message: RefusalMessage::from(String::from("column mismatch")),
                }),
            }),
        },
        Case {
            name: CaseName("unknown kind in named source uses comparison span"),
            word: Word::Refuses,
            input: input_unknown_kind_named,
            expect: Expect::Error(ValidateError::UnknownKind {
                reason: unknown_reason.clone(),
                origin: named_place,
                span: span(15, 29),
            }),
        },
        Case {
            name: CaseName("unknown kind unlocated uses full root byte range"),
            word: Word::Refuses,
            input: input_unknown_kind_unlocated,
            expect: Expect::Error(ValidateError::UnknownKind {
                reason: unknown_reason.clone(),
                origin: Attribution::Unlocated,
                span: whole_sample_span(),
            }),
        },
        Case {
            name: CaseName("unknown kind in anonymous untraced root uses full root byte range"),
            word: Word::Refuses,
            input: input_unknown_kind_anonymous_untraced,
            expect: Expect::Error(ValidateError::UnknownKind {
                reason: unknown_reason,
                origin: anon_place,
                span: whole_sample_span(),
            }),
        },
    ]
}

/// Builds `Word::Fails` rows covering `Unplanned`, `MissingEmit`, `UnplannedPack`, and `Admission`.
fn failure_cases() -> Vec<Case<Input, Value, Failure>> {
    let step_span = span(7, 12);
    let mut admission_error = RefusedQuery::from(CheckError::Invalid {
        span: step_span,
        message: RefusalMessage::from(String::from("step 2: missing input")),
    });
    admission_error.origin = Attribution::Located(located_origin("modules/step.ryoql", 7, 12));

    vec![
        Case {
            name: CaseName("unplanned lowering error becomes Uncompilable over full root"),
            word: Word::Fails,
            input: input_unplanned,
            expect: Expect::Error(ValidateError::Uncompilable {
                error: RefusedQuery::from(CheckError::Invalid {
                    span: whole_sample_span(),
                    message: RefusalMessage::from(String::from(
                        "unplanned query computed column without a name",
                    )),
                }),
            }),
        },
        Case {
            name: CaseName("missing emit becomes Uncompilable over full root"),
            word: Word::Fails,
            input: input_missing_emit,
            expect: Expect::Error(ValidateError::Uncompilable {
                error: RefusedQuery::from(CheckError::Invalid {
                    span: whole_sample_span(),
                    message: RefusalMessage::from(String::from("missing query emit")),
                }),
            }),
        },
        Case {
            name: CaseName("unplanned pack becomes Uncompilable over full root"),
            word: Word::Fails,
            input: input_unplanned_pack,
            expect: Expect::Error(ValidateError::Uncompilable {
                error: RefusedQuery::from(CheckError::Invalid {
                    span: whole_sample_span(),
                    message: RefusalMessage::from(String::from(
                        "unplanned pack_a computed column without a name",
                    )),
                }),
            }),
        },
        Case {
            name: CaseName("admission fault preserves message, module origin, and span 7..12"),
            word: Word::Fails,
            input: input_admission_fault,
            expect: Expect::Error(ValidateError::Uncompilable {
                error: admission_error,
            }),
        },
    ]
}

/// Verifies `AB` and `BA` ordering isolation on one shared service instance.
fn assert_ab_and_ba_order(root_a: &str, root_b: &str, checked_b: &CheckedQuery) {
    let refusal_a = CheckError::Invalid {
        span: span(0, 5),
        message: RefusalMessage::from(String::from("refused A")),
    };

    for order in [["A", "B"], ["B", "A"]] {
        let log = CallLog::default();
        let check = CheckFake::by_root(
            Some(log.clone()),
            vec![
                RootAnswer::new(QueryText::from(root_a.to_owned()), Err(refusal_a.clone())),
                RootAnswer::new(QueryText::from(root_b.to_owned()), Ok(checked_b.clone())),
            ],
            vec![QuerySummary {
                relations: vec![RelationName::from(String::from("syntax-tree"))],
                operators: vec![OperatorName::Select],
            }],
            Attribution::Unlocated,
        );
        let judge = JudgeFake::scripted(
            Some(log.clone()),
            vec![Ok(JudgedQuery {
                steps: StepCount::from(3_u64),
                headings: Vec::new(),
            })],
        )
        .into_fake();
        let language =
            ScriptedLanguage::new(KindVocabularies(Vec::new()), Vec::new(), Some(log.clone()));
        let service = crate::factory::new((
            check,
            judge,
            crate::factory::new((language, NoopInstruments)).languages(),
            NoopInstruments,
        ))
        .validate();

        for tag in order {
            log.clear();
            if tag == "A" {
                let err = service
                    .validate(plain_request(root_a))
                    .expect_err("request A is refused");
                assert_eq!(
                    err,
                    ValidateError::Refused {
                        error: RefusedQuery::from(refusal_a.clone()),
                    }
                );
                assert_eq!(
                    log.snapshot(),
                    [CallStep::Kinds, CallStep::Connections, CallStep::Check]
                );
            } else {
                let report = service
                    .validate(plain_request(root_b))
                    .expect("request B succeeds");
                assert_eq!(report.steps, StepCount::from(3_u64));
                assert_eq!(
                    log.snapshot(),
                    [
                        CallStep::Kinds,
                        CallStep::Connections,
                        CallStep::Check,
                        CallStep::Judge,
                        CallStep::Summary,
                    ]
                );
            }
        }
    }
}

#[test]
fn succeeds() {
    let cases = success_and_refusal_cases();
    run(&cases, Word::Succeeds, subject);

    let checked = checked_sample(SAMPLE_ROOT);
    let kinds = KindVocabularies(vec![KindVocabulary {
        language: LanguageName::from(String::from("demo")),
        kinds: vec![KindWord::from(String::from("function_item"))],
        fields: Vec::new(),
        fixed: Vec::new(),
    }]);
    let scripted_check = CheckFake::scripted(
        None,
        vec![Ok(checked.clone())],
        vec![QuerySummary {
            relations: vec![RelationName::from(String::from("syntax-tree"))],
            operators: vec![OperatorName::Select],
        }],
        Attribution::Unlocated,
    );
    let asked = scripted_check.asked();
    let scripted_judge = JudgeFake::scripted(
        None,
        vec![Ok(JudgedQuery {
            steps: StepCount::from(4_u64),
            headings: Vec::new(),
        })],
    );
    let observed = scripted_judge.observed();
    let language = ScriptedLanguage::new(kinds.clone(), Vec::new(), None);
    let service = crate::factory::new((
        scripted_check.into_fake(),
        scripted_judge.into_fake(),
        crate::factory::new((language, NoopInstruments)).languages(),
        NoopInstruments,
    ))
    .validate();

    let observation = BoundObservationInput {
        name: ObservationBindingName::from(String::from("obs")),
        columns: vec![ObservationColumn {
            name: ColumnName::from(String::from("file")),
            kind: CellKind::File,
        }],
        scope: StepScope::PerFile,
    };
    let explicit_schema = ryo_ryoql::NamedRelationSchema {
        name: RelationName::from(String::from("declared")),
        columns: vec![ShapeColumn {
            name: ColumnName::from(String::from("site")),
            kind: CellKind::Span,
        }],
    };
    let report = service
        .validate(ValidateRequest {
            observations: vec![observation.clone()],
            text: query_from(SAMPLE_ROOT),
            named: vec![explicit_schema.clone()],
            hosted: Vec::new(),
        })
        .expect("observed request succeeds");
    assert_eq!(report.steps, StepCount::from(4_u64));
    assert_eq!(
        report.relations,
        vec![RelationName::from(String::from("syntax-tree"))]
    );
    assert_eq!(report.operators, vec![OperatorName::Select]);

    let captured_requests = asked.lock().unwrap_or_else(PoisonError::into_inner);
    assert_eq!(captured_requests.len(), 1);
    assert_eq!(captured_requests[0].observations, vec![observation]);
    assert_eq!(captured_requests[0].named, vec![explicit_schema]);
    drop(captured_requests);

    let seen_judge = observed.lock().unwrap_or_else(PoisonError::into_inner);
    assert_eq!(seen_judge.len(), 1);
    assert_eq!(*seen_judge[0].checked(), checked);
    assert_eq!(*seen_judge[0].kinds(), kinds);
}

#[test]
fn refuses() {
    let cases = success_and_refusal_cases();
    run(&cases, Word::Refuses, subject);

    let origin = traced_origin();
    let traced_anon = QueryOrigin {
        source_id: QuerySourceId::from(QueryView::from(anonymous_source_str())),
        span: origin.span,
        trace: origin.trace,
    };
    let input = sample_input(
        Ok(checked_sample(SAMPLE_ROOT)),
        Vec::new(),
        Attribution::Located(traced_anon.clone()),
        vec![Err(bogus_unknown_kind())],
    );
    let error = subject(input).expect_err("traced unknown kind is refused");
    assert!(matches!(
        &error,
        ValidateError::UnknownKind { span, origin: Attribution::Located(found), .. }
            if *span == traced_anon.span && *found == traced_anon
    ));
    let expected_suffix = format!(
        " in query source `{}` at byte {}",
        anonymous_source_str(),
        usize::from(traced_anon.span.start)
    );
    assert_eq!(error.to_string().matches(&expected_suffix).count(), 1);
}

#[test]
fn fails() {
    let cases = failure_cases();
    run(&cases, Word::Fails, subject);
}

#[test]
fn no_language_linked_asks_no_kind() {
    let kind_query = "let nodes = select id, kind from \"syntax-tree\" where kind = \"unlinked_kind_word\";\nemit nodes subject id key(id);";
    let log = CallLog::default();
    let check = CheckFake::in_memory_with_log(Some(log.clone()));
    let scripted_judge = JudgeFake::in_memory_with_log(Some(log.clone()));
    let observed = scripted_judge.observed();
    let language =
        ScriptedLanguage::new(KindVocabularies(Vec::new()), Vec::new(), Some(log.clone()));
    let service = crate::factory::new((
        check,
        scripted_judge.into_fake(),
        crate::factory::new((language, NoopInstruments)).languages(),
        NoopInstruments,
    ))
    .validate();

    let report = service
        .validate(plain_request(kind_query))
        .expect("empty vocabularies accept a query comparing any syntax kind");
    assert!(u64::from(report.steps) > 0);
    assert_eq!(
        report.relations,
        vec![RelationName::from(String::from("syntax-tree"))]
    );
    assert_eq!(report.operators, vec![OperatorName::Select]);
    assert_eq!(
        log.snapshot(),
        [
            CallStep::Kinds,
            CallStep::Connections,
            CallStep::Check,
            CallStep::Judge,
            CallStep::Summary,
        ]
    );

    let seen = observed.lock().unwrap_or_else(PoisonError::into_inner);
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].kinds().0, Vec::new());
    drop(seen);

    let real_validator = crate::factory::new((
        crate::factory::new((real_check_service(), NoopInstruments)).check(),
        crate::factory::new((real_lower_service(), NoopInstruments)).judge(),
        crate::factory::new((
            ScriptedLanguage::new(KindVocabularies(Vec::new()), Vec::new(), None),
            NoopInstruments,
        ))
        .languages(),
        NoopInstruments,
    ))
    .validate();
    let real_report = real_validator
        .validate(plain_request(kind_query))
        .expect("real adapters accept kind comparison when no language is linked");
    assert!(u64::from(real_report.steps) > 0);
}

#[test]
fn each_collaborator_is_crossed_once_per_request() {
    let root_a = "let a = select id from \"syntax-tree\";\nemit a subject id key(id);";
    let root_b = "let b = select id, kind from \"syntax-tree\";\nemit b subject id key(id);";
    let checked_b = checked_sample(root_b);
    assert_ab_and_ba_order(root_a, root_b, &checked_b);

    let log_unknown = CallLog::default();
    let check_unknown = CheckFake::scripted(
        Some(log_unknown.clone()),
        vec![Ok(checked_b.clone())],
        Vec::new(),
        Attribution::Unlocated,
    )
    .into_fake();
    let judge_unknown =
        JudgeFake::scripted(Some(log_unknown.clone()), vec![Err(bogus_unknown_kind())]).into_fake();
    let lang_unknown = ScriptedLanguage::new(
        KindVocabularies(Vec::new()),
        Vec::new(),
        Some(log_unknown.clone()),
    );
    let svc_unknown = crate::factory::new((
        check_unknown,
        judge_unknown,
        crate::factory::new((lang_unknown, NoopInstruments)).languages(),
        NoopInstruments,
    ))
    .validate();
    let unknown_err = svc_unknown
        .validate(plain_request(root_b))
        .expect_err("unknown kind refusal");
    assert!(matches!(unknown_err, ValidateError::UnknownKind { .. }));
    assert_eq!(
        log_unknown.snapshot(),
        [
            CallStep::Kinds,
            CallStep::Connections,
            CallStep::Check,
            CallStep::Judge,
            CallStep::Locate,
        ]
    );

    let log_other = CallLog::default();
    let check_other = CheckFake::scripted(
        Some(log_other.clone()),
        vec![Ok(checked_b)],
        Vec::new(),
        Attribution::Unlocated,
    )
    .into_fake();
    let judge_other =
        JudgeFake::scripted(Some(log_other.clone()), vec![Err(PlanError::MissingEmit)]).into_fake();
    let lang_other = ScriptedLanguage::new(
        KindVocabularies(Vec::new()),
        Vec::new(),
        Some(log_other.clone()),
    );
    let svc_other = crate::factory::new((
        check_other,
        judge_other,
        crate::factory::new((lang_other, NoopInstruments)).languages(),
        NoopInstruments,
    ))
    .validate();
    let other_err = svc_other
        .validate(plain_request(root_b))
        .expect_err("missing emit refusal");
    assert!(matches!(other_err, ValidateError::Uncompilable { .. }));
    assert_eq!(
        log_other.snapshot(),
        [
            CallStep::Kinds,
            CallStep::Connections,
            CallStep::Check,
            CallStep::Judge,
        ]
    );
}

#[test]
fn front_refusal_skips_judge() {
    let log = CallLog::default();
    let refusal = CheckError::ObservationInputs {
        message: RefusalMessage::from(String::from("duplicate observation binding")),
    };
    let scripted_check = CheckFake::scripted(
        Some(log.clone()),
        vec![Err(refusal.clone())],
        Vec::new(),
        Attribution::Unlocated,
    );
    let located = scripted_check.located();
    let scripted_judge = JudgeFake::scripted(Some(log.clone()), Vec::new());
    let observed = scripted_judge.observed();
    let language =
        ScriptedLanguage::new(KindVocabularies(Vec::new()), Vec::new(), Some(log.clone()));
    let service = crate::factory::new((
        scripted_check.into_fake(),
        scripted_judge.into_fake(),
        crate::factory::new((language, NoopInstruments)).languages(),
        NoopInstruments,
    ))
    .validate();

    let err = service
        .validate(plain_request(SAMPLE_ROOT))
        .expect_err("front refusal stops before judge");
    assert_eq!(
        err,
        ValidateError::Refused {
            error: RefusedQuery::from(refusal),
        }
    );
    assert_eq!(
        observed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len(),
        0
    );
    assert_eq!(
        *located.lock().unwrap_or_else(PoisonError::into_inner),
        Count::from(0_usize)
    );
    assert_eq!(
        log.snapshot(),
        [CallStep::Kinds, CallStep::Connections, CallStep::Check]
    );
}

#[test]
fn judge_refusal_skips_summary() {
    let log = CallLog::default();
    let typed_refusal = CheckError::Invalid {
        span: span(6, 14),
        message: RefusalMessage::from(String::from("incompatible join keys")),
    };
    let check = CheckFake::scripted(
        Some(log.clone()),
        vec![Ok(checked_sample(SAMPLE_ROOT))],
        Vec::new(),
        Attribution::Unlocated,
    )
    .into_fake();
    let judge = JudgeFake::scripted(
        Some(log.clone()),
        vec![Err(PlanError::Refused(typed_refusal.clone()))],
    )
    .into_fake();
    let language =
        ScriptedLanguage::new(KindVocabularies(Vec::new()), Vec::new(), Some(log.clone()));
    let service = crate::factory::new((
        check,
        judge,
        crate::factory::new((language, NoopInstruments)).languages(),
        NoopInstruments,
    ))
    .validate();

    let err = service
        .validate(plain_request(SAMPLE_ROOT))
        .expect_err("typed judge refusal skips summary");
    assert_eq!(
        err,
        ValidateError::Refused {
            error: RefusedQuery::from(typed_refusal),
        }
    );
    assert_eq!(
        log.snapshot(),
        [
            CallStep::Kinds,
            CallStep::Connections,
            CallStep::Check,
            CallStep::Judge,
        ]
    );
}

#[test]
fn validate_reports_each_verdict() {
    let ok = subject(input_valid_report()).expect("valid verdict");
    assert_eq!(ok.steps, StepCount::from(5_u64));
    assert_eq!(ok.relations.len(), 2);
    assert_eq!(ok.operators.len(), 2);

    let refused = subject(input_check_refusal()).expect_err("refused verdict");
    assert!(matches!(refused, ValidateError::Refused { .. }));

    let uncompilable = subject(input_missing_emit()).expect_err("uncompilable verdict");
    assert!(matches!(
        &uncompilable,
        ValidateError::Uncompilable { error } if error.span == whole_sample_span()
    ));

    let unknown = subject(input_unknown_kind_named()).expect_err("unknown kind verdict");
    assert!(matches!(
        &unknown,
        ValidateError::UnknownKind {
            span: found_span,
            origin: Attribution::Located(_),
            ..
        } if *found_span == span(15, 29)
    ));
}

#[test]
fn validator_debug_hides_injected_collaborators() {
    let service = crate::factory::new((
        CheckFake::in_memory(),
        JudgeFake::in_memory(),
        crate::factory::new((
            ScriptedLanguage::new(KindVocabularies(Vec::new()), Vec::new(), None),
            NoopInstruments,
        ))
        .languages(),
        NoopInstruments,
    ))
    .validate();
    let svc_debug = format!("{service:?}");
    assert_eq!(svc_debug, "ValidateUseCaseImpl { .. }");
    let report = service
        .validate(plain_request(SAMPLE_ROOT))
        .expect("validator accepts sample query");
    assert!(u64::from(report.steps) > 0);
}

/// A fixture supplies the same declaration without a language connection.
struct FixedDeclarations;

impl ValidationLanguagesServicePort for FixedDeclarations {
    type Instruments = NoopInstruments;

    fn kind_vocabularies(&self) -> KindVocabularies {
        KindVocabularies(Vec::new())
    }

    fn declarations(
        &self,
        mut explicit: Vec<ryo_ryoql::NamedRelationSchema>,
    ) -> Vec<ryo_ryoql::NamedRelationSchema> {
        let schema = named_schema("inventory", &[("file", CellKind::File)]);
        if !explicit.iter().any(|item| item.name == schema.name) {
            explicit.push(schema);
        }
        explicit
    }
}

#[test]
fn validator_accepts_interchangeable_declaration_sources() {
    fn exercise(
        language: impl ValidationLanguagesServicePort<Instruments = NoopInstruments>,
    ) -> (ValidateReport, ValidateError) {
        let validator = crate::factory::new((
            crate::factory::new((real_check_service(), NoopInstruments)).check(),
            crate::factory::new((real_lower_service(), NoopInstruments)).judge(),
            language,
            NoopInstruments,
        ))
        .validate();
        let mut request = plain_request(
            r#"let rows = select file from "inventory"; emit rows subject file key(file);"#,
        );
        let report = validator.validate(request.clone()).expect("linked column");
        assert_eq!(
            report.relations,
            vec![RelationName::from("inventory".to_owned())]
        );

        // An explicit schema shadows the linked one, so the same query must now fail.
        request.named.push(named_schema(
            "inventory",
            &[("replacement", CellKind::File)],
        ));
        let error = validator.validate(request).expect_err("shadowed column");
        assert!(matches!(error, ValidateError::Refused { .. }));
        (report, error)
    }

    static COLUMNS: LazyLock<[FileColumn; 1]> =
        LazyLock::new(|| [file_col("file", CellKind::File)]);
    static DECLARATIONS: LazyLock<[FileRelation; 1]> =
        LazyLock::new(|| [file_rel("inventory", &*COLUMNS)]);
    let linked = crate::factory::new((
        ScriptedLanguage::new(
            KindVocabularies(Vec::new()),
            vec![connection_declaring("demo", &*DECLARATIONS)],
            None,
        ),
        NoopInstruments,
    ))
    .languages();
    assert_eq!(exercise(linked), exercise(FixedDeclarations));
}

#[test]
fn duplicate_named_declarations_resolve_first_match() {
    static FIRST_SHARED: LazyLock<[FileColumn; 2]> = LazyLock::new(|| {
        [
            file_col("file", CellKind::File),
            file_col("linked_col", CellKind::Symbol),
        ]
    });
    static FIRST_DUP: LazyLock<[FileColumn; 2]> = LazyLock::new(|| {
        [
            file_col("file", CellKind::File),
            file_col("alpha_only", CellKind::Node),
        ]
    });
    static FIRST_DECLS: LazyLock<[FileRelation; 2]> = LazyLock::new(|| {
        [
            file_rel("shared", &*FIRST_SHARED),
            file_rel("linked_dup", &*FIRST_DUP),
        ]
    });
    static SECOND_DUP: LazyLock<[FileColumn; 2]> = LazyLock::new(|| {
        [
            file_col("file", CellKind::File),
            file_col("beta_only", CellKind::Number),
        ]
    });
    static SECOND_DECLS: LazyLock<[FileRelation; 1]> =
        LazyLock::new(|| [file_rel("linked_dup", &*SECOND_DUP)]);

    let explicit_shared = named_schema(
        "shared",
        &[
            ("file", CellKind::File),
            ("explicit_only", CellKind::Number),
        ],
    );
    let validator = crate::factory::new((
        crate::factory::new((real_check_service(), NoopInstruments)).check(),
        crate::factory::new((real_lower_service(), NoopInstruments)).judge(),
        crate::factory::new((
            ScriptedLanguage::new(
                KindVocabularies(Vec::new()),
                vec![
                    connection_declaring("alpha", &*FIRST_DECLS),
                    connection_declaring("beta", &*SECOND_DECLS),
                ],
                None,
            ),
            NoopInstruments,
        ))
        .languages(),
        NoopInstruments,
    ))
    .validate();

    let explicit_wins = validator.validate(ValidateRequest {
        observations: Vec::new(),
        text: query_from("let rows = select file, explicit_only from \"shared\";\nemit rows subject file key(file);"),
        hosted: Vec::new(),
        named: vec![explicit_shared.clone()],
    });
    let explicit_report =
        explicit_wins.unwrap_or_else(|err| panic!("explicit wins over linked: {err:?}"));
    assert!(
        !explicit_report.operators.is_empty(),
        "explicit-wins validated query must report operators"
    );

    let linked_shadowed = validator.validate(ValidateRequest {
        observations: Vec::new(),
        text: query_from("let rows = select file, linked_col from \"shared\";\nemit rows subject file key(file);"),
        hosted: Vec::new(),
        named: vec![explicit_shared],
    });
    assert!(matches!(
        linked_shadowed,
        Err(ValidateError::Refused { .. })
    ));

    let earlier_linked_wins = validator.validate(plain_request(
        "let rows = select file, alpha_only from \"linked_dup\";\nemit rows subject file key(file);",
    ));
    let earlier_report =
        earlier_linked_wins.unwrap_or_else(|err| panic!("earlier linked wins: {err:?}"));
    assert!(
        !earlier_report.operators.is_empty(),
        "earlier-linked-wins validated query must report operators"
    );

    let later_linked_shadowed = validator.validate(plain_request(
        "let rows = select file, beta_only from \"linked_dup\";\nemit rows subject file key(file);",
    ));
    assert!(matches!(
        later_linked_shadowed,
        Err(ValidateError::Refused { .. })
    ));
}

#[test]
fn multi_language_unknown_kind_lists_all_languages() {
    let vocab = |lang: &str, kind: &str| KindVocabulary {
        language: LanguageName::from(lang.to_owned()),
        kinds: vec![KindWord::from(kind.to_owned())],
        fields: Vec::new(),
        fixed: Vec::new(),
    };
    let expected = KindVocabularies(vec![
        vocab("alpha", "alpha_def"),
        vocab("beta", "beta_item"),
        vocab("gamma", "gamma_decl"),
    ]);
    let resolver = crate::factory::new((
        ScriptedLanguage::new(expected.clone(), Vec::new(), None),
        NoopInstruments,
    ))
    .languages();
    assert_eq!(resolver.kind_vocabularies(), expected);
    let validator = crate::factory::new((
        crate::factory::new((real_check_service(), NoopInstruments)).check(),
        crate::factory::new((real_lower_service(), NoopInstruments)).judge(),
        resolver,
        NoopInstruments,
    ))
    .validate();
    let accepted = validator
        .validate(plain_request(
            "let nodes = select id, kind from \"syntax-tree\" where kind = \"beta_item\";\nemit nodes subject id key(id);",
        ))
        .expect("kind known to one linked language passes");
    assert!(u64::from(accepted.steps) > 0);
    let err = validator
        .validate(plain_request(
            "let nodes = select id, kind from \"syntax-tree\" where kind = \"bogus_kind\";\nemit nodes subject id key(id);",
        ))
        .expect_err("absent kind fails across all linked languages");
    assert_eq!(
        err.to_string(),
        "kind `bogus_kind` names no kind of alpha, beta, gamma"
    );
}

#[test]
fn empty_root_is_rejected_and_zero_span_observation_refusal_is_preserved() {
    assert_eq!(
        RyoQlQuery::try_from(QueryView::from("")),
        Err(QueryBundleError::BlankQuery)
    );
    let input = sample_input(
        Err(CheckError::ObservationInputs {
            message: RefusalMessage::from(String::from("empty observation schema")),
        }),
        Vec::new(),
        Attribution::Unlocated,
        Vec::new(),
    );
    let err = subject(input).expect_err("observation input refusal must preserve 0..0 span");
    assert_eq!(
        err,
        ValidateError::Refused {
            error: RefusedQuery::from(CheckError::ObservationInputs {
                message: RefusalMessage::from(String::from("empty observation schema")),
            }),
        }
    );
    if let ValidateError::Refused { error } = &err {
        assert_eq!(error.span, span(0, 0));
    }
    assert_eq!(err.to_string(), "empty observation schema");
}

#[test]
fn attributed_origin_skips_unlocated_and_anonymous_untraced() {
    assert!(AttributedOrigin::from(&Attribution::Unlocated).0.is_none());

    let anon = Attribution::Located(located_origin(anonymous_source_str(), 2, 6));
    assert!(AttributedOrigin::from(&anon).0.is_none());

    let named = Attribution::Located(located_origin("rules/a.ryoql", 4, 9));
    assert!(AttributedOrigin::from(&named).0.is_some());
}

#[test]
fn display_formats_syntax_unknown_relation_invalid_and_unknown_kind() {
    let syntax_unlocated = ValidateError::Refused {
        error: RefusedQuery::from(CheckError::Syntax {
            span: span(4, 9),
            message: RefusalMessage::from(String::from("unexpected token")),
        }),
    };
    assert_eq!(syntax_unlocated.to_string(), "unexpected token at byte 4");

    let syntax_located = ValidateError::Refused {
        error: RefusedQuery::from(CheckError::Located {
            origin: located_origin("rules/a.ryoql", 4, 9),
            error: Box::new(CheckError::Syntax {
                span: span(4, 9),
                message: RefusalMessage::from(String::from("unexpected token")),
            }),
        }),
    };
    assert_eq!(
        syntax_located.to_string(),
        "unexpected token in query source `rules/a.ryoql` at byte 4"
    );

    let unknown_rel_unlocated = ValidateError::Refused {
        error: RefusedQuery::from(CheckError::UnknownRelation {
            name: RelationName::from(String::from("missing")),
            span: span(10, 19),
        }),
    };
    assert_eq!(
        unknown_rel_unlocated.to_string(),
        "no relation named `missing`"
    );

    let unknown_rel_located = ValidateError::Refused {
        error: RefusedQuery::from(CheckError::Located {
            origin: located_origin("rules/a.ryoql", 10, 19),
            error: Box::new(CheckError::UnknownRelation {
                name: RelationName::from(String::from("missing")),
                span: span(10, 19),
            }),
        }),
    };
    assert_eq!(
        unknown_rel_located.to_string(),
        "no relation named `missing` in query source `rules/a.ryoql` at byte 10"
    );

    let mut named_refused = RefusedQuery::from(CheckError::Invalid {
        span: span(4, 9),
        message: RefusalMessage::from(String::from("bad relation")),
    });
    named_refused.origin = Attribution::Located(located_origin("rules/a.ryoql", 4, 9));
    assert_eq!(
        ValidateError::Refused {
            error: named_refused,
        }
        .to_string(),
        "bad relation in query source `rules/a.ryoql` at byte 4"
    );

    assert_eq!(
        ValidateError::UnknownKind {
            reason: RefusalMessage::from(String::from("unknown kind")),
            origin: Attribution::Unlocated,
            span: span(0, 10),
        }
        .to_string(),
        "unknown kind"
    );
    assert_eq!(
        ValidateError::UnknownKind {
            reason: RefusalMessage::from(String::from("unknown kind")),
            origin: Attribution::Located(located_origin(anonymous_source_str(), 2, 6)),
            span: span(0, 10),
        }
        .to_string(),
        "unknown kind"
    );
}
