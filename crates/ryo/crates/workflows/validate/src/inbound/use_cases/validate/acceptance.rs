//! Acceptance steps for the `validate` feature, driving [`ValidateUseCaseImpl`] over local fakes.

#![expect(
    clippy::expect_used,
    clippy::panic,
    clippy::needless_pass_by_value,
    reason = "cucumber step functions receive owned expression captures and assert acceptance expectations"
)]

use super::Behavior;
use cucumber::{given, then, when};
use instrumentation::{Instruments, MeasurementCount, OutcomeName, PointName};
use ryo_language::LanguagePort;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::{FilePath, ProjectEntries};
use ryo_language::connection::concepts::language_connection::types::LanguageConnection;
use ryo_language::connection::concepts::language_port::errors::LanguageError;
use ryo_language::connection::concepts::language_port::types::{
    ManifestReading, ProjectAnswer, ProjectToRead,
};
use ryo_language::connection::concepts::vocabulary::types::{LinkedNames, UnknownReasons};
use ryo_operators::OperatorCatalogService;
use ryo_operators::operator_catalog::types::OperatorName;
use ryo_operators::prepare::types::StepScope;
use ryo_operators::run::types::StepCount;
use ryo_plan::lower::errors::PlanError;
use ryo_plan::lower::types::{JudgedQuery, UnknownKind};
use ryo_relations::description::types::RelationName;
use ryo_relations::{
    CatalogService, KindVocabularies, KindVocabulary, KindWord, LanguageName, RowWriter,
};
use ryo_ryoql::check::errors::CheckError;
use ryo_ryoql::check::types::{
    BoundObservationInput, ObservationBindingName, ObservationColumn, QuerySummary, RefusalMessage,
    RefusedQuery,
};
use ryo_ryoql::syntax::types::{
    Attribution, ByteOffset, QueryOrigin, QuerySpan, QueryTrace, RyoQlQuery,
};
use ryo_ryoql::{
    Check as _, CheckEnv, CheckService, CheckedQuery, QueryRequest, QuerySourceId, QueryView,
    SyntaxEnv, SyntaxService,
};
use ryo_table::{CellKind, ColumnName};
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase as _;
use ryo_validate::inbound::use_cases::validate::use_case::{ValidateEnv, ValidateUseCaseImpl};
use ryo_validate::{CheckPort, JudgePort, ValidateError, ValidateReport, ValidateRequest};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};

/// Sample RyoQL root query used across acceptance scenarios.
const QUERY_TEXT: &str = "let nodes = select id, kind from \"syntax-tree\" where kind = \"function_item\";\nemit nodes subject id key(id);";

/// Zero-cost local measurement kit for acceptance scenarios.
#[derive(Clone, Copy, Default)]
struct BddInstruments;

impl Instruments for BddInstruments {
    type Start = ();

    fn enter(&self, _point: PointName) -> Self::Start {}

    fn leave(&self, _start: Self::Start, _counts: &[MeasurementCount]) {}

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Syntax environment for building real `CheckedQuery` values in BDD steps.
struct BddSyntaxEnv;

impl SyntaxEnv for BddSyntaxEnv {
    type Instruments = BddInstruments;
}

/// Check environment for building real `CheckedQuery` values in BDD steps.
struct BddCheckEnv;

impl CheckEnv for BddCheckEnv {
    type Syntax = SyntaxService<BddSyntaxEnv>;
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<BddInstruments>;
    type Instruments = BddInstruments;
}

/// Builds a checked query for [`QUERY_TEXT`].
fn checked_query() -> CheckedQuery {
    let checker = CheckService::<BddCheckEnv>::new(
        SyntaxService::new(BddInstruments),
        CatalogService,
        OperatorCatalogService::new(BddInstruments),
        BddInstruments,
    );
    checker
        .check(QueryRequest {
            text: RyoQlQuery::try_from(QueryView::from(QUERY_TEXT)).expect("BDD query parses"),
            hosted: Vec::new(),
            observations: Vec::new(),
            named: Vec::new(),
        })
        .expect("BDD query checks")
}

/// Scripted `CheckPort` fake for BDD scenarios.
struct BddCheck {
    /// Shared call log.
    log: Arc<Mutex<Vec<&'static str>>>,
    /// FIFO check responses.
    answers: Mutex<VecDeque<Result<CheckedQuery, CheckError>>>,
    /// Summary returned on success.
    summary: Mutex<VecDeque<QuerySummary>>,
    /// Attribution returned by `locate`.
    place: Attribution,
}

impl CheckPort for BddCheck {
    fn check(&self, _request: QueryRequest) -> Result<CheckedQuery, CheckError> {
        self.log
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push("check");
        self.answers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop_front()
            .expect("BDD check response available")
    }

    fn summary(&self, _checked: &CheckedQuery) -> QuerySummary {
        self.log
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push("summary");
        self.summary
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop_front()
            .unwrap_or_else(|| QuerySummary {
                relations: Vec::new(),
                operators: Vec::new(),
            })
    }

    fn locate(&self, _checked: &CheckedQuery, _word: QueryView<'_>) -> Attribution {
        self.log
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push("locate");
        self.place.clone()
    }
}

/// Scripted `JudgePort` fake for BDD scenarios.
struct BddJudge {
    /// Shared call log.
    log: Arc<Mutex<Vec<&'static str>>>,
    /// FIFO judge responses.
    answers: Mutex<VecDeque<Result<JudgedQuery, PlanError>>>,
    /// Captured `(CheckedQuery, KindVocabularies)` pairs.
    observed: Arc<Mutex<Vec<(CheckedQuery, KindVocabularies)>>>,
}

impl JudgePort for BddJudge {
    fn judge(
        &self,
        checked: &CheckedQuery,
        kinds: &KindVocabularies,
    ) -> Result<JudgedQuery, PlanError> {
        self.log
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push("judge");
        self.observed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((checked.clone(), kinds.clone()));
        self.answers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop_front()
            .expect("BDD judge response available")
    }
}

/// Scripted `LanguagePort` fake for BDD scenarios.
struct BddLanguage {
    /// Shared call log.
    log: Arc<Mutex<Vec<&'static str>>>,
    /// Returned kind vocabularies.
    kinds: KindVocabularies,
}

impl LanguagePort for BddLanguage {
    fn kind_vocabularies(&self) -> KindVocabularies {
        self.log
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push("kinds");
        self.kinds.clone()
    }

    fn connections(&self) -> &[LanguageConnection] {
        self.log
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push("connections");
        &[]
    }

    fn linked(&self) -> LinkedNames {
        LinkedNames(Vec::new())
    }

    fn project(
        &self,
        _read: &ProjectToRead<'_>,
        _symbols: &mut Symbols,
        _writer: &mut dyn RowWriter,
    ) -> Result<ProjectAnswer, LanguageError> {
        Ok(ProjectAnswer {
            refused: Vec::new(),
            unlisted: Vec::new(),
            consulted: Vec::new(),
            observed_entries: Vec::new(),
        })
    }

    fn project_entries(&self, _read: &ProjectToRead<'_>) -> ProjectEntries {
        ProjectEntries(Vec::new())
    }

    fn reads_manifest(&self, _path: &FilePath) -> ManifestReading {
        ManifestReading::NotRead
    }

    fn unknown_reasons(&self) -> UnknownReasons {
        UnknownReasons(Vec::new())
    }
}

/// Acceptance environment wiring the local BDD fakes.
struct BddEnv;

impl ValidateEnv for BddEnv {
    type Check = BddCheck;
    type Judge = BddJudge;
    type Language = BddLanguage;
    type Instruments = BddInstruments;
}

/// Runs the configured scenario in `world` and captures verdict, log, and observed judge inputs.
fn run_scenario(world: &mut Behavior) {
    let checked = checked_query();
    let check_result = match world.check_error.clone() {
        Some(err) => Err(err),
        None => Ok(checked.clone()),
    };
    let judge_result = match world.judge_error.clone() {
        Some(err) => Err(err),
        None => Ok(JudgedQuery {
            steps: StepCount::from(world.judge_steps.unwrap_or(3_u64)),
            headings: Vec::new(),
        }),
    };
    let log = Arc::new(Mutex::new(Vec::new()));
    let observed = Arc::new(Mutex::new(Vec::new()));
    let check = BddCheck {
        log: Arc::clone(&log),
        answers: Mutex::new(vec![check_result].into()),
        summary: Mutex::new(
            vec![QuerySummary {
                relations: vec![RelationName::from(String::from("syntax-tree"))],
                operators: vec![OperatorName::Select],
            }]
            .into(),
        ),
        place: world
            .locate_origin
            .clone()
            .unwrap_or(Attribution::Unlocated),
    };
    let judge = BddJudge {
        log: Arc::clone(&log),
        answers: Mutex::new(vec![judge_result].into()),
        observed: Arc::clone(&observed),
    };
    let language = BddLanguage {
        log: Arc::clone(&log),
        kinds: KindVocabularies(world.kinds.clone()),
    };
    let service = ValidateUseCaseImpl::<BddEnv>::new(check, judge, language, BddInstruments);
    let request = ValidateRequest {
        observations: world.observations.clone(),
        text: RyoQlQuery::try_from(QueryView::from(QUERY_TEXT)).expect("BDD query parses"),
        named: Vec::new(),
        hosted: Vec::new(),
    };
    world.checked = Some(checked);
    world.verdict = Some(service.validate(request));
    world
        .log
        .clone_from(&log.lock().unwrap_or_else(PoisonError::into_inner));
    world
        .observed_judge
        .clone_from(&observed.lock().unwrap_or_else(PoisonError::into_inner));
}

/// Configures a valid query judged with 3 steps.
#[given("a check port that accepts the query and a judge port that answers 3 steps")]
fn given_valid_three_steps(world: &mut Behavior) {
    world.judge_steps = Some(3_u64);
}

/// Configures a front-check refusal.
#[given("a check port that answers a CheckError")]
fn given_check_error(world: &mut Behavior) {
    world.check_error = Some(CheckError::Invalid {
        span: QuerySpan {
            start: ByteOffset::from(4_usize),
            end: ByteOffset::from(9_usize),
        },
        message: RefusalMessage::from(String::from("check refused query")),
    });
}

/// Configures a judge typed-check refusal.
#[given("a judge port that answers PlanError::Refused")]
fn given_judge_refused(world: &mut Behavior) {
    world.judge_error = Some(PlanError::Refused(CheckError::Invalid {
        span: QuerySpan {
            start: ByteOffset::from(10_usize),
            end: ByteOffset::from(15_usize),
        },
        message: RefusalMessage::from(String::from("typed check refused")),
    }));
}

/// Configures an uncompilable judge failure (`MissingEmit`).
#[given("a judge port that answers PlanError::Unplanned or PlanError::MissingEmit")]
fn given_judge_missing_emit(world: &mut Behavior) {
    world.judge_error = Some(PlanError::MissingEmit);
}

/// Configures an `UnknownKind` refusal from the judge.
#[given("a judge port that answers PlanError::UnknownKind for a word")]
fn given_judge_unknown_kind(world: &mut Behavior) {
    world.judge_error = Some(PlanError::UnknownKind(UnknownKind {
        word: KindWord::from(String::from("unknown_kind_word")),
        languages: vec![LanguageName::from(String::from("demo"))],
    }));
}

/// Configures a `Located` attribution inside a module.
#[given(expr = "the local check port supplies {word} for in exactly one place in a module")]
fn given_locate_module(world: &mut Behavior, origin: String) {
    assert_eq!(origin, "Located", "module example expects Located");
    world.locate_origin = Some(Attribution::Located(QueryOrigin {
        source_id: QuerySourceId::from(QueryView::from("modules/rule.ryoql")),
        span: QuerySpan {
            start: ByteOffset::from(8_usize),
            end: ByteOffset::from(20_usize),
        },
        trace: QueryTrace::from(Vec::new()),
    }));
}

/// Configures a `Located` attribution inside the root document.
#[given(expr = "the local check port supplies {word} for in exactly one place in the root")]
fn given_locate_root(world: &mut Behavior, origin: String) {
    assert_eq!(origin, "Located", "root example expects Located");
    let checked = checked_query();
    world.locate_origin = Some(Attribution::Located(QueryOrigin {
        source_id: checked.source,
        span: QuerySpan {
            start: ByteOffset::from(40_usize),
            end: ByteOffset::from(62_usize),
        },
        trace: QueryTrace::from(Vec::new()),
    }));
}

/// Configures an `Unlocated` attribution when the word is absent.
#[given(expr = "the local check port supplies {word} for nowhere")]
fn given_locate_nowhere(world: &mut Behavior, origin: String) {
    assert_eq!(origin, "Unlocated", "absent example expects Unlocated");
    world.locate_origin = Some(Attribution::Unlocated);
}

/// Configures an `Unlocated` attribution when the word appears multiple times.
#[given(expr = "the local check port supplies {word} for more than once")]
fn given_locate_multiple(world: &mut Behavior, origin: String) {
    assert_eq!(origin, "Unlocated", "ambiguous example expects Unlocated");
    world.locate_origin = Some(Attribution::Unlocated);
}

/// Configures an empty kind vocabulary (no linked language).
#[given("a language port with empty kind vocabularies")]
fn given_empty_vocabularies(world: &mut Behavior) {
    world.kinds = Vec::new();
    world.judge_steps = Some(2_u64);
}

/// Configures a typed refusal supplied by the judge.
#[given("the judge port supplies a typed refusal")]
fn given_typed_refusal(world: &mut Behavior) {
    world.judge_error = Some(PlanError::Refused(CheckError::Invalid {
        span: QuerySpan {
            start: ByteOffset::from(12_usize),
            end: ByteOffset::from(24_usize),
        },
        message: RefusalMessage::from(String::from("first typed fault")),
    }));
}

/// Configures a request carrying bound observations together with linked kinds.
#[given("a request with observations and a language port with kinds")]
fn given_observed_with_kinds(world: &mut Behavior) {
    world.observations = vec![BoundObservationInput {
        name: ObservationBindingName::from(String::from("obs")),
        columns: vec![ObservationColumn {
            name: ColumnName::from(String::from("file")),
            kind: CellKind::File,
        }],
        scope: StepScope::PerFile,
    }];
    world.kinds = vec![KindVocabulary {
        language: LanguageName::from(String::from("demo")),
        kinds: vec![KindWord::from(String::from("function_item"))],
        fields: Vec::new(),
        fixed: Vec::new(),
    }];
    world.judge_steps = Some(6_u64);
}

/// Calls validate with the configured query.
#[when("validate is called with the query")]
fn when_called_with_query(world: &mut Behavior) {
    run_scenario(world);
}

/// Calls validate for the current scenario.
#[when("validate is called")]
fn when_called(world: &mut Behavior) {
    run_scenario(world);
}

/// Calls validate on a query comparing a syntax kind.
#[when("validate is called with a query that compares a kind")]
fn when_called_comparing_kind(world: &mut Behavior) {
    run_scenario(world);
}

/// Calls validate once to inspect collaborator crossings.
#[when("validate is called once")]
fn when_called_once(world: &mut Behavior) {
    world.judge_steps = Some(3_u64);
    run_scenario(world);
}

/// Asserts the returned report matches the scripted summary relations and operators.
#[then("the answer is a ValidateReport with the success summary relations and operators")]
fn then_valid_report(world: &mut Behavior) {
    assert_eq!(
        world.verdict,
        Some(Ok(ValidateReport {
            relations: vec![RelationName::from(String::from("syntax-tree"))],
            operators: vec![OperatorName::Select],
            steps: StepCount::from(3_u64),
        })),
        "valid report must carry summary relations, operators, and judge steps"
    );
}

/// Asserts the report step count equals `expected`.
#[then(expr = "steps is {int}")]
fn then_steps(world: &mut Behavior, expected: u64) {
    let Some(Ok(report)) = &world.verdict else {
        panic!("expected ValidateReport");
    };
    assert_eq!(
        report.steps,
        StepCount::from(expected),
        "report steps must match judge steps"
    );
}

/// Asserts check refusal maps via `From<CheckError> for RefusedQuery`.
#[then("the answer is ValidateError::Refused with the RefusedQuery made from that CheckError")]
fn then_refused_from_check(world: &mut Behavior) {
    let expected = RefusedQuery::from(world.check_error.clone().expect("check error set"));
    assert_eq!(
        world.verdict,
        Some(Err(ValidateError::Refused { error: expected })),
        "check refusal must convert directly to ValidateError::Refused"
    );
}

/// Asserts judge typed refusal maps via `From<CheckError> for RefusedQuery`.
#[then("the answer is ValidateError::Refused through the same From<CheckError> for RefusedQuery")]
fn then_refused_from_judge(world: &mut Behavior) {
    let Some(PlanError::Refused(check_err)) = world.judge_error.clone() else {
        panic!("expected PlanError::Refused");
    };
    assert_eq!(
        world.verdict,
        Some(Err(ValidateError::Refused {
            error: RefusedQuery::from(check_err),
        })),
        "judge refusal must convert through From<CheckError> for RefusedQuery"
    );
}

/// Asserts uncompilable verdict variant.
#[then("the answer is ValidateError::Uncompilable")]
fn then_uncompilable(world: &mut Behavior) {
    assert!(
        matches!(world.verdict, Some(Err(ValidateError::Uncompilable { .. }))),
        "expected ValidateError::Uncompilable"
    );
}

/// Asserts uncompilable span covers the entire root text.
#[then("its span runs from byte 0 to the end of the root text")]
fn then_full_root_span(world: &mut Behavior) {
    let Some(Err(ValidateError::Uncompilable { error })) = &world.verdict else {
        panic!("expected ValidateError::Uncompilable");
    };
    assert_eq!(
        error.span,
        QuerySpan {
            start: ByteOffset::from(0_usize),
            end: ByteOffset::from(QUERY_TEXT.len()),
        },
        "uncompilable span must cover full root text"
    );
}

/// Asserts `UnknownKind` attribution matches `Located` or `Unlocated`.
#[then(expr = "the answer is ValidateError::UnknownKind with origin {word}")]
fn then_unknown_kind_origin(world: &mut Behavior, expected: String) {
    let Some(Err(ValidateError::UnknownKind { origin, .. })) = &world.verdict else {
        panic!("expected ValidateError::UnknownKind");
    };
    match expected.as_str() {
        "Located" => assert!(
            matches!(origin, Attribution::Located(_)),
            "expected Located origin"
        ),
        "Unlocated" => assert_eq!(*origin, Attribution::Unlocated, "expected Unlocated origin"),
        other => panic!("unexpected origin expectation {other}"),
    }
}

/// Asserts judge received empty kind vocabularies.
#[then("the judge is given the empty vocabularies")]
fn then_judge_empty_vocabularies(world: &mut Behavior) {
    let Some((_, kinds)) = world.observed_judge.first() else {
        panic!("expected one judge call");
    };
    assert_eq!(
        world.observed_judge.len(),
        1,
        "judge must be called exactly once"
    );
    assert_eq!(kinds.0, Vec::new(), "judge must receive empty vocabularies");
}

/// Asserts the verdict is an `Ok` report.
#[then("a successful judge response gives a valid report")]
fn then_valid_report_ok(world: &mut Behavior) {
    assert!(
        matches!(world.verdict, Some(Ok(_))),
        "expected a valid ValidateReport"
    );
}

/// Asserts typed refusal preserves supplied reason and origin.
#[then("the answer is ValidateError::Refused with the supplied reason and origin")]
fn then_refused_supplied(world: &mut Behavior) {
    let Some(PlanError::Refused(check_err)) = world.judge_error.clone() else {
        panic!("expected PlanError::Refused");
    };
    assert_eq!(
        world.verdict,
        Some(Err(ValidateError::Refused {
            error: RefusedQuery::from(check_err),
        })),
        "supplied typed refusal must be preserved"
    );
}

/// Asserts judge received the checked query and linked kind vocabularies.
#[then("the judge is given the checked query and the linked vocabularies")]
fn then_judge_given_checked_and_kinds(world: &mut Behavior) {
    let Some((checked, kinds)) = world.observed_judge.first() else {
        panic!("expected one judge call");
    };
    assert_eq!(
        world.observed_judge.len(),
        1,
        "judge must be called exactly once"
    );
    assert_eq!(
        Some(checked),
        world.checked.as_ref(),
        "judge must receive the checked query"
    );
    assert_eq!(
        kinds.0, world.kinds,
        "judge must receive linked vocabularies"
    );
}

/// Asserts report steps match the judge's step count.
#[then("the report steps are the judge steps")]
fn then_report_steps_match_judge(world: &mut Behavior) {
    let Some(Ok(report)) = &world.verdict else {
        panic!("expected ValidateReport");
    };
    assert_eq!(
        report.steps,
        StepCount::from(world.judge_steps.expect("judge steps set")),
        "report steps must match judge steps"
    );
}

/// Asserts the leading call sequence `kinds`, `connections`, `check`.
#[then("kind_vocabularies runs first, then connections, and check runs once")]
fn then_prefix_call_order(world: &mut Behavior) {
    assert_eq!(
        world.log.get(..3),
        Some(&["kinds", "connections", "check"][..]),
        "kinds, connections, check must run first"
    );
}

/// Asserts `judge` was called once.
#[then("judge is called at most once, only when the check passes")]
fn then_judge_once(world: &mut Behavior) {
    assert_eq!(
        world.log.iter().filter(|&&entry| entry == "judge").count(),
        1,
        "judge must be called once after check passes"
    );
}

/// Asserts `summary` runs once on success and `locate` runs once on `UnknownKind` only.
#[then("summary is called once on judge success and locate once on UnknownKind only")]
fn then_summary_or_locate(world: &mut Behavior) {
    assert_eq!(
        world.log,
        ["kinds", "connections", "check", "judge", "summary"],
        "success path must end with summary"
    );

    let mut unknown_world = Behavior {
        judge_error: Some(PlanError::UnknownKind(UnknownKind {
            word: KindWord::from(String::from("missing")),
            languages: vec![LanguageName::from(String::from("demo"))],
        })),
        ..Behavior::default()
    };
    run_scenario(&mut unknown_world);
    assert_eq!(
        unknown_world.log,
        ["kinds", "connections", "check", "judge", "locate"],
        "unknown kind path must end with locate instead of summary"
    );
}
