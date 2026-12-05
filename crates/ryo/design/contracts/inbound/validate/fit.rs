// Compile probes of inbound/validate: its listed interface used the way the moved code uses it.
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};

use ryo_language::LanguagePort;
use ryo_measure::{Instruments, OutcomeName, RowsIn, RowsOut};
use ryo_plan::{JudgedQuery, Lower, PlanError};
use ryo_relations::KindVocabularies;
use ryo_ryoql::{
    Attribution, ByteOffset, Check, CheckError, CheckedQuery, QueryRequest, QuerySpan, QueryView, RefusalMessage,
    RefusedQuery,
};
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase;
use ryo_measure::PointName;
use ryo_validate::inbound::use_cases::validate::use_case::{ValidateEnv, ValidatePorts, ValidateUseCaseImpl};
use ryo_validate::{CheckPort, JudgePort, ValidateError, ValidateReport, ValidateRequest};

/// Internal keys used by the moved body and adapter witnesses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ValidatePoint {
    /// The complete verdict.
    Validate,
    /// Language vocabulary collection.
    Kinds,
    /// Typed query checking.
    Check,
    /// Plan admission.
    Judge,
    /// Refusal attribution.
    Locate,
    /// Successful report extraction.
    Summary,
}

impl From<ValidatePoint> for PointName {
    fn from(key: ValidatePoint) -> Self {
        match key {
            ValidatePoint::Validate => ryo_measure::instruments::service::point_literal(b"validate.validate"),
            ValidatePoint::Kinds => ryo_measure::instruments::service::point_literal(b"validate.validate.kinds"),
            ValidatePoint::Check => ryo_measure::instruments::service::point_literal(b"validate.validate.check"),
            ValidatePoint::Judge => ryo_measure::instruments::service::point_literal(b"validate.validate.judge"),
            ValidatePoint::Locate => ryo_measure::instruments::service::point_literal(b"validate.validate.locate"),
            ValidatePoint::Summary => ryo_measure::instruments::service::point_literal(b"validate.validate.summary"),
        }
    }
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

/// Point outcome for a valid verdict.
const VALID: OutcomeName = ryo_measure::instruments::service::outcome_literal(b"valid");
/// Point outcome for a refused verdict.
const REFUSED: OutcomeName = ryo_measure::instruments::service::outcome_literal(b"refused");
/// Point outcome for an uncompilable verdict.
const UNCOMPILABLE: OutcomeName = ryo_measure::instruments::service::outcome_literal(b"uncompilable");
/// Point outcome for an unknown-kind verdict.
const UNKNOWN_KIND: OutcomeName = ryo_measure::instruments::service::outcome_literal(b"unknown_kind");

/// Findings 1 to 4 and notes 1, 2: the moved body over the listed ports, as build 139 orders it: the kinds asked first on
/// every call, then the checks, then `judge`, each `PlanError` mapped to its variant, the unknown word located through
/// `locate` (mirrors `.typecheck_kinds(asked, &self.language.kind_vocabularies())`
/// @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/validate/use_case.rs:51).
fn moved_validate<E: ValidateEnv>(
    ports: &E,
    request: ValidateRequest,
) -> Result<ValidateReport, ValidateError> {
    let whole = ports.instruments().enter(ValidatePoint::Validate.into());
    let answer = checked_verdict(ports, request);
    let outcome = match &answer {
        Ok(_) => VALID,
        Err(ValidateError::Refused { .. }) => REFUSED,
        Err(ValidateError::Uncompilable { .. }) => UNCOMPILABLE,
        Err(ValidateError::UnknownKind { .. }) => UNKNOWN_KIND,
    };
    ports
        .instruments()
        .outcome(ValidatePoint::Validate.into(), outcome);
    ports.instruments().leave(whole, RowsIn::from(0), RowsOut::from(0));
    answer
}

/// M3.20/21: the inner verdict can return early while the outer measurement always finishes (2a207464c:crates/ryo/crates/query_language/src/inbound/use_cases/typecheck/use_case.rs:128).
fn checked_verdict<E: ValidateEnv>(
    ports: &E,
    request: ValidateRequest,
) -> Result<ValidateReport, ValidateError> {
    let kinds_start = ports.instruments().enter(ValidatePoint::Kinds.into());
    let kinds = ports.language().kind_vocabularies();
    ports.instruments().leave(kinds_start, RowsIn::from(0), RowsOut::from(0));
    let span = QuerySpan {
        start: ByteOffset::from(0),
        end: ByteOffset::from(<&str>::from(request.text.root()).len()),
    };
    let linked = ports
        .language()
        .connections()
        .iter()
        .flat_map(|c| c.walk().named_declarations());
    let declarations = linked.map(|decl| ryo_ryoql::NamedRelationSchema {
        name: ryo_relations::RelationName::from(<&str>::from(decl.name).to_owned()),
        columns: decl
            .columns
            .iter()
            .map(|col| ryo_table::ShapeColumn {
                name: ryo_table::ColumnName::from(<&str>::from(col.name).to_owned()),
                kind: col.kind,
            })
            .collect(),
    });
    let mut named = request.named;
    named.extend(declarations);
    let asked = QueryRequest {
        named,
        text: request.text,
        hosted: request.hosted,
        observations: request.observations,
    };
    let checked = ports.check().check(asked);
    let checked = checked.map_err(|error| ValidateError::Refused { error: error.into() })?;
    let judged = ports.judge().judge(&checked, &kinds);
    match judged {
        Ok(judged) => {
            let summary = ports.check().summary(&checked);
            Ok(ValidateReport {
                relations: summary.relations,
                operators: summary.operators,
                steps: judged.steps,
            })
        }
        Err(PlanError::Refused(error)) => Err(ValidateError::Refused { error: error.into() }),
        Err(PlanError::UnknownKind(unknown)) => {
            let origin = ports.check().locate(&checked, QueryView::from(unknown.word.as_ref()));
            let reason = PlanError::UnknownKind(unknown).to_string().into();
            let span = match &origin {
                Attribution::Located(place)
                    if <&str>::from(place.source_id.text()) != "<query>" || !place.trace.sites().is_empty() => place.span,
                _ => span,
            };
            Err(ValidateError::UnknownKind { reason, origin, span })
        }
        Err(refusal @ PlanError::Admission { .. }) => {
            let message = refusal.to_string().into();
            let PlanError::Admission { step: _, origin, span, fault: _ } = refusal else { unreachable!() };
            let mut error: RefusedQuery = CheckError::Invalid { span, message }.into();
            error.origin = origin;
            Err(ValidateError::Uncompilable { error })
        }
        Err(
            refusal @ (PlanError::Unplanned(_)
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

/// Findings 3/16/25. The local mock of `CheckPort`: scripted answers and the requests it was asked, behind a `Mutex` so the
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

/// Findings 3/16/25. The local mock of `JudgePort`: scripted answers and the vocabularies it was handed, shared through an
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

/// Finding 6: sibling factory constructs the internal adapter (2a207464c:crates/ryo/crates/core/src/inbound/use_cases/validate/use_case.rs:35).
mod check {
    pub(crate) mod adapters {
        pub(crate) mod ryoql {
            pub(crate) mod adapter {
                use super::super::super::super::*;
                /// Findings 6/15. The private `CheckRyoqlAdapter`: a pass-through over any `Check`, `Send + Sync` because `Check` is (mirrors
                /// `.typecheck_kinds(asked, &self.language.kind_vocabularies())`
                /// @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/validate/use_case.rs:51).
                pub(crate) struct CheckRyoqlAdapter<C, I> {
                    /// ryoql's check service, handed in by the edge.
                    check: C,
                    /// Measures each complete forwarding call.
                    kit: I,
                }

                impl<C, I> CheckRyoqlAdapter<C, I> {
                    /// Allows the sibling factory to inject both dependencies without exposing the fields.
                    pub(crate) fn new(check: C, kit: I) -> Self {
                        Self { check, kit }
                    }
                }

                impl<C: Check, I: Instruments> CheckPort for CheckRyoqlAdapter<C, I> {
                    fn check(&self, request: QueryRequest) -> Result<CheckedQuery, CheckError> {
                        let start = self.kit.enter(ValidatePoint::Check.into());
                        let result = self.check.check(request);
                        self.kit.leave(start, 0.into(), 0.into());
                        result
                    }
                    fn summary(&self, checked: &CheckedQuery) -> ryo_ryoql::QuerySummary {
                        let start = self.kit.enter(ValidatePoint::Summary.into());
                        let result = self.check.summary(checked);
                        self.kit.leave(start, 0.into(), 0.into());
                        result
                    }
                    fn locate(&self, checked: &CheckedQuery, word: QueryView<'_>) -> Attribution {
                        let start = self.kit.enter(ValidatePoint::Locate.into());
                        let result = self.check.locate(checked, word);
                        self.kit.leave(start, 0.into(), 0.into());
                        result
                    }
                }
            }
        }
    }
    pub(crate) mod factory {
        use super::super::{Check, CheckPort};
        use super::adapters::ryoql::adapter::CheckRyoqlAdapter;
        /// Build the internal adapter with visibility confined to this crate.
        pub(crate) fn ryoql<C: Check, I: ryo_measure::Instruments>(check: C, kit: I) -> impl CheckPort {
            CheckRyoqlAdapter::new(check, kit)
        }
    }
}

/// Finding 6: sibling factory constructs the internal adapter (2a207464c:crates/ryo/crates/core/src/inbound/use_cases/validate/use_case.rs:35).
mod judge {
    pub(crate) mod adapters {
        pub(crate) mod plan {
            pub(crate) mod adapter {
                use super::super::super::super::*;
                /// Findings 6/15. The private `JudgePlanAdapter`: generic over `Lower`, which is not object safe (mirrors `let (plan, steps) =
                /// keeper::lowered_plan(root, modules)` @2a207464c:crates/ryo/crates/query_language/src/inbound/use_cases/typecheck/use_case.rs:143).
                pub(crate) struct JudgePlanAdapter<L, I> {
                    /// plan's lower service, handed in by the edge.
                    lower: L,
                    /// Measures each complete forwarding call.
                    kit: I,
                }

                impl<L, I> JudgePlanAdapter<L, I> {
                    /// Allows the sibling factory to inject both dependencies without exposing the fields.
                    pub(crate) fn new(lower: L, kit: I) -> Self {
                        Self { lower, kit }
                    }
                }

                impl<L: Lower, I: Instruments> JudgePort for JudgePlanAdapter<L, I> {
                    fn judge(
                        &self,
                        checked: &CheckedQuery,
                        kinds: &KindVocabularies,
                    ) -> Result<JudgedQuery, PlanError> {
                        let start = self.kit.enter(ValidatePoint::Judge.into());
                        let result = self.lower.judge(checked, kinds);
                        self.kit.leave(start, 0.into(), 0.into());
                        result
                    }
                }
            }
        }
    }
    pub(crate) mod factory {
        use super::super::{JudgePort, Lower};
        use super::adapters::plan::adapter::JudgePlanAdapter;
        /// Build the internal adapter with visibility confined to this crate.
        pub(crate) fn plan<L: Lower, I: ryo_measure::Instruments>(lower: L, kit: I) -> impl JudgePort {
            JudgePlanAdapter::new(lower, kit)
        }
    }
}

/// Findings 6/15: the edge's composition through the listed factories and `new`, with a local recording kit; the built use case
/// is `Send + Sync` behind an `Arc<dyn ValidateUseCase>` (mirrors `pub fn new(typecheck: Arc<dyn TypecheckUseCase>,
/// language: Arc<dyn LanguagePort>) -> Self {` @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/validate/use_case.rs:35).
fn composed<C: Check + 'static, L: Lower + 'static>(
    check: C,
    lower: L,
    language: Arc<impl LanguagePort + 'static>,
) -> Arc<dyn ValidateUseCase> {
    let ports = ValidatePorts {
        check: ryo_validate::outbound::check::factory::ryoql(check, TestInstruments::default()),
        judge: ryo_validate::outbound::judge::factory::plan(lower, TestInstruments::default()),
        language,
        instruments: TestInstruments::default(),
    };
    let _debug = format!("{ports:?}");
    Arc::new(ValidateUseCaseImpl::new(ports))
}

/// Findings 6/15: the fakes and the adapters stand where the ports go, as the use-case tests and the adapter tests
/// build them (mirrors `pub fn new(typecheck: Arc<dyn TypecheckUseCase>, language: Arc<dyn LanguagePort>) -> Self {`
/// @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/validate/use_case.rs:35).
fn over_fakes(
    check: CheckFake,
    lower: JudgeFake,
    language: Arc<ScriptedLanguage>,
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
        check: CheckFake {
            answers: Mutex::new([Ok(checked)].into()),
            log: log.clone(),
            summaries: Mutex::new([summary].into()),
            asked: Mutex::new(Vec::new()),
            place: Attribution::Unlocated,
            located: Mutex::new(0),
        },
        judge: JudgeFake {
            log: log.clone(),
            answers: Mutex::new(
                [Ok(JudgedQuery {
                    steps: 3.into(),
                    headings: vec![],
                })]
                .into(),
            ),
            handed: Arc::clone(&handed),
        },
        language: Arc::new(ScriptedLanguage::new(
            KindVocabularies(Vec::new()),
            Vec::new(),
            log.clone(),
        )),
        instruments: TestInstruments::default(),
    };
    let adapters = ValidatePorts {
        check: check::factory::ryoql(check, TestInstruments::default()),
        judge: judge::factory::plan(lower, TestInstruments::default()),
        language,
        instruments: TestInstruments::default(),
    };
    // The consumer selects the first same-name schema (build 139 executor/src/check_session.rs:620).
    let mut request = request;
    let first = ryo_ryoql::NamedRelationSchema {
        name: "declared".to_owned().into(),
        columns: vec![ryo_table::ShapeColumn { name: "site".to_owned().into(), kind: ryo_table::CellKind::Span }],
    };
    let later = ryo_ryoql::NamedRelationSchema { name: first.name.clone(), columns: vec![] };
    request.named = vec![first.clone(), later.clone()];
    let scripted = moved_validate(&fakes, request.clone());
    assert_eq!(
        log.lock().unwrap_or_else(PoisonError::into_inner).as_slice(),
        ["kinds", "connections", "check", "judge", "summary"]
    );
    assert!(scripted.is_ok());
    let asked = fakes.check.asked.lock().unwrap();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].named, [first, later]);
    (scripted, moved_validate(&adapters, request))
}

/// Note 7 and request V1: the request keeps build 139's derives, now that relations lists them on `HostedRelation`
/// (mirrors `#[derive(Clone, Debug, PartialEq, Eq)]` @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/validate/types.rs:7).
fn requested(request: &ValidateRequest) -> (String, bool) {
    (format!("{request:?}"), request.clone() == *request)
}

/// Local front end used to verify the check adapter's forwarding and conditional calls.
impl Check for CheckFake {
    fn check(&self, request: QueryRequest) -> Result<CheckedQuery, CheckError> {
        CheckPort::check(self, request)
    }
    fn check_parsed(&self, _: QueryRequest, _: &ryo_ryoql::ParsedModules) -> Result<CheckedQuery, CheckError> {
        panic!("validate must check the supplied text")
    }
    fn locate(&self, checked: &CheckedQuery, word: QueryView<'_>) -> Attribution {
        CheckPort::locate(self, checked, word)
    }
    fn summary(&self, checked: &CheckedQuery) -> ryo_ryoql::QuerySummary {
        CheckPort::summary(self, checked)
    }
}

/// Local lowering collaborator. Validate asks only for a judgment.
impl Lower for JudgeFake {
    fn judge(&self, checked: &CheckedQuery, kinds: &KindVocabularies) -> Result<JudgedQuery, PlanError> {
        JudgePort::judge(self, checked, kinds)
    }
    fn logical<T>(&self, _: &ryo_plan::Plan, _: &[ryo_plan::WorkerRule],
                  _: impl FnOnce(&ryo_operators::LogicalProgram<'_>, ryo_plan::StepNodes) -> T) -> T {
        panic!("validate must not build a logical program")
    }
    fn lower(&self, _: ryo_plan::LowerRequest<'_>) -> ryo_plan::Plan {
        panic!("validate must not lower the request")
    }
}

/// The edge constructor at 2a207464c:crates/ryo/crates/sdk/src/resources/query/validate/composition.rs:44,
/// exercised through both validate-owned factories with local implementations of every dependency.
fn adapter_verdict(check: CheckFake, judge: JudgeFake, language: ScriptedLanguage, request: ValidateRequest) {
    let log = check.log.clone();
    let verdict = composed(check, judge, Arc::new(language)).validate(request);
    assert!(verdict.is_ok());
    assert_eq!(*log.lock().unwrap(), ["kinds", "connections", "check", "judge", "summary"]);
}

/// Transitions observed by this crate's point tests.
#[derive(Debug, PartialEq, Eq)]
enum RecordedEvent {
    /// Point opened.
    Entered(PointName),
    /// Point completed with its row counts.
    Left(PointName, RowsIn, RowsOut),
    /// Verdict attributed to its point.
    Answered(PointName, OutcomeName),
}

/// A local instrument whose clones observe the same call order.
#[derive(Clone, Default)]
struct TestInstruments(Arc<Mutex<Vec<RecordedEvent>>>);

impl Instruments for TestInstruments {
    type Start = PointName;

    fn enter(&self, point: PointName) -> PointName {
        self.0.lock().unwrap().push(RecordedEvent::Entered(point));
        point
    }

    fn leave(&self, point: PointName, input: RowsIn, output: RowsOut) {
        self.0.lock().unwrap().push(RecordedEvent::Left(point, input, output));
    }

    fn outcome(&self, point: PointName, outcome: OutcomeName) {
        self.0.lock().unwrap().push(RecordedEvent::Answered(point, outcome));
    }
}

/// Drive the verdict paths and require a completed measurement at every named point.
fn recorded(ports: impl ValidateEnv<Instruments = TestInstruments>, cases: Vec<ValidateRequest>) {
    for case in cases {
        let _answer = moved_validate(&ports, case);
    }
    use ValidatePoint::{Check, Judge, Kinds, Locate, Summary, Validate};
    let events = ports.instruments().0.lock().unwrap();
    for point in [Validate, Kinds, Check, Judge, Locate, Summary].map(PointName::from) {
        let starts = events.iter().filter(|e| **e == RecordedEvent::Entered(point)).count();
        let ends = events.iter().filter(|e| **e == RecordedEvent::Left(point, 0.into(), 0.into())).count();
        assert!(starts > 0);
        assert_eq!(starts, ends);
    }
}

/// Finding 3: a common order across all three fakes (2a207464c:crates/ryo/crates/core/src/inbound/use_cases/validate/use_case.rs:51).
type CallLog = Arc<Mutex<Vec<&'static str>>>;

/// Finding 3: append a call to the shared order in the fixture of 2a207464c:crates/ryo/crates/core/src/inbound/use_cases/validate/use_case.rs:51.
fn record(log: &CallLog, method: &'static str) {
    log.lock().unwrap_or_else(PoisonError::into_inner).push(method);
}

/// Finding 3: zero vocabularies are distinct from one empty vocabulary (2a207464c:crates/ryo/crates/core/src/outbound/language/fixtures/fake.rs:139).
struct ScriptedLanguage {
    /// Independent vocabulary response for this case.
    kinds: KindVocabularies,
    /// Linked declaration sources in edge registration order.
    connections: Vec<ryo_language::LanguageConnection>,
    /// Order shared with the local check and judge mocks.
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

/// Finding 10/M1.4: an early front refusal still completes the outer span (2a207464c:crates/ryo/crates/core/src/inbound/use_cases/validate/use_case.rs:51).
fn front_refusal_events(request: ValidateRequest, failure: CheckError) {
    let log = CallLog::default();
    let kit = TestInstruments::default();
    let ports = ValidatePorts {
        check: CheckFake {
            answers: Mutex::new([Err(failure)].into()),
            log: log.clone(),
            summaries: Mutex::default(),
            asked: Mutex::default(),
            place: Attribution::Unlocated,
            located: Mutex::default(),
        },
        judge: JudgeFake {
            log: log.clone(),
            answers: Mutex::default(),
            handed: Arc::default(),
        },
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
    let events = kit.0.lock().unwrap();
    let whole = PointKey::<0>::WHOLE;
    assert_eq!(point_traits(ValidatePoint::Validate), ValidatePoint::Validate);
    assert_eq!(whole, ValidatePoint::Validate.into());
    assert_eq!(
        *events,
        vec![
            RecordedEvent::Entered(whole),
            RecordedEvent::Entered(ValidatePoint::Kinds.into()),
            RecordedEvent::Left(ValidatePoint::Kinds.into(), 0.into(), 0.into()),
            RecordedEvent::Answered(whole, ryo_measure::instruments::service::outcome_literal(b"refused")),
            RecordedEvent::Left(whole, 0.into(), 0.into()),
        ]
    );
}

/// Finding 4/M1.5: the stable point spelling in a constant (2a207464c:crates/ryo/crates/core/src/inbound/use_cases/validate/use_case.rs:51).
struct PointKey<const N: usize>;

impl<const N: usize> PointKey<N> {
    /// Point emitted at the outside of each call, regardless of verdict.
    const WHOLE: ryo_measure::PointName = ryo_measure::instruments::service::point_literal(b"validate.validate");
}

/// Finding 2: SDK range and independent attribution, 2a207464c:crates/ryo/crates/sdk/src/resources/query/validate/schemas.rs:251–268.
fn unknown_range(env: &impl ValidateEnv, request: ValidateRequest, expected: QuerySpan, source: Attribution) {
    let Err(ValidateError::UnknownKind { origin, span, .. }) = moved_validate(env, request) else {
        panic!("expected unknown kind");
    };
    assert_eq!(span, expected);
    assert_eq!(origin, source);
}

/// Finding 4: the typed point retains the derives of the recorder key for the request at
/// 2a207464c:crates/ryo/crates/core/src/inbound/use_cases/validate/use_case.rs:51 (new measurement).
fn point_traits<T: Clone + Copy + Eq + std::fmt::Debug>(key: T) -> T {
    let copied = key;
    assert_eq!(copied, key);
    copied
}
