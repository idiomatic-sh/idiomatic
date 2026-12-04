// Compile probes of inbound/validate: its listed interface used the way the moved code uses it.
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};

use ryo_measure::{Instruments, InstrumentsOff, OutcomeName, RowsIn, RowsOut};
use ryo_plan::{JudgedQuery, Lower, PlanError};
use ryo_relations::KindVocabularies;
use ryo_ryoql::{
    Attribution, ByteOffset, Check, CheckError, CheckedQuery, QueryRequest, QuerySpan, QueryView, RefusalMessage,
    RefusedQuery,
};
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase;
use ryo_validate::inbound::use_cases::validate::types::ValidatePoint;
use ryo_validate::inbound::use_cases::validate::use_case::{ValidatePorts, ValidateUseCaseImpl};
use ryo_validate::{CheckPort, JudgePort, ValidateError, ValidateReport, ValidateRequest};

/// Findings 5/13, M3.22: reproduce the SDK location guard (sdk/resources/query/validate/schemas.rs:211-221).
fn located_text(inner: String, origin: &Attribution) -> String {
    if let Attribution::Located(place) = origin {
        let source: &str = place.source_id.text().into();
        if source != "<query>" || !place.trace.sites().is_empty() {
            let offset = usize::from(place.span.start);
            return format!("{inner} in query source `{source}` at byte {offset}");
        }
    }
    inner
}

/// M3.22: all three inner texts and origins are accessible (sdk/src/domain/query/errors.rs:92).
fn sdk_text(error: &ValidateError) -> String {
    match error {
        ValidateError::Refused { error } | ValidateError::Uncompilable { error } => {
            located_text(error.to_string(), &error.origin)
        }
        ValidateError::UnknownKind { reason, origin } => located_text(reason.to_string(), origin),
    }
}

/// Ledger L28 (proof): the inner refusal implements Display (mirrors `let mut message = error.to_string();`
/// @2a207464c:crates/ryo/cli/src/output.rs:200).
fn refusal_text(refused: &RefusedQuery) -> String {
    refused.to_string()
}

/// Finding 18/M3.22: exercise Display, Debug, Clone and equality (mirrors `Err(error) => format!("ERR
/// {error:?}"),` @2a207464c:crates/ryo/crates/sdk/tests/validate_contract.rs:102).
fn printed(error: &ValidateError) -> (String, String, bool) {
    let copy = error.clone();
    (error.to_string(), format!("{error:?}"), copy == *error)
}

/// Finding 18/L64: exercise report Debug, Clone and equality (mirrors `Ok(report) => format!("OK
/// {report:?}"),` @2a207464c:crates/ryo/crates/sdk/tests/validate_contract.rs:101).
fn reported(report: &ValidateReport) -> (String, bool) {
    (format!("{report:?}"), report.clone() == *report)
}

/// Findings 1 to 4 and notes 1, 2: the moved body over the listed ports, as build 139 orders it: the kinds asked first on
/// every call, then the checks, then `judge`, each `PlanError` mapped to its variant, the unknown word located through
/// `locate` (mirrors `.typecheck_kinds(asked, &self.language.kind_vocabularies())`
/// @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/validate/use_case.rs:51).
fn moved_validate<I: Instruments>(
    ports: &ValidatePorts<I>,
    request: ValidateRequest,
) -> Result<ValidateReport, ValidateError> {
    let whole = ports.instruments.enter(ValidatePoint::Validate.into());
    let answer = checked_verdict(ports, request);
    let outcome = match &answer {
        Ok(_) => "valid",
        Err(ValidateError::Refused { .. }) => "refused",
        Err(ValidateError::Uncompilable { .. }) => "uncompilable",
        Err(ValidateError::UnknownKind { .. }) => "unknown_kind",
    };
    ports
        .instruments
        .outcome(ValidatePoint::Validate.into(), OutcomeName::from(outcome));
    ports.instruments.leave(whole, RowsIn::from(0), RowsOut::from(0));
    answer
}

/// M3.20/21: the inner verdict can return early while the outer measurement always finishes (typecheck/use_case.rs:128).
fn checked_verdict<I: Instruments>(
    ports: &ValidatePorts<I>,
    request: ValidateRequest,
) -> Result<ValidateReport, ValidateError> {
    let kinds_start = ports.instruments.enter(ValidatePoint::Kinds.into());
    let kinds = ports.language.kind_vocabularies();
    ports.instruments.leave(kinds_start, RowsIn::from(0), RowsOut::from(0));
    let span = QuerySpan {
        start: ByteOffset::from(0),
        end: ByteOffset::from(<&str>::from(request.text.root()).len()),
    };
    let check_start = ports.instruments.enter(ValidatePoint::Check.into());
    let linked = ports
        .language
        .connections()
        .iter()
        .flat_map(|c| c.walk().named_declarations());
    let declarations = linked.map(|decl| ryo_ryoql::NamedRelationSchema {
        name: ryo_relations::RelationName(<&str>::from(decl.name).into()),
        columns: decl
            .columns
            .iter()
            .map(|col| ryo_table::ShapeColumn {
                name: ryo_table::ColumnName(<&str>::from(col.name).into()),
                kind: col.kind,
            })
            .collect(),
    });
    let mut named = Vec::<ryo_ryoql::NamedRelationSchema>::new();
    for schema in request.named.into_iter().chain(declarations) {
        if let Some(first) = named.iter().find(|first| first.name == schema.name) {
            if first != &schema {
                ports.instruments.leave(check_start, RowsIn::from(0), RowsOut::from(0));
                let message = format!("incompatible named relation {}", schema.name.0).into();
                return Err(ValidateError::Refused {
                    error: CheckError::Invalid { span, message }.into(),
                });
            }
        } else {
            named.push(schema);
        }
    }
    let asked = QueryRequest {
        named,
        text: request.text,
        hosted: request.hosted,
        observations: request.observations,
    };
    let checked = ports.check.check(asked);
    ports.instruments.leave(check_start, RowsIn::from(0), RowsOut::from(0));
    let checked = checked.map_err(|error| ValidateError::Refused { error: error.into() })?;
    let judge_start = ports.instruments.enter(ValidatePoint::Judge.into());
    let judged = ports.judge.judge(&checked, &kinds);
    let steps = judged.as_ref().map_or(0, |each: &JudgedQuery| u64::from(each.steps));
    ports
        .instruments
        .leave(judge_start, RowsIn::from(0), RowsOut::from(steps));
    match judged {
        Ok(judged) => {
            let summary = ports.check.summary(&checked);
            Ok(ValidateReport {
                relations: summary.relations,
                operators: summary.operators,
                steps: judged.steps,
            })
        }
        Err(PlanError::Refused(error)) => Err(ValidateError::Refused { error: error.into() }),
        Err(PlanError::UnknownKind(unknown)) => {
            let locate_start = ports.instruments.enter(ValidatePoint::Locate.into());
            let origin = ports.check.locate(&checked, QueryView::from(unknown.word.0.as_ref()));
            ports.instruments.leave(locate_start, RowsIn::from(0), RowsOut::from(0));
            let reason = PlanError::UnknownKind(unknown).to_string().into();
            Err(ValidateError::UnknownKind { reason, origin })
        }
        Err(
            refusal @ (PlanError::Admission(_)
            | PlanError::Unplanned(_)
            | PlanError::MissingEmit
            | PlanError::UnplannedPack(_)),
        ) => Err(ValidateError::Uncompilable {
            error: CheckError::Invalid {
                span,
                message: refusal.to_string().into(),
            }
            .into(),
        }),
    }
}

/// Findings 3/16/25. The port contract's fake of `CheckPort`: scripted answers and the requests it was asked, behind a `Mutex` so the
/// fake is `Send + Sync` as the port requires (mirrors `typecheck: Arc<dyn TypecheckUseCase>,`
/// @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/validate/use_case.rs:20).
struct CheckFake {
    /// Order observed across ports.
    log: CallLog,
    /// The answers `check` gives, in call order.
    answers: Mutex<VecDeque<Result<CheckedQuery, CheckError>>>,
    /// Owned summaries supplied only on successful verdicts.
    summaries: Mutex<VecDeque<ryo_ryoql::QuerySummary>>,
    /// The requests `check` was asked.
    asked: Mutex<Vec<QueryRequest>>,
    /// The place `locate` answers.
    place: Attribution,
    /// How many times `locate` was asked.
    located: Mutex<u64>,
}

impl CheckPort for CheckFake {
    fn check(&self, request: QueryRequest) -> Result<CheckedQuery, CheckError> {
        record(&self.log, "check");
        self.asked.lock().unwrap_or_else(PoisonError::into_inner).push(request);
        self.answers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop_front()
            .unwrap_or_else(|| {
                Err(CheckError::ObservationInputs {
                    message: RefusalMessage::default(),
                })
            })
    }
    fn summary(&self, _checked: &CheckedQuery) -> ryo_ryoql::QuerySummary {
        record(&self.log, "summary");
        self.summaries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop_front()
            .unwrap_or_else(|| ryo_ryoql::QuerySummary {
                relations: Vec::new(),
                operators: Vec::new(),
            })
    }
    fn locate(&self, _checked: &CheckedQuery, _word: QueryView<'_>) -> Attribution {
        record(&self.log, "locate");
        *self.located.lock().unwrap_or_else(PoisonError::into_inner) += 1;
        self.place.clone()
    }
}

/// Findings 3/16/25. The port contract's fake of `JudgePort`: scripted answers and the vocabularies it was handed, shared through an
/// `Arc` with the test that reads them (mirrors `.typecheck_kinds(asked, &self.language.kind_vocabularies())`
/// @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/validate/use_case.rs:51).
struct JudgeFake {
    /// Order observed across ports.
    log: CallLog,
    /// The answers `judge` gives, in call order.
    answers: Mutex<VecDeque<Result<JudgedQuery, PlanError>>>,
    /// How many languages each call's vocabularies held, read by the test.
    handed: Arc<Mutex<Vec<usize>>>,
}

impl JudgePort for JudgeFake {
    fn judge(&self, _checked: &CheckedQuery, kinds: &KindVocabularies) -> Result<JudgedQuery, PlanError> {
        record(&self.log, "judge");
        self.handed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(kinds.0.len());
        self.answers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop_front()
            .unwrap_or(Err(PlanError::MissingEmit))
    }
}

/// Finding 6: sibling factory constructs the internal adapter (core/validate/use_case.rs:35).
mod check {
    pub(crate) mod adapters {
        pub(crate) mod ryoql {
            pub(crate) mod adapter {
                use super::super::super::super::*;
                /// Findings 6/15. The private `CheckRyoqlAdapter`: a pass-through over any `Check`, `Send + Sync` because `Check` is (mirrors
                /// `.typecheck_kinds(asked, &self.language.kind_vocabularies())`
                /// @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/validate/use_case.rs:51).
                pub(crate) struct CheckRyoqlAdapter<C> {
                    /// ryoql's check service, handed in by the edge.
                    pub(crate) check: C,
                }

                impl<C: Check> CheckPort for CheckRyoqlAdapter<C> {
                    fn check(&self, request: QueryRequest) -> Result<CheckedQuery, CheckError> {
                        self.check.check(request)
                    }
                    fn summary(&self, checked: &CheckedQuery) -> ryo_ryoql::QuerySummary {
                        self.check.summary(checked)
                    }
                    fn locate(&self, checked: &CheckedQuery, word: QueryView<'_>) -> Attribution {
                        self.check.locate(checked, word)
                    }
                }
            }
        }
    }
    pub(crate) mod factory {
        use super::super::{Check, CheckPort};
        use super::adapters::ryoql::adapter::CheckRyoqlAdapter;
        /// Build the internal adapter with visibility confined to this crate.
        pub(crate) fn ryoql<C: Check>(check: C) -> impl CheckPort {
            CheckRyoqlAdapter { check }
        }
    }
}

/// Finding 6: sibling factory constructs the internal adapter (core/validate/use_case.rs:35).
mod judge {
    pub(crate) mod adapters {
        pub(crate) mod plan {
            pub(crate) mod adapter {
                use super::super::super::super::*;
                /// Findings 6/15. The private `JudgePlanAdapter`: generic over `Lower`, which is not object safe (mirrors `let (plan, steps) =
                /// keeper::lowered_plan(root, modules)` @2a207464c:crates/ryo/crates/query_language/src/inbound/use_cases/typecheck/use_case.rs:143).
                pub(crate) struct JudgePlanAdapter<L> {
                    /// plan's lower service, handed in by the edge.
                    pub(crate) lower: L,
                }

                impl<L: Lower> JudgePort for JudgePlanAdapter<L> {
                    fn judge(
                        &self,
                        checked: &CheckedQuery,
                        kinds: &KindVocabularies,
                    ) -> Result<JudgedQuery, PlanError> {
                        self.lower.judge(checked, kinds)
                    }
                }
            }
        }
    }
    pub(crate) mod factory {
        use super::super::{JudgePort, Lower};
        use super::adapters::plan::adapter::JudgePlanAdapter;
        /// Build the internal adapter with visibility confined to this crate.
        pub(crate) fn plan<L: Lower>(lower: L) -> impl JudgePort {
            JudgePlanAdapter { lower }
        }
    }
}

/// Findings 6/15: the edge's composition through the listed factories and `new`, with the product's kit; the built use case
/// is `Send + Sync` behind an `Arc<dyn ValidateUseCase>` (mirrors `pub fn new(typecheck: Arc<dyn TypecheckUseCase>,
/// language: Arc<dyn LanguagePort>) -> Self {` @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/validate/use_case.rs:35).
fn composed<C: Check + 'static, L: Lower + 'static>(
    check: C,
    lower: L,
    language: Arc<dyn ryo_language::LanguagePort>,
) -> Arc<dyn ValidateUseCase> {
    let ports = ValidatePorts {
        check: Arc::new(ryo_validate::outbound::check::factory::ryoql(check)),
        judge: Arc::new(ryo_validate::outbound::judge::factory::plan(lower)),
        language,
        instruments: InstrumentsOff::new(),
    };
    let _debug = format!("{ports:?}");
    Arc::new(ValidateUseCaseImpl::new(ports))
}

/// Findings 6/15: the fakes and the adapters stand where the ports go, as the use-case tests and the adapter contract tests
/// build them (mirrors `pub fn new(typecheck: Arc<dyn TypecheckUseCase>, language: Arc<dyn LanguagePort>) -> Self {`
/// @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/validate/use_case.rs:35).
fn over_fakes<C: Check + 'static, L: Lower + 'static>(
    check: C,
    lower: L,
    language: Arc<dyn ryo_language::LanguagePort>,
    request: ValidateRequest,
    checked: CheckedQuery,
    summary: ryo_ryoql::QuerySummary,
) -> (
    Result<ValidateReport, ValidateError>,
    Result<ValidateReport, ValidateError>,
) {
    let log = CallLog::default();
    let handed = Arc::new(Mutex::new(Vec::new()));
    let fakes = ValidatePorts {
        check: Arc::new(CheckFake {
            answers: Mutex::new([Ok(checked)].into()),
            log: log.clone(),
            summaries: Mutex::new([summary].into()),
            asked: Mutex::new(Vec::new()),
            place: Attribution::Unlocated,
            located: Mutex::new(0),
        }),
        judge: Arc::new(JudgeFake {
            log: log.clone(),
            answers: Mutex::new(
                [Ok(JudgedQuery {
                    steps: 3.into(),
                    headings: vec![],
                })]
                .into(),
            ),
            handed: Arc::clone(&handed),
        }),
        language: Arc::new(ScriptedLanguage::new(
            KindVocabularies(Vec::new()),
            Vec::new(),
            log.clone(),
        )),
        instruments: InstrumentsOff::new(),
    };
    let adapters = ValidatePorts {
        check: Arc::new(check::factory::ryoql(check)),
        judge: Arc::new(judge::factory::plan(lower)),
        language,
        instruments: InstrumentsOff::new(),
    };
    let scripted = moved_validate(&fakes, request.clone());
    assert_eq!(
        log.lock().unwrap_or_else(PoisonError::into_inner).as_slice(),
        ["kinds", "connections", "check", "judge", "summary"]
    );
    (scripted, moved_validate(&adapters, request))
}

/// Note 7 and request V1: the request keeps build 139's derives, now that relations lists them on `HostedRelation`
/// (mirrors `#[derive(Clone, Debug, PartialEq, Eq)]` @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/validate/types.rs:7).
fn requested(request: &ValidateRequest) -> (String, bool) {
    (format!("{request:?}"), request.clone() == *request)
}

/// Finding 15/M1.41: concrete test environment for the two real factories (sdk/resources/query/validate/composition.rs).
struct TestEnv;

impl ryo_ryoql::syntax::service::SyntaxEnv for TestEnv {
    type Instruments = InstrumentsOff;
}
impl ryo_ryoql::check::service::CheckEnv for TestEnv {
    type Instruments = InstrumentsOff;
    type Syntax = ryo_ryoql::SyntaxService<Self>;
    type Catalog = ryo_relations::CatalogService;
    type Operators = ryo_operators::OperatorCatalogService<InstrumentsOff>;
}
impl ryo_plan::lower::service::LowerEnv for TestEnv {
    type Instruments = InstrumentsOff;
    type Compare = ryo_operators::CompareService<InstrumentsOff>;
    type Catalog = ryo_relations::CatalogService;
    type Description = ryo_relations::DescriptionService;
    type Terms = ryo_relations::TermsService;
    type Operators = ryo_operators::OperatorCatalogService<InstrumentsOff>;
    type Passes = ryo_plan::passes::service::PassesService<InstrumentsOff>;
    type Partition = ryo_plan::partition::service::PartitionService<InstrumentsOff>;
}

/// Findings 1/11/12/15: exercise real CheckService and LowerService through both private adapter factories
/// (core/validate/use_case.rs:51); semantic case expectations run against product bodies.
fn real_verdict(
    request: ValidateRequest,
    language: Arc<dyn ryo_language::LanguagePort>,
) -> Result<ValidateReport, ValidateError> {
    let kit = InstrumentsOff::new();
    let check = ryo_ryoql::CheckService::<TestEnv>::new(
        ryo_ryoql::SyntaxService::<TestEnv>::new(kit),
        ryo_relations::CatalogService::default(),
        ryo_operators::OperatorCatalogService::new(kit),
        kit,
    );
    let lower = ryo_plan::LowerService::<TestEnv>::new(
        ryo_operators::CompareService::new(kit),
        ryo_relations::CatalogService::default(),
        ryo_relations::DescriptionService::default(),
        ryo_relations::TermsService::default(),
        ryo_operators::OperatorCatalogService::new(kit),
        ryo_plan::passes::service::PassesService::new(kit),
        ryo_plan::partition::service::PartitionService::new(kit),
        kit,
    );
    composed(check, lower, language).validate(request)
}

/// Finding 2/M3.40: pass the recorder snapshot for actual calls to both exported helper paths (core/validate/use_case.rs:51).
fn recorded(ports: ValidatePorts<ryo_measure::RecordingInstruments>, cases: Vec<ValidateRequest>) {
    for case in cases {
        let _answer = moved_validate(&ports, case);
    }
    use ValidatePoint::{Check, Judge, Kinds, Locate, Validate};
    let points = [Validate, Kinds, Check, Judge, Locate].map(Into::into);
    let events = ports.instruments.events();
    ryo_measure::instruments::fixtures::tool_contract::reports_every_point(&events, &points);
    ryo_measure::reports_every_point(&events, &points);
}

/// Finding 13/M1.10: preserve an offset above table width without allocating the text (sdk/validate/schemas.rs:158).
#[cfg(target_pointer_width = "64")]
fn wide_span() {
    let end = usize::try_from(u64::from(u32::MAX) + 1).unwrap_or(usize::MAX);
    let span = QuerySpan {
        start: 0.into(),
        end: end.into(),
    };
    let error: RefusedQuery = CheckError::Invalid {
        span,
        message: RefusalMessage::default(),
    }
    .into();
    assert_eq!(usize::from(error.span.end), end);
}

/// M1.53/54: build standalone text and lend the actual root id and catalog sources (sdk/tests/validate_contract.rs:96).
fn syntax_inputs(
    text: &str,
    module: ryo_ryoql::QueryModuleSource,
    fragment: ryo_ryoql::FragmentProgram,
) -> Result<ryo_ryoql::ParsedModules, ryo_ryoql::QueryBundleError> {
    let plain = ryo_ryoql::RyoQlQuery::try_from(QueryView::from(text))?;
    let catalog = ryo_ryoql::QueryModuleCatalog::try_new([module])?;
    let query = ryo_ryoql::RyoQlQuery::with_modules("named/root".into(), plain.root(), &catalog)?;
    assert_eq!(<&str>::from(query.root_id().text()), "named/root");
    let fragments = query
        .modules()
        .sources()
        .map(|s| (s.id.clone(), fragment.clone()))
        .collect::<std::collections::BTreeMap<_, _>>();
    Ok(fragments.into())
}

/// M1.8/40: construct the opaque node id and keep admission text for a plan refusal (typecheck/use_case.rs:144).
fn admission(raw: u32, fault: ryo_operators::OperatorFault) -> (u32, String) {
    let node = ryo_operators::PlanNodeId::from(raw);
    (u32::from(node), PlanError::Admission(fault).to_string())
}

/// Finding 3: a common order across all three fakes (core/validate/use_case.rs:51).
type CallLog = Arc<Mutex<Vec<&'static str>>>;

/// Finding 3: append a call to the shared order even after a poisoned test mutex.
fn record(log: &CallLog, method: &'static str) {
    log.lock().unwrap_or_else(PoisonError::into_inner).push(method);
}

/// Finding 3: zero vocabularies are distinct from one empty vocabulary (core/outbound/language/fixtures/fake.rs:139).
struct ScriptedLanguage {
    /// Independent vocabulary response for this case.
    kinds: KindVocabularies,
    /// Linked declaration sources in edge registration order.
    connections: Vec<ryo_language::LanguageConnection>,
    /// Order shared with the check and judge fixtures.
    log: CallLog,
}

impl ScriptedLanguage {
    /// Finding 3: install the three independently supplied fixture inputs.
    fn new(kinds: KindVocabularies, connections: Vec<ryo_language::LanguageConnection>, log: CallLog) -> Self {
        Self {
            kinds,
            connections,
            log,
        }
    }
}

impl ryo_language::LanguagePort for ScriptedLanguage {
    fn kind_vocabularies(&self) -> KindVocabularies {
        record(&self.log, "kinds");
        self.kinds.clone()
    }
    fn connections(&self) -> &[ryo_language::LanguageConnection] {
        record(&self.log, "connections");
        &self.connections
    }
    fn linked(&self) -> ryo_language::LinkedNames {
        ryo_language::LinkedNames(Vec::new())
    }
    fn project(
        &self,
        _: &ryo_language::ProjectToRead<'_>,
        _: &mut ryo_language::Symbols,
        _: &mut dyn ryo_relations::RowWriter,
    ) -> Result<ryo_language::ProjectAnswer, ryo_language::LanguageError> {
        Ok(ryo_language::ProjectAnswer {
            refused: vec![],
            unlisted: vec![],
            consulted: vec![],
            observed_entries: vec![],
        })
    }
    fn project_entries(&self, _: &ryo_language::ProjectToRead<'_>) -> ryo_language::ProjectEntries {
        ryo_language::ProjectEntries(Vec::new())
    }
    fn reads_manifest(&self, _: &ryo_language::FilePath) -> ryo_language::ManifestReading {
        ryo_language::ManifestReading::NotRead
    }
    fn unknown_reasons(&self) -> ryo_language::UnknownReasons {
        ryo_language::UnknownReasons(Vec::new())
    }
}

/// M3.26/L64: the SDK wrapper's underlying vocabulary (sdk/tests/validate_contract.rs:137-138).
fn operator_words(report: &ValidateReport, catalog: &impl ryo_operators::OperatorCatalog) -> Vec<&'static str> {
    report.operators.iter().map(|op| catalog.word(*op).into()).collect()
}

/// Finding 10/M1.4: an early front refusal still completes the outer span (core/validate/use_case.rs:51).
fn front_refusal_events(request: ValidateRequest, failure: CheckError) {
    use ryo_measure::{RecordedEvent, RecordingInstruments};
    let log = CallLog::default();
    let kit = RecordingInstruments::new();
    let ports = ValidatePorts {
        check: Arc::new(CheckFake {
            answers: Mutex::new([Err(failure)].into()),
            log: log.clone(),
            summaries: Mutex::default(),
            asked: Mutex::default(),
            place: Attribution::Unlocated,
            located: Mutex::default(),
        }),
        judge: Arc::new(JudgeFake {
            log: log.clone(),
            answers: Mutex::default(),
            handed: Arc::default(),
        }),
        language: Arc::new(ScriptedLanguage::new(KindVocabularies(vec![]), vec![], log.clone())),
        instruments: kit.clone(),
    };
    assert!(matches!(
        moved_validate(&ports, request),
        Err(ValidateError::Refused { .. })
    ));
    assert_eq!(
        log.lock().unwrap_or_else(PoisonError::into_inner).as_slice(),
        ["kinds", "connections", "check"]
    );
    let events = kit.events();
    let whole = ValidatePoint::Validate.into();
    assert_eq!(
        events.0,
        vec![
            RecordedEvent::Entered(whole),
            RecordedEvent::Entered(ValidatePoint::Kinds.into()),
            RecordedEvent::Left(ValidatePoint::Kinds.into(), 0.into(), 0.into()),
            RecordedEvent::Entered(ValidatePoint::Check.into()),
            RecordedEvent::Left(ValidatePoint::Check.into(), 0.into(), 0.into()),
            RecordedEvent::Answered(whole, OutcomeName::literal(b"refused")),
            RecordedEvent::Left(whole, 0.into(), 0.into()),
        ]
    );
}

/// M1.5: the stable point spelling in a constant (core/validate/use_case.rs:51).
struct PointFixture<const N: usize>;

impl<const N: usize> PointFixture<N> {
    /// Point emitted at the outside of each call, regardless of verdict.
    const WHOLE: ryo_measure::PointName = ryo_measure::PointName::literal(b"validate.validate");
}
