//! Integration proof that `validate` enters and balances every declared measuring point.

#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "integration test doubles panic fast if unexpected trait methods or missing scripts occur"
)]
use instrumentation::{Instruments, MeasurementCount, OutcomeName, PointName};
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::{FilePath, ProjectEntries};
use ryo_language::connection::concepts::language_connection::types::LanguageConnection;
use ryo_language::connection::concepts::language_port::errors::LanguageError;
use ryo_language::connection::concepts::language_port::types::{
    ManifestReading, ProjectAnswer, ProjectToRead,
};
use ryo_language::connection::concepts::vocabulary::types::{LinkedNames, UnknownReasons};
use ryo_language::{LanguagePort, ProjectFileRows};
use ryo_operators::run::types::StepCount;
use ryo_operators::{
    CompareService, FunctionItems, LogicalProgram, OperatorCatalogService, OperatorItems,
};
use ryo_plan::KindCheckService;
use ryo_plan::lower::errors::PlanError;
use ryo_plan::lower::interface::{LowerServicePort, MergeServicePort, MergeSessionsServicePort};
use ryo_plan::lower::types::{
    JudgedQuery, LowerParts, LowerRequest, Plan, StepNodes, UnknownKind, WorkerRule,
};
use ryo_relations::CatalogService;
use ryo_relations::description::types::{KindVocabularies, KindVocabulary, KindWord, LanguageName};
use ryo_ryoql::ryo_ql_syntax::types::RyoQlQuery;
use ryo_ryoql::{
    CheckEnv, CheckService, CheckedQuery, ConditionSitesService, ObservationInputsService,
    ProgramIdentityService, ProgramLineService, ProgramTextService, QuerySyntaxService,
    QueryTokensService, QueryView, RyoQlSyntaxEnv, RyoQlSyntaxService, ValidationService,
};
use ryo_validate::inbound::use_cases::validate::errors::ValidateError;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase as _;
use ryo_validate::inbound::use_cases::validate::types::ValidateRequest;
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
    type Documents = ProgramTextService<
        ProgramLineService<
            QuerySyntaxService<QueryTokensService<Self::Instruments>, Self::Instruments>,
            QueryTokensService<Self::Instruments>,
            Self::Instruments,
        >,
        ProgramIdentityService<Self::Instruments>,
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
    type Conditions = ConditionSitesService<Self::Instruments>;
    type ObservationInputs = ObservationInputsService<Self::Instruments>;
    type Validation = ValidationService<Self::Catalog, Self::Operators, Self::Instruments>;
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

impl MergeSessionsServicePort for PointLowerEnv {
    fn merge(&self) -> impl MergeServicePort {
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
        _writer: &mut ProjectFileRows,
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

/// Scripted `ryo_plan::lower::interface::LowerServicePort` mock to drive uncompilable and unknown-kind traces directly.
struct ScriptedLower(Mutex<VecDeque<Result<JudgedQuery, PlanError>>>);

impl LowerServicePort for ScriptedLower {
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
            ProgramTextService::new(
                ProgramLineService::new(
                    QuerySyntaxService::new(QueryTokensService::new(InnerOff), InnerOff),
                    QueryTokensService::new(InnerOff),
                    InnerOff,
                ),
                ProgramIdentityService::new(InnerOff),
                InnerOff,
            ),
            InnerOff,
        ),
        CatalogService,
        OperatorCatalogService::new(OperatorItems::all(), InnerOff),
        ConditionSitesService::new(InnerOff),
        ObservationInputsService::new(InnerOff),
        ValidationService::new(
            CatalogService,
            OperatorCatalogService::new(OperatorItems::all(), InnerOff),
            InnerOff,
        ),
        InnerOff,
    )
}

/// Bind the real planner with its internal clocks disabled for point isolation.
fn point_lower() -> impl LowerServicePort {
    ryo_plan::factory::new(LowerParts {
        sessions: PointLowerEnv {
            catalog: CatalogService,
            operators: OperatorCatalogService::new(OperatorItems::all(), InnerOff),
            instruments: InnerOff,
        },
        expand: {
            let arguments = ryo_plan::factory::new(InnerOff).arguments();
            let parsers = ryo_plan::factory::new((arguments.clone(), InnerOff)).parsers();
            let text =
                ryo_plan::factory::new((arguments.clone(), parsers.clone(), InnerOff)).text_ops();
            let calls = ryo_plan::factory::new((arguments.clone(), parsers, text, InnerOff))
                .operator_calls();
            ryo_plan::factory::new((
                CatalogService,
                OperatorCatalogService::new(OperatorItems::all(), InnerOff),
                arguments,
                calls,
                InnerOff,
            ))
            .expansion()
        },
        kind_check: KindCheckService::new(
            CatalogService,
            CompareService::new(FunctionItems::all(), InnerOff),
            InnerOff,
        ),
        typing: ryo_plan::factory::new((
            ryo_relations::factory::new(InnerOff).catalog(),
            ryo_plan::factory::new(InnerOff).sessions(),
        ))
        .typing(),
        passes: ryo_plan::factory::new(InnerOff).passes(),
        partition: ryo_plan::factory::new(InnerOff).partition(),
        instruments: InnerOff,
    })
    .lower()
}

/// Drives real check + real lower traces (success and front check refusal).
fn record_real_traces(kit: &TestInstruments, pts: &ExpectedPoints, all: &mut Vec<RecordedEvent>) {
    let check_svc = point_checker();
    let lower_svc = point_lower();
    let validator = ryo_validate::factory::new(
        check_svc,
        lower_svc,
        PointLanguage(KindVocabularies(vec![KindVocabulary {
            language: LanguageName::from(String::from("demo")),
            kinds: vec![KindWord::from(String::from("function_item"))],
            fields: Vec::new(),
            fixed: Vec::new(),
        }])),
        kit.clone(),
    );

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
    let validator = ryo_validate::factory::new(
        check_svc,
        scripted_lower,
        PointLanguage(KindVocabularies(Vec::new())),
        kit.clone(),
    );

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
