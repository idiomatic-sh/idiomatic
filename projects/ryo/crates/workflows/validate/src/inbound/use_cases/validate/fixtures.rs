//! Behavioral and table-driven proofs for the public validation workflow.
use super::constants::ANONYMOUS_SOURCE;
use super::errors::ValidateError;
use super::interface::ValidateUseCase as _;
use super::types::{ValidateReport, ValidateRequest};
use crate::domain::validation_languages::service_test::{DeclaringWalk, StubProject};
use crate::outbound::check::fixtures::fake;
use crate::outbound::check::fixtures::fake::{CallLog, CallStep, CheckFake, NoopInstruments};
use crate::outbound::judge::fixtures::fake::JudgeFake;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::{FilePath, ProjectEntries};
use ryo_language::connection::concepts::language_port::errors::LanguageError;
use ryo_language::connection::concepts::language_port::interface::LanguagePortServicePort;
use ryo_language::connection::concepts::language_port::types::{
    ManifestReading, ProjectAnswer, ProjectToRead,
};
use ryo_language::connection::concepts::project_rows::types::ProjectFileRows;
use ryo_language::connection::concepts::vocabulary::types::{LinkedNames, UnknownReasons};
use ryo_language::connection::types::LanguageConnection;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::operator_catalog::types::OperatorName;
use ryo_operators::run::types::StepCount;
use ryo_operators::steps::types::StepNumber;
use ryo_plan::lower::errors::{
    PackAlias, PlanError, PlanLoweringError, UnknownKind, UnplannedLine, UnplannedPack,
};
use ryo_plan::lower::types::JudgedQuery;
use ryo_relations::description::types::{KindVocabularies, KindWord, LanguageName, RelationName};
use ryo_ryoql::check::errors::CheckError;
use ryo_ryoql::check::interface::CheckServicePort as _;
use ryo_ryoql::check::types::{CheckedQuery, QueryRequest, QuerySummary};
use ryo_ryoql::query_tokens::types::{
    Attribution, ByteOffset, QueryOrigin, QuerySourceId, QuerySpan, QueryTrace, QueryView,
    RefusalMessage,
};
use ryo_ryoql::ryo_ql_syntax::schema::{
    QueryBundle, QueryModuleCatalog, QueryModuleSource, RyoQlQuery,
};
use ryo_ryoql::ryo_ql_syntax::types::QueryModuleText;

pub(crate) mod contract;

pub(super) fn span(start: usize, end: usize) -> QuerySpan {
    QuerySpan {
        start: ByteOffset::from(start),
        end: ByteOffset::from(end),
    }
}

pub(super) fn located_origin(source: &str, start: usize, end: usize) -> QueryOrigin {
    QueryOrigin {
        source_id: QuerySourceId::from(QueryView::from(source)),
        span: span(start, end),
        trace: QueryTrace::from(Vec::new()),
    }
}

pub(crate) struct ScriptedLanguage {
    kinds: KindVocabularies,
    connections: Vec<LanguageConnection<DeclaringWalk, StubProject>>,
    log: Option<CallLog>,
}

impl ScriptedLanguage {
    pub(super) const fn new(
        kinds: KindVocabularies,
        connections: Vec<LanguageConnection<DeclaringWalk, StubProject>>,
        log: Option<CallLog>,
    ) -> Self {
        Self {
            kinds,
            connections,
            log,
        }
    }
}

impl LanguagePortServicePort for ScriptedLanguage {
    type Walk = DeclaringWalk;
    type Project = StubProject;
    type Instruments = NoopInstruments;
    fn kind_vocabularies(&self) -> KindVocabularies {
        if let Some(entries) = &self.log {
            entries.push(CallStep::Kinds);
        }
        self.kinds.clone()
    }
    fn connections(&self) -> &[LanguageConnection<DeclaringWalk, StubProject>] {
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
        _: &mut ProjectFileRows,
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
pub(super) const SAMPLE_ROOT: &str =
    "let nodes = select id, kind from \"syntax-tree\";\nemit nodes subject id key(id);";

/// Case input type for table-driven `CASES`.
pub(super) type ScriptedInput = (CheckFake, JudgeFake, ScriptedLanguage, ValidateRequest);
/// Returns the anonymous standalone source id as UTF-8 text.
pub(super) fn anonymous_source_str() -> &'static str {
    std::str::from_utf8(ANONYMOUS_SOURCE).expect("anonymous source id is UTF-8")
}

/// Builds a `RyoQlQuery` from raw source text.
pub(super) fn query_from(source: &str) -> RyoQlQuery {
    RyoQlQuery::try_from(QueryView::from(source)).expect("test query text parses")
}

/// Builds a `ValidateRequest` with only root query text.
pub(super) fn plain_request(source: &str) -> ValidateRequest {
    ValidateRequest {
        observations: Vec::new(),
        text: query_from(source),
        named: Vec::new(),
        hosted: Vec::new(),
    }
}

/// Builds a real `CheckedQuery` for a simple valid query.
pub(super) fn checked_sample(source: &str) -> CheckedQuery {
    fake::real_check_service()
        .check(QueryRequest {
            text: query_from(source),
            hosted: Vec::new(),
            observations: Vec::new(),
            named: Vec::new(),
        })
        .expect("sample query passes front check")
}

/// Returns the whole root byte span for [`SAMPLE_ROOT`].
pub(super) fn whole_sample_span() -> QuerySpan {
    QuerySpan {
        start: ByteOffset::from(0_usize),
        end: ByteOffset::from(SAMPLE_ROOT.len()),
    }
}

/// Builds a non-empty `QueryTrace` by locating a kind comparison inside an imported module.
pub(super) fn traced_origin() -> QueryOrigin {
    let module = QueryModuleSource::try_from(QueryModuleText {
        id: QueryView::from("helpers/kind"),
        text: QueryView::from(
            "output relation<id: node, kind: symbol>;\nlet n = select id, kind from \"syntax-tree\" where kind = \"bogus_kind\";\nreturn n;",
        ),
    })
    .expect("fragment module builds");
    let catalog = QueryModuleCatalog::try_from(vec![module]).expect("module catalog builds");
    let root_text =
        "import find from \"helpers/kind\";\nlet out = find();\nemit out subject id key(id);";
    let bundle = RyoQlQuery::try_from(QueryBundle {
        id: QueryView::from(anonymous_source_str()),
        text: QueryView::from(root_text),
        catalog: &catalog,
    })
    .expect("bundled query builds");
    let service = fake::real_check_service();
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
pub(super) fn sample_input(
    check_answer: Result<CheckedQuery, CheckError>,
    summaries: Vec<QuerySummary>,
    place: Attribution,
    judge_answers: Vec<Result<JudgedQuery, PlanError>>,
) -> ScriptedInput {
    let check = CheckFake::scripted(None, vec![check_answer], summaries, place).into_fake();
    let judge = JudgeFake::scripted(None, judge_answers).into_fake();
    let language = ScriptedLanguage::new(KindVocabularies(Vec::new()), Vec::new(), None);
    (check, judge, language, plain_request(SAMPLE_ROOT))
}

/// Builds a standard `UnknownKind` plan error for `"bogus_kind"`.
pub(super) fn bogus_unknown_kind() -> PlanError {
    PlanError::UnknownKind(UnknownKind {
        word: KindWord::from(String::from("bogus_kind")),
        languages: vec![LanguageName::from(String::from("demo"))],
    })
}

/// Runs one table case against `ValidateUseCase::validate`.
pub(super) fn scripted(
    (check, judge, language, request): ScriptedInput,
) -> Result<ValidateReport, ValidateError> {
    crate::inbound::use_cases::validate::factory::new(
        check,
        judge,
        crate::domain::validation_languages::factory::new(language, NoopInstruments),
        NoopInstruments,
    )
    .validate(request)
}

/// Builds a service + request pair for the `succeeds` table row.
pub(super) fn input_valid_report() -> ScriptedInput {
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
pub(super) fn input_check_refusal() -> ScriptedInput {
    let refusal = CheckError::Invalid {
        span: span(4, 9),
        message: RefusalMessage::from(String::from("bad relation")),
    };
    sample_input(Err(refusal), Vec::new(), Attribution::Unlocated, Vec::new())
}

/// Builds a service + request pair for a judge typed refusal row.
pub(super) fn input_judge_typed_refusal() -> ScriptedInput {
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
pub(super) fn input_unknown_kind_named() -> ScriptedInput {
    let place = Attribution::Located(located_origin("rules/check.ryoql", 15, 29));
    sample_input(
        Ok(checked_sample(SAMPLE_ROOT)),
        Vec::new(),
        place,
        vec![Err(bogus_unknown_kind())],
    )
}

/// Builds a service + request pair for `UnknownKind` when `locate` answers `Unlocated`.
pub(super) fn input_unknown_kind_unlocated() -> ScriptedInput {
    sample_input(
        Ok(checked_sample(SAMPLE_ROOT)),
        Vec::new(),
        Attribution::Unlocated,
        vec![Err(bogus_unknown_kind())],
    )
}

/// Builds a service + request pair for `UnknownKind` located at anonymous root without trace.
pub(super) fn input_unknown_kind_anonymous_untraced() -> ScriptedInput {
    let place = Attribution::Located(located_origin(anonymous_source_str(), 5, 11));
    sample_input(
        Ok(checked_sample(SAMPLE_ROOT)),
        Vec::new(),
        place,
        vec![Err(bogus_unknown_kind())],
    )
}

/// Builds a service + request pair for `PlanError::Unplanned`.
pub(super) fn input_unplanned() -> ScriptedInput {
    sample_input(
        Ok(checked_sample(SAMPLE_ROOT)),
        Vec::new(),
        Attribution::Unlocated,
        vec![Err(PlanError::Unplanned(PlanLoweringError::UnnamedColumn))],
    )
}

/// Builds a service + request pair for `PlanError::MissingEmit`.
pub(super) fn input_missing_emit() -> ScriptedInput {
    sample_input(
        Ok(checked_sample(SAMPLE_ROOT)),
        Vec::new(),
        Attribution::Unlocated,
        vec![Err(PlanError::MissingEmit)],
    )
}

/// Builds a service + request pair for `PlanError::UnplannedPack`.
pub(super) fn input_unplanned_pack() -> ScriptedInput {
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
pub(super) fn input_admission_fault() -> ScriptedInput {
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
