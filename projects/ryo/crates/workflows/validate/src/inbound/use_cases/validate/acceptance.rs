//! Acceptance steps for the `validate` feature, driving the public validator over local fakes.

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
use ryo_operators::operator_catalog::types::OperatorName;
use ryo_operators::prepare::types::StepScope;
use ryo_operators::run::types::StepCount;
use ryo_operators::{CompareService, OperatorCatalogService};
use ryo_plan::LowerEnv;
use ryo_plan::PartitionService;
use ryo_plan::PassesService;
use ryo_plan::lower::errors::PlanError;
use ryo_plan::lower::types::{JudgedQuery, PlanLoweringError, UnknownKind};
use ryo_plan::{ArgumentsService, OperatorsService, ParsersService, TextOpsService};
use ryo_plan::{LowerParts, LowerService};
use ryo_relations::description::types::RelationName;
use ryo_relations::{
    CatalogService, DescriptionService, TermsService,
    description::types::{KindVocabularies, KindVocabulary, KindWord, LanguageName},
};
use ryo_ryoql::check::errors::CheckError;
use ryo_ryoql::check::types::{
    BoundObservationInput, ObservationBindingName, ObservationColumn, QuerySummary, RefusalMessage,
    RefusedQuery,
};
use ryo_ryoql::ryo_ql_syntax::types::{
    Attribution, ByteOffset, QueryOrigin, QuerySpan, QueryTrace, RyoQlQuery,
};
use ryo_ryoql::{
    Check as _, CheckEnv, CheckService, CheckedQuery, QueryRequest, QuerySourceId, QueryView,
    RyoQlSyntaxEnv, RyoQlSyntaxService,
};
use ryo_table::table::types::{CellKind, ColumnName};
use ryo_validate::inbound::use_cases::validate::errors::ValidateError;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase as _;
use ryo_validate::inbound::use_cases::validate::types::ValidateReport;
use ryo_validate::inbound::use_cases::validate::types::ValidateRequest;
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
impl RyoQlSyntaxEnv for BddSyntaxEnv {
    type Documents = ryo_ryoql::ProgramTextService<
        ryo_ryoql::ProgramLineService<
            ryo_ryoql::QuerySyntaxService<
                ryo_ryoql::QueryTokensService<Self::Instruments>,
                Self::Instruments,
            >,
            ryo_ryoql::QueryTokensService<Self::Instruments>,
            Self::Instruments,
        >,
        ryo_ryoql::ProgramIdentityService<Self::Instruments>,
        Self::Instruments,
    >;
    type Instruments = BddInstruments;
}

/// Check environment for building real `CheckedQuery` values in BDD steps.
struct BddCheckEnv;
impl CheckEnv for BddCheckEnv {
    type Syntax = RyoQlSyntaxService<BddSyntaxEnv>;
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<BddInstruments>;
    type Instruments = BddInstruments;
    type Conditions = ryo_ryoql::ConditionSitesService<Self::Instruments>;
    type ObservationInputs = ryo_ryoql::ObservationInputsService<Self::Instruments>;
    type Validation =
        ryo_ryoql::ValidationService<Self::Catalog, Self::Operators, Self::Instruments>;
}

/// Lowering environment for exercising real multi-fault judge priority in BDD steps.
struct BddLowerEnv {
    /// Source of relation descriptions.
    catalog: CatalogService,
    /// Operators available for logical merging.
    operators: OperatorCatalogService<BddInstruments>,
    /// Recorder for merge and normalization.
    instruments: BddInstruments,
}
impl LowerEnv for BddLowerEnv {
    type Expand = ryo_plan::ExpansionService<
        CatalogService,
        OperatorCatalogService<BddInstruments>,
        ArgumentsService<BddInstruments>,
        OperatorsService<
            ArgumentsService<BddInstruments>,
            ParsersService<ArgumentsService<BddInstruments>, BddInstruments>,
            TextOpsService<
                ArgumentsService<BddInstruments>,
                ParsersService<ArgumentsService<BddInstruments>, BddInstruments>,
                BddInstruments,
            >,
            BddInstruments,
        >,
        BddInstruments,
    >;
    type KindCheck =
        ryo_plan::KindCheckService<CatalogService, CompareService<BddInstruments>, BddInstruments>;
    type Typing = ryo_plan::TypingService<
        CatalogService,
        DescriptionService,
        TermsService,
        ryo_plan::factory::QuerySessions<BddInstruments>,
    >;
    type Passes = PassesService<BddInstruments>;
    type Partition = PartitionService<BddInstruments>;
    type Instruments = BddInstruments;
}

impl ryo_plan::lower::interface::MergeSessionsServicePort for BddLowerEnv {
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

/// Builds a real `CheckService` for BDD fixture preparation and `locate` verification.
fn bdd_check_service() -> CheckService<BddCheckEnv> {
    CheckService::new(
        RyoQlSyntaxService::new(
            ryo_ryoql::ProgramTextService::new(
                ryo_ryoql::ProgramLineService::new(
                    ryo_ryoql::QuerySyntaxService::new(
                        ryo_ryoql::QueryTokensService::new(BddInstruments),
                        BddInstruments,
                    ),
                    ryo_ryoql::QueryTokensService::new(BddInstruments),
                    BddInstruments,
                ),
                ryo_ryoql::ProgramIdentityService::new(BddInstruments),
                BddInstruments,
            ),
            BddInstruments,
        ),
        CatalogService,
        OperatorCatalogService::new(ryo_operators::OperatorItems::all(), BddInstruments),
        ryo_ryoql::ConditionSitesService::new(BddInstruments),
        ryo_ryoql::ObservationInputsService::new(BddInstruments),
        ryo_ryoql::ValidationService::new(
            CatalogService,
            OperatorCatalogService::new(ryo_operators::OperatorItems::all(), BddInstruments),
            BddInstruments,
        ),
        BddInstruments,
    )
}

/// Builds a real `LowerService` for multi-fault acceptance scenarios.
fn bdd_lower_service() -> LowerService<BddLowerEnv> {
    ryo_plan::factory::new(LowerParts {
        sessions: BddLowerEnv {
            catalog: CatalogService,
            operators: OperatorCatalogService::new(
                ryo_operators::OperatorItems::all(),
                BddInstruments,
            ),
            instruments: BddInstruments,
        },
        expand: {
            let arguments = ArgumentsService::new(BddInstruments);
            let parsers = ParsersService::new(arguments.clone(), BddInstruments);
            let text = TextOpsService::new(arguments.clone(), parsers.clone(), BddInstruments);
            let calls = OperatorsService::new(arguments.clone(), parsers, text, BddInstruments);
            ryo_plan::ExpansionService::new(
                CatalogService,
                OperatorCatalogService::new(ryo_operators::OperatorItems::all(), BddInstruments),
                arguments,
                calls,
                BddInstruments,
            )
        },
        kind_check: ryo_plan::KindCheckService::new(
            CatalogService,
            CompareService::new(ryo_operators::FunctionItems::all(), BddInstruments),
            BddInstruments,
        ),
        typing: ryo_plan::factory::new((
            CatalogService,
            DescriptionService,
            TermsService,
            ryo_plan::factory::QuerySessions(BddInstruments),
        ))
        .typing(),
        passes: PassesService::new(BddInstruments),
        partition: PartitionService::new(BddInstruments),
        instruments: BddInstruments,
    })
    .lower()
}

/// Builds a checked query for `query`.
fn check_bundle(query: RyoQlQuery) -> CheckedQuery {
    bdd_check_service()
        .check(QueryRequest {
            text: query,
            hosted: Vec::new(),
            observations: Vec::new(),
            named: Vec::new(),
        })
        .expect("BDD query checks")
}

/// Parses standalone query text into `RyoQlQuery`.
fn standalone_query(source: &str) -> RyoQlQuery {
    RyoQlQuery::try_from(QueryView::from(source)).expect("BDD query parses")
}

/// Scripted `CheckOutboundPort` fake for BDD scenarios.
struct BddCheck {
    /// Shared cross-port call sequence log.
    log: Arc<Mutex<Vec<&'static str>>>,
    /// Queued front-check outcomes.
    answers: Mutex<VecDeque<Result<CheckedQuery, CheckError>>>,
    /// Queued query summaries for valid requests.
    summary: Mutex<VecDeque<QuerySummary>>,
    /// Fixed location override, or `None` to delegate to real `CheckService::locate`.
    place: Option<Attribution>,
}

impl ryo_ryoql::Check for BddCheck {
    fn check_parsed(
        &self,
        _: QueryRequest,
        _: &ryo_ryoql::ParsedModules,
    ) -> Result<CheckedQuery, CheckError> {
        panic!("validation must check the entire query")
    }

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

    fn summary(&self, _query: &CheckedQuery) -> QuerySummary {
        self.log
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push("summary");
        self.summary
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop_front()
            .expect("BDD summary response available")
    }

    fn locate(&self, query: &CheckedQuery, word: QueryView<'_>) -> Attribution {
        self.log
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push("locate");
        match &self.place {
            Some(place) => place.clone(),
            None => bdd_check_service().locate(query, word),
        }
    }
}

/// Scripted or real `JudgeOutboundPort` fake for BDD scenarios.
struct BddJudge {
    /// Shared cross-port call sequence log.
    log: Arc<Mutex<Vec<&'static str>>>,
    /// When `true`, delegates to real `LowerService::judge`.
    use_real: bool,
    /// Queued scripted judge outcomes.
    answers: Mutex<VecDeque<Result<JudgedQuery, PlanError>>>,
    /// Captured `(CheckedQuery, KindVocabularies)` inputs observed by `judge`.
    observed: Arc<Mutex<Vec<(CheckedQuery, KindVocabularies)>>>,
}

impl ryo_plan::lower::interface::Lower for BddJudge {
    fn logical<T>(
        &self,
        _: &ryo_plan::lower::types::Plan,
        _: &[ryo_plan::lower::types::WorkerRule],
        _: impl FnOnce(&ryo_operators::LogicalProgram<'_>, ryo_plan::lower::types::StepNodes) -> T,
    ) -> T {
        panic!("validation must not assemble a logical program")
    }

    fn lower(&self, _: ryo_plan::lower::types::LowerRequest<'_>) -> ryo_plan::lower::types::Plan {
        panic!("validation must not lower a program")
    }

    fn judge(
        &self,
        query: &CheckedQuery,
        kinds: &KindVocabularies,
    ) -> Result<JudgedQuery, PlanError> {
        self.log
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push("judge");
        self.observed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((query.clone(), kinds.clone()));
        if self.use_real {
            bdd_lower_service().judge(query, kinds)
        } else {
            self.answers
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .pop_front()
                .expect("BDD judge response available")
        }
    }
}

/// Scripted `LanguagePort` fake for BDD scenarios.
struct BddLanguage {
    /// Shared cross-port call sequence log.
    log: Arc<Mutex<Vec<&'static str>>>,
    /// Linked language kind vocabularies returned to `validate`.
    kinds: KindVocabularies,
}

impl LanguagePort for BddLanguage {
    type Instruments = BddInstruments;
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
        _writer: &mut ryo_language::ProjectFileRows,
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

/// Runs the configured scenario in `world` and captures verdict, log, and observed judge inputs.
fn run_scenario(world: &mut Behavior) {
    let query = world
        .query
        .clone()
        .unwrap_or_else(|| standalone_query(QUERY_TEXT));
    let checked = check_bundle(query.clone());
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
        place: if world.use_real_locate {
            None
        } else {
            Some(
                world
                    .locate_origin
                    .clone()
                    .unwrap_or(Attribution::Unlocated),
            )
        },
    };
    let judge = BddJudge {
        log: Arc::clone(&log),
        use_real: world.use_real_judge,
        answers: Mutex::new(vec![judge_result].into()),
        observed: Arc::clone(&observed),
    };
    let language = BddLanguage {
        log: Arc::clone(&log),
        kinds: KindVocabularies(world.kinds.clone()),
    };
    let service = ryo_validate::factory::new(check, judge, language, BddInstruments);
    let request = ValidateRequest {
        observations: world.observations.clone(),
        text: query,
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

/// Configures a passing check and a judge answering 3 steps.
#[given("a check port that accepts the query and a judge port that answers 3 steps")]
fn given_valid_three_steps(world: &mut Behavior) {
    world.judge_steps = Some(3_u64);
}

/// Configures a front-check `CheckError` refusal.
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

/// Configures a judge `PlanError` variant (`Refused`, `Unplanned`, or `MissingEmit`).
#[given(expr = "a judge port that answers {word}")]
fn given_judge_error(world: &mut Behavior, variant: String) {
    world.judge_error = match variant.as_str() {
        "PlanError::Refused" => Some(PlanError::Refused(CheckError::Invalid {
            span: QuerySpan {
                start: ByteOffset::from(10_usize),
                end: ByteOffset::from(15_usize),
            },
            message: RefusalMessage::from(String::from("typed check refused")),
        })),
        "PlanError::Unplanned" => Some(PlanError::Unplanned(PlanLoweringError::UnnamedColumn)),
        "PlanError::MissingEmit" => Some(PlanError::MissingEmit),
        other => panic!("unexpected plan error variant {other}"),
    };
}

/// Configures a judge `PlanError::UnknownKind` refusal.
#[given("a judge port that answers PlanError::UnknownKind for a word")]
fn given_judge_unknown_kind(world: &mut Behavior) {
    world.judge_error = Some(PlanError::UnknownKind(UnknownKind {
        word: KindWord::from(String::from("unknown_kind_word")),
        languages: vec![LanguageName::from(String::from("demo"))],
    }));
}

/// Configures a located origin inside a named module.
#[given(expr = "the local check port supplies {word} for in exactly one place in a module")]
fn given_locate_module(world: &mut Behavior, origin: String) {
    assert_eq!(origin, "Located", "module example expects Located");
    let span = QuerySpan {
        start: ByteOffset::from(8_usize),
        end: ByteOffset::from(20_usize),
    };
    world.locate_origin = Some(Attribution::Located(QueryOrigin {
        source_id: QuerySourceId::from(QueryView::from("modules/rule.ryoql")),
        span,
        trace: QueryTrace::from(Vec::new()),
    }));
    world.expected_unknown_span = Some(span);
}

/// Configures a root query with one occurrence of the unknown kind.
#[given(expr = "the local check port supplies {word} for in exactly one place in the root")]
fn given_locate_root(world: &mut Behavior, origin: String) {
    assert_eq!(origin, "Located", "root example expects Located");
    let root_text = "let nodes = select id, kind from \"syntax-tree\" where kind = \"unknown_kind_word\";\nemit nodes subject id key(id);";
    world.query = Some(standalone_query(root_text));
    world.root_len = Some(root_text.len());
    world.use_real_locate = true;
    world.expected_unknown_span = Some(QuerySpan {
        start: ByteOffset::from(0_usize),
        end: ByteOffset::from(root_text.len()),
    });
}

/// Configures a root query with zero occurrences of the unknown kind.
#[given(expr = "the local check port supplies {word} for nowhere")]
fn given_locate_nowhere(world: &mut Behavior, origin: String) {
    assert_eq!(origin, "Unlocated", "absent example expects Unlocated");
    let root_text =
        "let nodes = select id, kind from \"syntax-tree\";\nemit nodes subject id key(id);";
    world.query = Some(standalone_query(root_text));
    world.root_len = Some(root_text.len());
    world.use_real_locate = true;
    world.expected_unknown_span = Some(QuerySpan {
        start: ByteOffset::from(0_usize),
        end: ByteOffset::from(root_text.len()),
    });
}

/// Configures a root query comparing the unknown kind twice.
#[given(expr = "the local check port supplies {word} for more than once")]
fn given_locate_multiple(world: &mut Behavior, origin: String) {
    assert_eq!(origin, "Unlocated", "ambiguous example expects Unlocated");
    let root_text = "let first = select id, kind from \"syntax-tree\" where kind = \"unknown_kind_word\";\nlet second = select id, kind from \"syntax-tree\" where kind = \"unknown_kind_word\";\nemit first subject id key(id);";
    world.query = Some(standalone_query(root_text));
    world.root_len = Some(root_text.len());
    world.use_real_locate = true;
    world.expected_unknown_span = Some(QuerySpan {
        start: ByteOffset::from(0_usize),
        end: ByteOffset::from(root_text.len()),
    });
}

/// Configures empty linked language vocabularies.
#[given("a language port with empty kind vocabularies")]
fn given_empty_vocabularies(world: &mut Behavior) {
    world.kinds = Vec::new();
    world.judge_steps = Some(2_u64);
}

/// Configures a real query containing both a missing column and an unknown kind.
#[given("a query with both a typed fault and an unknown kind")]
fn given_multi_fault_query(world: &mut Behavior) {
    let source = "let nodes = select missing_col, kind from \"syntax-tree\" where kind = \"bogus_kind\";\nemit nodes subject id key(id);";
    world.query = Some(standalone_query(source));
    world.root_len = Some(source.len());
    world.kinds = vec![KindVocabulary {
        language: LanguageName::from(String::from("demo")),
        kinds: vec![KindWord::from(String::from("function_item"))],
        fields: Vec::new(),
        fixed: Vec::new(),
    }];
    world.use_real_judge = true;
}

/// Configures bound observations and linked language kinds.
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

/// Invokes `validate` with the configured query.
#[when("validate is called with the query")]
fn when_called_with_query(world: &mut Behavior) {
    run_scenario(world);
}

/// Invokes `validate`.
#[when("validate is called")]
fn when_called(world: &mut Behavior) {
    run_scenario(world);
}

/// Invokes `validate` on a query comparing a syntax kind.
#[when("validate is called with a query that compares a kind")]
fn when_called_comparing_kind(world: &mut Behavior) {
    run_scenario(world);
}

/// Invokes `validate` once to verify call ordering.
#[when("validate is called once")]
fn when_called_once(world: &mut Behavior) {
    world.judge_steps = Some(3_u64);
    run_scenario(world);
}

/// Asserts the valid report carries the summary relations and operators.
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

/// Asserts the valid report step count matches `expected`.
#[then(expr = "steps is {int}")]
fn then_steps(world: &mut Behavior, expected: u64) {
    let Some(Ok(report)) = &world.verdict else {
        panic!("expected ValidateReport");
    };
    assert_eq!(
        report.steps,
        StepCount::from(expected),
        "report steps must match judge step count"
    );
}

/// Asserts front check refusal becomes `ValidateError::Refused`.
#[then("the answer is ValidateError::Refused with the RefusedQuery made from that CheckError")]
fn then_refused_from_check(world: &mut Behavior) {
    let expected = RefusedQuery::from(world.check_error.clone().expect("check error set"));
    assert_eq!(
        world.verdict,
        Some(Err(ValidateError::Refused { error: expected })),
        "front check error must convert into ValidateError::Refused"
    );
}

/// Asserts typed judge refusal becomes `ValidateError::Refused`.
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
        "judge typed refusal must convert into ValidateError::Refused"
    );
}

/// Asserts uncompilable judge errors become `ValidateError::Uncompilable`.
#[then("the answer is ValidateError::Uncompilable")]
fn then_uncompilable(world: &mut Behavior) {
    assert!(
        matches!(world.verdict, Some(Err(ValidateError::Uncompilable { .. }))),
        "expected ValidateError::Uncompilable, got {:?}",
        world.verdict
    );
}

/// Asserts uncompilable refusal span covers the whole root query.
#[then("its span runs from byte 0 to the end of the root text")]
fn then_full_root_span(world: &mut Behavior) {
    let Some(Err(ValidateError::Uncompilable { error })) = &world.verdict else {
        panic!("expected ValidateError::Uncompilable");
    };
    let root_len = world.root_len.unwrap_or(QUERY_TEXT.len());
    assert_eq!(
        error.span,
        QuerySpan {
            start: ByteOffset::from(0_usize),
            end: ByteOffset::from(root_len),
        },
        "uncompilable refusal must span the full root text"
    );
}

/// Asserts `ValidateError::UnknownKind` carries expected reason, span, and attribution kind.
#[then(expr = "the answer is ValidateError::UnknownKind with origin {word}")]
fn then_unknown_kind_origin(world: &mut Behavior, expected: String) {
    let Some(Err(ValidateError::UnknownKind {
        reason,
        origin,
        span,
    })) = &world.verdict
    else {
        panic!("expected ValidateError::UnknownKind");
    };
    assert_eq!(
        reason.to_string(),
        "kind `unknown_kind_word` names no kind of demo",
        "unknown kind reason must name the absent word and linked language"
    );
    assert_eq!(
        Some(*span),
        world.expected_unknown_span,
        "unknown kind span must match the expected location or full root"
    );
    match expected.as_str() {
        "Located" => assert!(
            matches!(origin, Attribution::Located(_)),
            "expected Located attribution, got {origin:?}"
        ),
        "Unlocated" => assert_eq!(
            *origin,
            Attribution::Unlocated,
            "expected Unlocated attribution"
        ),
        other => panic!("unexpected origin expectation {other}"),
    }
}

/// Asserts the judge received empty vocabularies.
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
    assert_eq!(
        kinds.0,
        Vec::new(),
        "judge must receive empty vocabularies when no language is linked"
    );
}

/// Asserts the verdict succeeded.
#[then("a successful judge response gives a valid report")]
fn then_valid_report_ok(world: &mut Behavior) {
    assert!(
        matches!(world.verdict, Some(Ok(_))),
        "expected valid report, got {:?}",
        world.verdict
    );
}

/// Asserts a multi-fault query returns the typed refusal with reason and origin.
#[then("the answer is ValidateError::Refused with the supplied reason and origin")]
fn then_refused_supplied(world: &mut Behavior) {
    let Some(Err(ValidateError::Refused { error })) = &world.verdict else {
        panic!("expected ValidateError::Refused, got {:?}", world.verdict);
    };
    assert!(
        error.message.to_string().contains("missing_col"),
        "typed refusal must report the missing column: {}",
        error.message
    );
    assert!(
        matches!(error.origin, Attribution::Located(_)),
        "typed refusal must carry located origin"
    );
    assert_eq!(
        world.log,
        ["kinds", "connections", "check", "judge"],
        "typed refusal must stop before locate or summary"
    );
}

/// Asserts the judge received the checked query and linked vocabularies.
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
        "judge must receive the checked query produced by check"
    );
    assert_eq!(
        kinds.0, world.kinds,
        "judge must receive the linked vocabularies"
    );
}

/// Asserts the report step count matches the judge output.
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

/// Asserts `kind_vocabularies`, `connections`, and `check` run first in order.
#[then("kind_vocabularies runs first, then connections, and check runs once")]
fn then_prefix_call_order(world: &mut Behavior) {
    assert_eq!(
        world.log.get(..3),
        Some(&["kinds", "connections", "check"][..]),
        "kinds, connections, and check must lead every request"
    );
}

/// Asserts `judge` runs once on check success and zero times on check refusal.
#[then("judge is called at most once, only when the check passes")]
fn then_judge_once(world: &mut Behavior) {
    assert_eq!(
        world.log.iter().filter(|&&entry| entry == "judge").count(),
        1,
        "judge must run once when check succeeds"
    );
    let mut refused_world = Behavior {
        check_error: Some(CheckError::Invalid {
            span: QuerySpan {
                start: ByteOffset::from(0_usize),
                end: ByteOffset::from(4_usize),
            },
            message: RefusalMessage::from(String::from("front check failed")),
        }),
        ..Behavior::default()
    };
    run_scenario(&mut refused_world);
    assert!(
        matches!(
            refused_world.verdict,
            Some(Err(ValidateError::Refused { .. }))
        ),
        "check refusal must return ValidateError::Refused"
    );
    assert_eq!(
        refused_world.log,
        ["kinds", "connections", "check"],
        "judge must not run when front check refuses"
    );
}

/// Asserts `summary` runs only on judge success and `locate` only on `UnknownKind`.
#[then("summary is called once on judge success and locate once on UnknownKind only")]
fn then_summary_or_locate(world: &mut Behavior) {
    assert_eq!(
        world.log,
        ["kinds", "connections", "check", "judge", "summary"],
        "valid request must call summary once and skip locate"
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
        "unknown kind refusal must call locate once and skip summary"
    );
}
