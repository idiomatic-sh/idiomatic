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

/// Finding 1 and ledger L28 (proof): the moved errors.rs keeps build 139's `#[error("{error}")]` and
/// `#[error("{reason}")]` and its derives, which compile only because ryoql lists `Display` for `RefusedQuery` and
/// `RefusalMessage` (mirrors `#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]`
/// @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/validate/errors.rs:7).
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
enum MovedError {
    /// A check or typed-check refusal, printed as the refusal's own text.
    #[error("{error}")]
    Refused {
        /// The refusal with its kind, message, span and origin.
        error: RefusedQuery,
    },
    /// A plan refusal over the whole root text.
    #[error("{error}")]
    Uncompilable {
        /// The refusal made from `CheckError::Invalid` over the whole root text.
        error: RefusedQuery,
    },
    /// A kind word no linked language names, printed as its reason.
    #[error("{reason}")]
    UnknownKind {
        /// The plan's message for the word.
        reason: RefusalMessage,
        /// Where the word is compared.
        origin: Attribution,
    },
}

/// Ledger L28 (proof): the refusal's text is the one build 139 prints (mirrors `Err(error) => error.to_string()`
/// @2a207464c:crates/ryo/cli/src/output.rs:200).
fn refusal_text(refused: &RefusedQuery) -> String {
    refused.to_string()
}

/// Note 7: the listed `ValidateError` is printed and compared as build 139's (mirrors `Err(error) => format!("ERR
/// {error:?}"),` @2a207464c:crates/ryo/crates/sdk/tests/validate_contract.rs:103).
fn printed(error: &ValidateError) -> (String, String, bool) {
    let copy = error.clone();
    (error.to_string(), format!("{error:?}"), copy == *error)
}

/// Note 7 and ledger L64: the report prints its operators as variants and compares (mirrors `Ok(report) => format!("OK
/// {report:?}"),` @2a207464c:crates/ryo/crates/sdk/tests/validate_contract.rs:102).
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
) -> Result<ValidateReport, MovedError> {
    let whole = ports.instruments.enter(ValidatePoint::Validate.into());
    let kinds_start = ports.instruments.enter(ValidatePoint::Kinds.into());
    let kinds = ports.language.kind_vocabularies();
    ports.instruments.leave(kinds_start, RowsIn(0), RowsOut(0));
    let span = QuerySpan {
        start: ByteOffset(0),
        end: ByteOffset(request.text.root().0.len()),
    };
    let asked = QueryRequest {
        text: request.text,
        hosted: request.hosted,
        observations: request.observations,
    };
    let check_start = ports.instruments.enter(ValidatePoint::Check.into());
    let checked = ports.check.check(asked);
    ports.instruments.leave(check_start, RowsIn(0), RowsOut(0));
    let checked = checked.map_err(|error| MovedError::Refused { error: error.into() })?;
    let judge_start = ports.instruments.enter(ValidatePoint::Judge.into());
    let judged = ports.judge.judge(&checked, &kinds);
    let steps = judged.as_ref().map_or(0, |each: &JudgedQuery| each.steps.0);
    ports.instruments.leave(judge_start, RowsIn(0), RowsOut(steps));
    let answer = match judged {
        Ok(judged) => Ok(ValidateReport {
            relations: checked.reads.clone(),
            operators: checked.operators.clone(),
            steps: judged.steps,
        }),
        Err(PlanError::Refused(error)) => Err(MovedError::Refused { error: error.into() }),
        Err(PlanError::UnknownKind(unknown)) => {
            let locate_start = ports.instruments.enter(ValidatePoint::Locate.into());
            let origin = ports.check.locate(&checked, QueryView(&unknown.word.0));
            ports.instruments.leave(locate_start, RowsIn(0), RowsOut(0));
            let reason = RefusalMessage(PlanError::UnknownKind(unknown).to_string());
            Err(MovedError::UnknownKind { reason, origin })
        }
        Err(
            refusal @ (PlanError::Unplanned(_) | PlanError::MissingEmit | PlanError::UnplannedPack(_)),
        ) => Err(MovedError::Uncompilable {
            error: CheckError::Invalid { span, message: RefusalMessage(refusal.to_string()) }.into(),
        }),
    };
    let outcome = match &answer {
        Ok(_) => "valid",
        Err(MovedError::Refused { .. }) => "refused",
        Err(MovedError::Uncompilable { .. }) => "uncompilable",
        Err(MovedError::UnknownKind { .. }) => "unknown_kind",
    };
    ports.instruments.outcome(ValidatePoint::Validate.into(), OutcomeName(outcome));
    ports.instruments.leave(whole, RowsIn(0), RowsOut(0));
    answer
}

/// The port contract's fake of `CheckPort`: scripted answers and the requests it was asked, behind a `Mutex` so the
/// fake is `Send + Sync` as the port requires (mirrors `typecheck: Arc<dyn TypecheckUseCase>,`
/// @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/validate/use_case.rs:20).
struct CheckFake {
    /// The answers `check` gives, in call order.
    answers: Mutex<VecDeque<Result<CheckedQuery, CheckError>>>,
    /// The requests `check` was asked.
    asked: Mutex<Vec<QueryRequest>>,
    /// The place `locate` answers.
    place: Attribution,
    /// How many times `locate` was asked.
    located: Mutex<u64>,
}

impl CheckPort for CheckFake {
    fn check(&self, request: QueryRequest) -> Result<CheckedQuery, CheckError> {
        self.asked.lock().unwrap_or_else(PoisonError::into_inner).push(request);
        self.answers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop_front()
            .unwrap_or_else(|| Err(CheckError::ObservationInputs { message: RefusalMessage::default() }))
    }
    fn locate(&self, _checked: &CheckedQuery, _word: QueryView<'_>) -> Attribution {
        *self.located.lock().unwrap_or_else(PoisonError::into_inner) += 1;
        self.place.clone()
    }
}

/// The port contract's fake of `JudgePort`: scripted answers and the vocabularies it was handed, shared through an
/// `Arc` with the test that reads them (mirrors `.typecheck_kinds(asked, &self.language.kind_vocabularies())`
/// @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/validate/use_case.rs:51).
struct JudgeFake {
    /// The answers `judge` gives, in call order.
    answers: Mutex<VecDeque<Result<JudgedQuery, PlanError>>>,
    /// How many languages each call's vocabularies held, read by the test.
    handed: Arc<Mutex<Vec<usize>>>,
}

impl JudgePort for JudgeFake {
    fn judge(&self, _checked: &CheckedQuery, kinds: &KindVocabularies) -> Result<JudgedQuery, PlanError> {
        self.handed.lock().unwrap_or_else(PoisonError::into_inner).push(kinds.0.len());
        self.answers.lock().unwrap_or_else(PoisonError::into_inner).pop_front().unwrap_or(Err(PlanError::MissingEmit))
    }
}

/// The private `CheckRyoqlAdapter`: a pass-through over any `Check`, `Send + Sync` because `Check` is (mirrors
/// `.typecheck_kinds(asked, &self.language.kind_vocabularies())`
/// @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/validate/use_case.rs:51).
struct CheckRyoqlAdapter<C> {
    /// ryoql's check service, handed in by the edge.
    check: C,
}

impl<C: Check> CheckPort for CheckRyoqlAdapter<C> {
    fn check(&self, request: QueryRequest) -> Result<CheckedQuery, CheckError> {
        self.check.check(request)
    }
    fn locate(&self, checked: &CheckedQuery, word: QueryView<'_>) -> Attribution {
        self.check.locate(checked, word)
    }
}

/// The private `JudgePlanAdapter`: generic over `Lower`, which is not object safe (mirrors `let (plan, steps) =
/// keeper::lowered_plan(root, modules)` @2a207464c:crates/ryo/crates/query_language/src/inbound/use_cases/typecheck/use_case.rs:143).
struct JudgePlanAdapter<L> {
    /// plan's lower service, handed in by the edge.
    lower: L,
}

impl<L: Lower> JudgePort for JudgePlanAdapter<L> {
    fn judge(&self, checked: &CheckedQuery, kinds: &KindVocabularies) -> Result<JudgedQuery, PlanError> {
        self.lower.judge(checked, kinds)
    }
}

/// Real Rust: the edge's composition through the listed factories and `new`, with the product's kit; the built use case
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
    Arc::new(ValidateUseCaseImpl::new(ports))
}

/// Real Rust: the fakes and the adapters stand where the ports go, as the use-case tests and the adapter contract tests
/// build them (mirrors `pub fn new(typecheck: Arc<dyn TypecheckUseCase>, language: Arc<dyn LanguagePort>) -> Self {`
/// @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/validate/use_case.rs:35).
fn over_fakes<C: Check + 'static, L: Lower + 'static>(
    check: C,
    lower: L,
    language: Arc<dyn ryo_language::LanguagePort>,
    request: ValidateRequest,
) -> (Result<ValidateReport, MovedError>, Result<ValidateReport, MovedError>) {
    let handed = Arc::new(Mutex::new(Vec::new()));
    let fakes = ValidatePorts {
        check: Arc::new(CheckFake {
            answers: Mutex::new(VecDeque::new()),
            asked: Mutex::new(Vec::new()),
            place: Attribution::Unlocated,
            located: Mutex::new(0),
        }),
        judge: Arc::new(JudgeFake { answers: Mutex::new(VecDeque::new()), handed: Arc::clone(&handed) }),
        language: Arc::clone(&language),
        instruments: InstrumentsOff::new(),
    };
    let adapters = ValidatePorts {
        check: Arc::new(CheckRyoqlAdapter { check }),
        judge: Arc::new(JudgePlanAdapter { lower }),
        language,
        instruments: InstrumentsOff::new(),
    };
    (moved_validate(&fakes, request.clone()), moved_validate(&adapters, request))
}

/// Note 7 and request V1: the request keeps build 139's derives, now that relations lists them on `HostedRelation`
/// (mirrors `#[derive(Clone, Debug, PartialEq, Eq)]` @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/validate/types.rs:7).
fn requested(request: &ValidateRequest) -> (String, bool) {
    (format!("{request:?}"), request.clone() == *request)
}
