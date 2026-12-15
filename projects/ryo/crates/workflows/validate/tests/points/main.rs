//! Integration proof that `validate` enters and balances every declared measuring point.

#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "integration test doubles panic fast if unexpected trait methods or missing scripts occur"
)]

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
use ryo_operators::run::types::StepCount;
use ryo_operators::{CompareService, LogicalProgram, OperatorCatalogService};
use ryo_plan::LowerEnv;
use ryo_plan::PartitionService;
use ryo_plan::PassesService;
use ryo_plan::lower::errors::PlanError;
use ryo_plan::lower::types::{JudgedQuery, UnknownKind};
use ryo_plan::{ArgumentsService, OperatorsService, ParsersService, TextOpsService};
use ryo_plan::{
    LowerParts, LowerService,
    lower::interface::Lower,
    lower::types::{LowerRequest, Plan, StepNodes, WorkerRule},
};
use ryo_relations::{
    CatalogService, DescriptionService, TermsService,
    description::types::{KindVocabularies, KindVocabulary, KindWord, LanguageName},
};
use ryo_ryoql::check::errors::CheckError;
use ryo_ryoql::check::types::{QueryRequest, QuerySummary};
use ryo_ryoql::ryo_ql_syntax::types::{Attribution, RyoQlQuery};
use ryo_ryoql::{
    Check, CheckEnv, CheckService, CheckedQuery, QueryView, RyoQlSyntaxEnv, RyoQlSyntaxService,
};
use ryo_validate::factory::ValidationFactory as _;
use ryo_validate::inbound::use_cases::validate::errors::ValidateError;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase as _;
use ryo_validate::inbound::use_cases::validate::types::ValidateRequest;
use ryo_validate::outbound::check::interface::CheckOutboundPort;
use ryo_validate::outbound::judge::interface::JudgeOutboundPort;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};

/// Events recorded by [`TestInstruments`].
#[derive(Clone, Debug, PartialEq, Eq)]
enum RecordedEvent {
    /// A measuring point was entered.
    Entered(PointName),
    /// A measuring point was left with its row counts.
    Left(PointName, Vec<MeasurementCount>),
    /// An outcome was recorded for a measuring point.
    Answered(PointName, OutcomeName),
}

/// Local recording measurement kit whose clones share one ordered event log.
#[derive(Clone, Default)]
struct TestInstruments(Arc<Mutex<Vec<RecordedEvent>>>);

impl TestInstruments {
    /// Returns a snapshot of all recorded events and clears the log.
    fn drain_events(&self) -> Vec<RecordedEvent> {
        let mut guard = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        std::mem::take(&mut *guard)
    }
}

impl Instruments for TestInstruments {
    type Start = PointName;

    fn enter(&self, point: PointName) -> PointName {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(RecordedEvent::Entered(point));
        point
    }

    fn leave(&self, start: PointName, counts: &[MeasurementCount]) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(RecordedEvent::Left(start, counts.to_vec()));
    }

    fn outcome(&self, point: PointName, outcome: OutcomeName) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(RecordedEvent::Answered(point, outcome));
    }
}

/// Zero-cost local measurement kit for inner `ryoql` / `plan` collaborators.
#[derive(Clone, Copy, Default)]
struct InnerOff;

impl Instruments for InnerOff {
    type Start = ();

    fn enter(&self, _point: PointName) -> Self::Start {}

    fn leave(&self, _start: Self::Start, _counts: &[MeasurementCount]) {}

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Syntax environment wired with [`InnerOff`].
struct PointSyntaxEnv;

impl RyoQlSyntaxEnv for PointSyntaxEnv {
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
    type Instruments = InnerOff;
}

/// Check environment wired with [`InnerOff`].
struct PointCheckEnv;

impl CheckEnv for PointCheckEnv {
    type Syntax = RyoQlSyntaxService<PointSyntaxEnv>;
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<InnerOff>;
    type Instruments = InnerOff;
    type Conditions = ryo_ryoql::ConditionSitesService<Self::Instruments>;
    type ObservationInputs = ryo_ryoql::ObservationInputsService<Self::Instruments>;
    type Validation =
        ryo_ryoql::ValidationService<Self::Catalog, Self::Operators, Self::Instruments>;
}

/// Lowering environment wired with [`InnerOff`].
struct PointLowerEnv {
    /// Source of relation descriptions.
    catalog: CatalogService,
    /// Operators available for logical merging.
    operators: OperatorCatalogService<InnerOff>,
    /// Recorder for merge and normalization.
    instruments: InnerOff,
}

impl LowerEnv for PointLowerEnv {
    type Expand = ryo_plan::ExpansionService<
        CatalogService,
        OperatorCatalogService<InnerOff>,
        ArgumentsService<InnerOff>,
        OperatorsService<
            ArgumentsService<InnerOff>,
            ParsersService<ArgumentsService<InnerOff>, InnerOff>,
            TextOpsService<
                ArgumentsService<InnerOff>,
                ParsersService<ArgumentsService<InnerOff>, InnerOff>,
                InnerOff,
            >,
            InnerOff,
        >,
        InnerOff,
    >;
    type KindCheck = ryo_plan::KindCheckService<CatalogService, CompareService<InnerOff>, InnerOff>;
    type Typing = ryo_plan::TypingService<
        CatalogService,
        DescriptionService,
        TermsService,
        ryo_plan::factory::QuerySessions<InnerOff>,
    >;
    type Passes = PassesService<InnerOff>;
    type Partition = PartitionService<InnerOff>;
    type Instruments = InnerOff;
}

impl ryo_plan::lower::interface::MergeSessionsServicePort for PointLowerEnv {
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

/// Scripted language port for point tests.
struct PointLanguage(KindVocabularies);

impl LanguagePort for PointLanguage {
    type Instruments = TestInstruments;
    fn kind_vocabularies(&self) -> KindVocabularies {
        self.0.clone()
    }

    fn connections(&self) -> &[LanguageConnection] {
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

/// Scripted `ryo_plan::lower::interface::Lower` mock to drive uncompilable and unknown-kind traces directly.
struct ScriptedLower(Mutex<VecDeque<Result<JudgedQuery, PlanError>>>);

impl Lower for ScriptedLower {
    fn judge(
        &self,
        _query: &CheckedQuery,
        _kinds: &KindVocabularies,
    ) -> Result<JudgedQuery, PlanError> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop_front()
            .expect("scripted lower response available")
    }

    fn logical<T>(
        &self,
        _plan: &Plan,
        _worker_rules: &[WorkerRule],
        _visit: impl FnOnce(&LogicalProgram<'_>, StepNodes) -> T,
    ) -> T {
        panic!("validate must not call logical")
    }

    fn lower(&self, _request: LowerRequest<'_>) -> Plan {
        panic!("validate must not call lower")
    }
}

/// Builds a `ValidateRequest` from raw query text.
fn request_for(source: &str) -> ValidateRequest {
    ValidateRequest {
        observations: Vec::new(),
        text: RyoQlQuery::try_from(QueryView::from(source)).expect("query parses"),
        named: Vec::new(),
        hosted: Vec::new(),
    }
}

/// Stable measuring points and outcomes asserted across traces.
struct ExpectedPoints {
    /// Outer `validate.validate` point.
    validate: PointName,
    /// `validate.validate.kinds` point.
    kinds: PointName,
    /// Schema merge before checking.
    declarations: PointName,
    /// `validate.validate.check` point.
    check: PointName,
    /// Concrete ryoql adapter dispatch.
    ryoql: PointName,
    /// `validate.validate.judge` point.
    judge: PointName,
    /// Concrete plan adapter dispatch.
    plan: PointName,
    /// `validate.validate.locate` point.
    locate: PointName,
    /// `validate.validate.summary` point.
    summary: PointName,
    /// `valid` outcome.
    valid: OutcomeName,
    /// `refused` outcome.
    refused: OutcomeName,
    /// `uncompilable` outcome.
    uncompilable: OutcomeName,
    /// `unknown_kind` outcome.
    unknown_kind: OutcomeName,
}

/// Verifies every enter/leave pair in `events` is strictly balanced as a stack.
fn assert_balanced(events: &[RecordedEvent]) {
    let mut stack: Vec<PointName> = Vec::new();
    for event in events {
        match event {
            RecordedEvent::Entered(point) => stack.push(*point),
            RecordedEvent::Left(point, counts) => {
                assert!(counts.is_empty(), "validate points emit empty row counts");
                assert_eq!(
                    stack.pop(),
                    Some(*point),
                    "mismatched leave for point {point:?}"
                );
            }
            RecordedEvent::Answered(_, _) => {}
        }
    }
    assert!(stack.is_empty(), "unclosed measuring points: {stack:?}");
}

/// Build the production checker with internal clocks disabled for point isolation.
fn point_checker() -> CheckService<PointCheckEnv> {
    CheckService::<PointCheckEnv>::new(
        RyoQlSyntaxService::new(
            ryo_ryoql::ProgramTextService::new(
                ryo_ryoql::ProgramLineService::new(
                    ryo_ryoql::QuerySyntaxService::new(
                        ryo_ryoql::QueryTokensService::new(InnerOff),
                        InnerOff,
                    ),
                    ryo_ryoql::QueryTokensService::new(InnerOff),
                    InnerOff,
                ),
                ryo_ryoql::ProgramIdentityService::new(InnerOff),
                InnerOff,
            ),
            InnerOff,
        ),
        CatalogService,
        OperatorCatalogService::new(ryo_operators::OperatorItems::all(), InnerOff),
        ryo_ryoql::ConditionSitesService::new(InnerOff),
        ryo_ryoql::ObservationInputsService::new(InnerOff),
        ryo_ryoql::ValidationService::new(
            CatalogService,
            OperatorCatalogService::new(ryo_operators::OperatorItems::all(), InnerOff),
            InnerOff,
        ),
        InnerOff,
    )
}

/// Bind the real planner with its internal clocks disabled for point isolation.
fn point_lower() -> LowerService<PointLowerEnv> {
    ryo_plan::factory::new(LowerParts {
        sessions: PointLowerEnv {
            catalog: CatalogService,
            operators: OperatorCatalogService::new(ryo_operators::OperatorItems::all(), InnerOff),
            instruments: InnerOff,
        },
        expand: {
            let arguments = ArgumentsService::new(InnerOff);
            let parsers = ParsersService::new(arguments.clone(), InnerOff);
            let text = TextOpsService::new(arguments.clone(), parsers.clone(), InnerOff);
            let calls = OperatorsService::new(arguments.clone(), parsers, text, InnerOff);
            ryo_plan::ExpansionService::new(
                CatalogService,
                OperatorCatalogService::new(ryo_operators::OperatorItems::all(), InnerOff),
                arguments,
                calls,
                InnerOff,
            )
        },
        kind_check: ryo_plan::KindCheckService::new(
            CatalogService,
            CompareService::new(ryo_operators::FunctionItems::all(), InnerOff),
            InnerOff,
        ),
        typing: ryo_plan::factory::new((
            CatalogService,
            DescriptionService,
            TermsService,
            ryo_plan::factory::QuerySessions(InnerOff),
        ))
        .typing(),
        passes: PassesService::new(InnerOff),
        partition: PartitionService::new(InnerOff),
        instruments: InnerOff,
    })
    .lower()
}

/// Drives real check + real lower traces (success and front check refusal).
fn record_real_traces(kit: &TestInstruments, pts: &ExpectedPoints, all: &mut Vec<RecordedEvent>) {
    let check_svc = point_checker();
    let lower_svc = point_lower();
    let validator = ryo_validate::factory::new((
        ryo_validate::factory::new((check_svc, kit.clone())).check(),
        ryo_validate::factory::new((lower_svc, kit.clone())).judge(),
        ryo_validate::factory::new((
            PointLanguage(KindVocabularies(vec![KindVocabulary {
                language: LanguageName::from(String::from("demo")),
                kinds: vec![KindWord::from(String::from("function_item"))],
                fields: Vec::new(),
                fixed: Vec::new(),
            }])),
            kit.clone(),
        ))
        .languages(),
        kit.clone(),
    ))
    .validate();

    let valid_res = validator.validate(request_for(
        "let nodes = select id, kind from \"syntax-tree\" where kind = \"function_item\";\nemit nodes subject id key(id);",
    ));
    assert!(valid_res.is_ok(), "valid query must succeed");
    let success_events = kit.drain_events();
    assert_balanced(&success_events);
    let expected_success = [
        RecordedEvent::Entered(pts.validate),
        RecordedEvent::Entered(pts.kinds),
        RecordedEvent::Left(pts.kinds, Vec::new()),
        RecordedEvent::Entered(pts.declarations),
        RecordedEvent::Left(pts.declarations, Vec::new()),
        RecordedEvent::Entered(pts.check),
        RecordedEvent::Entered(pts.ryoql),
        RecordedEvent::Left(pts.ryoql, Vec::new()),
        RecordedEvent::Left(pts.check, Vec::new()),
        RecordedEvent::Entered(pts.judge),
        RecordedEvent::Entered(pts.plan),
        RecordedEvent::Left(pts.plan, Vec::new()),
        RecordedEvent::Left(pts.judge, Vec::new()),
        RecordedEvent::Entered(pts.summary),
        RecordedEvent::Left(pts.summary, Vec::new()),
        RecordedEvent::Answered(pts.validate, pts.valid),
        RecordedEvent::Left(pts.validate, Vec::new()),
    ];
    assert_eq!(
        success_events.as_slice(),
        expected_success.as_slice(),
        "success trace must match exact point and outcome order"
    );
    all.extend(success_events);

    let refused_res = validator.validate(request_for(
        "let rows = select * from \"missing-relation\";\nemit rows subject id key(id);",
    ));
    assert!(
        matches!(refused_res, Err(ValidateError::Refused { .. })),
        "missing relation must be refused"
    );
    let refusal_events = kit.drain_events();
    assert_balanced(&refusal_events);
    let expected_refusal = [
        RecordedEvent::Entered(pts.validate),
        RecordedEvent::Entered(pts.kinds),
        RecordedEvent::Left(pts.kinds, Vec::new()),
        RecordedEvent::Entered(pts.declarations),
        RecordedEvent::Left(pts.declarations, Vec::new()),
        RecordedEvent::Entered(pts.check),
        RecordedEvent::Entered(pts.ryoql),
        RecordedEvent::Left(pts.ryoql, Vec::new()),
        RecordedEvent::Left(pts.check, Vec::new()),
        RecordedEvent::Answered(pts.validate, pts.refused),
        RecordedEvent::Left(pts.validate, Vec::new()),
    ];
    assert_eq!(
        refusal_events.as_slice(),
        expected_refusal.as_slice(),
        "front refusal must emit refused outcome and skip judge/locate/summary"
    );
    all.extend(refusal_events);
}

/// Drives unknown-kind and uncompilable traces through metered adapters over scripted lower.
fn record_scripted_traces(
    kit: &TestInstruments,
    pts: &ExpectedPoints,
    all: &mut Vec<RecordedEvent>,
) {
    let check_svc = point_checker();
    let scripted_lower = ScriptedLower(Mutex::new(
        vec![
            Err(PlanError::UnknownKind(UnknownKind {
                word: KindWord::from(String::from("function_item")),
                languages: vec![LanguageName::from(String::from("demo"))],
            })),
            Err(PlanError::MissingEmit),
            Ok(JudgedQuery {
                steps: StepCount::from(1_u64),
                headings: Vec::new(),
            }),
        ]
        .into(),
    ));
    let validator = ryo_validate::factory::new((
        ryo_validate::factory::new((check_svc, kit.clone())).check(),
        ryo_validate::factory::new((scripted_lower, kit.clone())).judge(),
        ryo_validate::factory::new((PointLanguage(KindVocabularies(Vec::new())), kit.clone()))
            .languages(),
        kit.clone(),
    ))
    .validate();

    let unknown_res = validator.validate(request_for(
        "let nodes = select id, kind from \"syntax-tree\" where kind = \"function_item\";\nemit nodes subject id key(id);",
    ));
    assert!(
        matches!(unknown_res, Err(ValidateError::UnknownKind { .. })),
        "unknown kind trace must return UnknownKind"
    );
    let unknown_events = kit.drain_events();
    assert_balanced(&unknown_events);
    let expected_unknown = [
        RecordedEvent::Entered(pts.validate),
        RecordedEvent::Entered(pts.kinds),
        RecordedEvent::Left(pts.kinds, Vec::new()),
        RecordedEvent::Entered(pts.declarations),
        RecordedEvent::Left(pts.declarations, Vec::new()),
        RecordedEvent::Entered(pts.check),
        RecordedEvent::Entered(pts.ryoql),
        RecordedEvent::Left(pts.ryoql, Vec::new()),
        RecordedEvent::Left(pts.check, Vec::new()),
        RecordedEvent::Entered(pts.judge),
        RecordedEvent::Entered(pts.plan),
        RecordedEvent::Left(pts.plan, Vec::new()),
        RecordedEvent::Left(pts.judge, Vec::new()),
        RecordedEvent::Entered(pts.locate),
        RecordedEvent::Left(pts.locate, Vec::new()),
        RecordedEvent::Answered(pts.validate, pts.unknown_kind),
        RecordedEvent::Left(pts.validate, Vec::new()),
    ];
    assert_eq!(
        unknown_events.as_slice(),
        expected_unknown.as_slice(),
        "unknown kind trace must enter locate and record unknown_kind outcome"
    );
    all.extend(unknown_events);

    let uncompilable_res = validator.validate(request_for(
        "let nodes = select id, kind from \"syntax-tree\" where kind = \"function_item\";\nemit nodes subject id key(id);",
    ));
    assert!(
        matches!(uncompilable_res, Err(ValidateError::Uncompilable { .. })),
        "missing emit trace must return Uncompilable"
    );
    let uncompilable_events = kit.drain_events();
    assert_balanced(&uncompilable_events);
    let expected_uncompilable = [
        RecordedEvent::Entered(pts.validate),
        RecordedEvent::Entered(pts.kinds),
        RecordedEvent::Left(pts.kinds, Vec::new()),
        RecordedEvent::Entered(pts.declarations),
        RecordedEvent::Left(pts.declarations, Vec::new()),
        RecordedEvent::Entered(pts.check),
        RecordedEvent::Entered(pts.ryoql),
        RecordedEvent::Left(pts.ryoql, Vec::new()),
        RecordedEvent::Left(pts.check, Vec::new()),
        RecordedEvent::Entered(pts.judge),
        RecordedEvent::Entered(pts.plan),
        RecordedEvent::Left(pts.plan, Vec::new()),
        RecordedEvent::Left(pts.judge, Vec::new()),
        RecordedEvent::Answered(pts.validate, pts.uncompilable),
        RecordedEvent::Left(pts.validate, Vec::new()),
    ];
    assert_eq!(
        uncompilable_events.as_slice(),
        expected_uncompilable.as_slice(),
        "uncompilable trace must record uncompilable outcome without summary or locate"
    );
    all.extend(uncompilable_events);
}

/// Plain custom `CheckOutboundPort` with no instrumentation of its own, isolating validation and its resolver from adapter measurements.
struct PlainCheck(CheckService<PointCheckEnv>);

impl CheckOutboundPort for PlainCheck {
    fn check(&self, request: QueryRequest) -> Result<CheckedQuery, CheckError> {
        Check::check(&self.0, request)
    }

    fn summary(&self, checked: &CheckedQuery) -> QuerySummary {
        Check::summary(&self.0, checked)
    }

    fn locate(&self, checked: &CheckedQuery, word: QueryView<'_>) -> Attribution {
        Check::locate(&self.0, checked, word)
    }
}

/// Plain custom `JudgeOutboundPort` with no instrumentation of its own.
struct PlainJudge(Mutex<VecDeque<Result<JudgedQuery, PlanError>>>);

impl JudgeOutboundPort for PlainJudge {
    fn judge(
        &self,
        _checked: &CheckedQuery,
        _kinds: &KindVocabularies,
    ) -> Result<JudgedQuery, PlanError> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop_front()
            .expect("plain judge response available")
    }
}

/// Proves all 6 `validate.validate*` points fire even when custom uninstrumented ports are injected.
fn record_custom_port_traces(
    kit: &TestInstruments,
    pts: &ExpectedPoints,
    all: &mut Vec<RecordedEvent>,
) {
    let check_svc = point_checker();
    let validator = ryo_validate::factory::new((
        PlainCheck(check_svc),
        PlainJudge(Mutex::new(
            vec![
                Ok(JudgedQuery {
                    steps: StepCount::from(2_u64),
                    headings: Vec::new(),
                }),
                Err(PlanError::UnknownKind(UnknownKind {
                    word: KindWord::from(String::from("function_item")),
                    languages: vec![LanguageName::from(String::from("demo"))],
                })),
            ]
            .into(),
        )),
        ryo_validate::factory::new((PointLanguage(KindVocabularies(Vec::new())), kit.clone()))
            .languages(),
        kit.clone(),
    ))
    .validate();

    let ok_res = validator.validate(request_for(
        "let nodes = select id, kind from \"syntax-tree\" where kind = \"function_item\";\nemit nodes subject id key(id);",
    ));
    assert!(ok_res.is_ok(), "plain port success must succeed");
    let ok_events = kit.drain_events();
    assert_balanced(&ok_events);
    let expected_ok = [
        RecordedEvent::Entered(pts.validate),
        RecordedEvent::Entered(pts.kinds),
        RecordedEvent::Left(pts.kinds, Vec::new()),
        RecordedEvent::Entered(pts.declarations),
        RecordedEvent::Left(pts.declarations, Vec::new()),
        RecordedEvent::Entered(pts.check),
        RecordedEvent::Left(pts.check, Vec::new()),
        RecordedEvent::Entered(pts.judge),
        RecordedEvent::Left(pts.judge, Vec::new()),
        RecordedEvent::Entered(pts.summary),
        RecordedEvent::Left(pts.summary, Vec::new()),
        RecordedEvent::Answered(pts.validate, pts.valid),
        RecordedEvent::Left(pts.validate, Vec::new()),
    ];
    assert_eq!(
        ok_events.as_slice(),
        expected_ok.as_slice(),
        "custom uninstrumented ports must still emit all success points via the validator"
    );
    all.extend(ok_events);

    let unknown_res = validator.validate(request_for(
        "let nodes = select id, kind from \"syntax-tree\" where kind = \"function_item\";\nemit nodes subject id key(id);",
    ));
    assert!(
        matches!(unknown_res, Err(ValidateError::UnknownKind { .. })),
        "plain port unknown kind must return UnknownKind"
    );
    let unknown_events = kit.drain_events();
    assert_balanced(&unknown_events);
    let expected_unknown = [
        RecordedEvent::Entered(pts.validate),
        RecordedEvent::Entered(pts.kinds),
        RecordedEvent::Left(pts.kinds, Vec::new()),
        RecordedEvent::Entered(pts.declarations),
        RecordedEvent::Left(pts.declarations, Vec::new()),
        RecordedEvent::Entered(pts.check),
        RecordedEvent::Left(pts.check, Vec::new()),
        RecordedEvent::Entered(pts.judge),
        RecordedEvent::Left(pts.judge, Vec::new()),
        RecordedEvent::Entered(pts.locate),
        RecordedEvent::Left(pts.locate, Vec::new()),
        RecordedEvent::Answered(pts.validate, pts.unknown_kind),
        RecordedEvent::Left(pts.validate, Vec::new()),
    ];
    assert_eq!(
        unknown_events.as_slice(),
        expected_unknown.as_slice(),
        "custom uninstrumented ports must still emit locate via the validator"
    );
    all.extend(unknown_events);
}

#[test]
fn validate_enters_every_point() {
    let pts = ExpectedPoints {
        validate: instrumentation::point_literal(b"validate.validate"),
        declarations: instrumentation::point_literal(b"validate.declarations"),
        kinds: instrumentation::point_literal(b"validate.validate.kinds"),
        ryoql: instrumentation::point_literal(b"validate.check.ryoql"),
        check: instrumentation::point_literal(b"validate.validate.check"),
        plan: instrumentation::point_literal(b"validate.judge.plan"),
        judge: instrumentation::point_literal(b"validate.validate.judge"),
        locate: instrumentation::point_literal(b"validate.validate.locate"),
        summary: instrumentation::point_literal(b"validate.validate.summary"),
        valid: instrumentation::outcome_literal(b"valid"),
        refused: instrumentation::outcome_literal(b"refused"),
        uncompilable: instrumentation::outcome_literal(b"uncompilable"),
        unknown_kind: instrumentation::outcome_literal(b"unknown_kind"),
    };
    let kit = TestInstruments::default();
    let mut all_events = Vec::new();
    record_real_traces(&kit, &pts, &mut all_events);
    record_scripted_traces(&kit, &pts, &mut all_events);
    record_custom_port_traces(&kit, &pts, &mut all_events);

    for point in [
        pts.validate,
        pts.kinds,
        pts.declarations,
        pts.check,
        pts.ryoql,
        pts.judge,
        pts.plan,
        pts.locate,
        pts.summary,
    ] {
        let entered = all_events
            .iter()
            .filter(|event| **event == RecordedEvent::Entered(point))
            .count();
        let left = all_events
            .iter()
            .filter(|event| **event == RecordedEvent::Left(point, Vec::new()))
            .count();
        assert!(entered > 0, "point {point:?} was never entered");
        assert_eq!(entered, left, "point {point:?} enter/leave mismatch");
    }
}

/// Check that the declaration span belongs to the injected resolver, including on refusal.
#[test]
fn declaration_span_follows_the_resolver_recorder() {
    use instrumentation::recording::Recorder;

    let root = Recorder::default();
    let detached = Recorder::default();
    let validate = |resolver_kit: Recorder| {
        let validator = ryo_validate::factory::new((
            PlainCheck(point_checker()),
            PlainJudge(Mutex::new(VecDeque::new())),
            ryo_validate::factory::new((
                ryo_language::LanguagePortService::new(
                    ryo_language::Languages::default(),
                    resolver_kit.clone(),
                ),
                resolver_kit,
            ))
            .languages(),
            root.clone(),
        ))
        .validate();
        assert!(matches!(
            validator.validate(request_for("let = ;")),
            Err(ValidateError::Refused { .. })
        ));
    };
    let calls = |kit: &Recorder, point: &str| {
        let snapshot = kit.snapshot().expect("all validation spans are balanced");
        let worker = snapshot
            .threads
            .get(&std::thread::current().id())
            .expect("current thread recorded");
        worker.points.get(point).map(|entry| entry.calls)
    };
    let request_point = "validate.validate";
    let declaration_point = "validate.declarations";
    validate(root.clone());
    assert_eq!(calls(&root, request_point), Some(1));
    assert_eq!(calls(&root, declaration_point), Some(1));
    // Disconnect only the resolver. Validation still runs, but its second declaration
    // must be absent from the root and attributable to the other recorder.
    validate(detached.clone());
    assert_eq!(calls(&root, request_point), Some(2));
    assert_eq!(calls(&root, declaration_point), Some(1));
    assert_eq!(calls(&detached, declaration_point), Some(1));
    assert_eq!(calls(&detached, request_point), None);
}
