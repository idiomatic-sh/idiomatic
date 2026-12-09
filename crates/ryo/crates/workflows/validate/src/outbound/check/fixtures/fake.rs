//! The fake of the `check` port: what the core's tests stand in for it with.

#![expect(
    unreachable_pub,
    reason = "port fake template requires pub struct CheckFake inside cfg(test) pub(crate) fixtures"
)]

use super::super::interface::CheckPort;
use instrumentation::{Instruments, MeasurementCount, OutcomeName, PointName};
use ryo_operators::OperatorCatalogService;
use ryo_relations::CatalogService;
use ryo_ryoql::syntax::service::{query_text_text, root};
use ryo_ryoql::{
    Attribution, Check as _, CheckEnv, CheckError, CheckService, CheckedQuery, QueryRequest,
    QuerySummary, QueryText, QueryView, RefusalMessage, SyntaxEnv, SyntaxService,
};
use ryo_table::Count;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};

/// Local zero-cost measurement kit for building real checked queries in tests.
#[derive(Clone, Copy, Default)]
pub(crate) struct NoopInstruments;

impl Instruments for NoopInstruments {
    type Start = ();

    fn enter(&self, _point: PointName) -> Self::Start {}

    fn leave(&self, _start: Self::Start, _counts: &[MeasurementCount]) {}

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Syntax environment used by [`CheckFake::contract`].
pub(crate) struct ContractSyntaxEnv;

impl SyntaxEnv for ContractSyntaxEnv {
    type Instruments = NoopInstruments;
}

/// Check environment used by [`CheckFake::contract`].
pub(crate) struct ContractCheckEnv;

impl CheckEnv for ContractCheckEnv {
    type Syntax = SyntaxService<ContractSyntaxEnv>;
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<NoopInstruments>;
    type Instruments = NoopInstruments;
}

/// Builds a real RyoQL front-check service for contract tests and fixture construction.
pub(crate) fn real_check_service() -> CheckService<ContractCheckEnv> {
    CheckService::new(
        SyntaxService::new(NoopInstruments),
        CatalogService,
        OperatorCatalogService::new(NoopInstruments),
        NoopInstruments,
    )
}

/// Recorded collaborator crossing step for cross-port call-order proofs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CallStep {
    /// `LanguagePort::kind_vocabularies`.
    Kinds,
    /// `LanguagePort::connections`.
    Connections,
    /// `CheckPort::check`.
    Check,
    /// `JudgePort::judge`.
    Judge,
    /// `CheckPort::locate`.
    Locate,
    /// `CheckPort::summary`.
    Summary,
}

/// Shared call log recorded by scripted fakes in unit tests.
#[derive(Clone, Default)]
pub(crate) struct CallLog {
    /// Ordered sequence of recorded collaborator steps.
    entries: Arc<Mutex<Vec<CallStep>>>,
}

impl CallLog {
    /// Appends one collaborator step to the log.
    pub(crate) fn push(&self, step: CallStep) {
        self.entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(step);
    }

    /// Returns a cloned snapshot of all recorded steps.
    pub(crate) fn snapshot(&self) -> Vec<CallStep> {
        self.entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Clears the recorded steps before the next request.
    pub(crate) fn clear(&self) {
        self.entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }
}

/// One root-text-keyed check response for [`CheckFake::by_root`].
pub(crate) struct RootAnswer {
    /// Exact root query text to match.
    root: QueryText,
    /// Scripted front-check result for this root.
    answer: Result<CheckedQuery, CheckError>,
}

impl RootAnswer {
    /// Creates one root-keyed scripted response.
    pub(crate) const fn new(root: QueryText, answer: Result<CheckedQuery, CheckError>) -> Self {
        Self { root, answer }
    }
}

/// Scripted fake together with handles for inspecting captured requests and locate counts.
pub(crate) struct ScriptedCheck {
    /// The `CheckPort` fake instance.
    fake: CheckFake,
    /// Requests received by `check`.
    asked: Arc<Mutex<Vec<QueryRequest>>>,
    /// Count of `locate` invocations.
    located: Arc<Mutex<Count>>,
}

impl ScriptedCheck {
    /// Splits this bundle into its fake and inspection handles.
    pub(crate) fn into_fake(self) -> CheckFake {
        self.fake
    }

    /// Borrows the captured `check` requests handle.
    pub(crate) fn asked(&self) -> Arc<Mutex<Vec<QueryRequest>>> {
        Arc::clone(&self.asked)
    }

    /// Borrows the recorded `locate` count handle.
    pub(crate) fn located(&self) -> Arc<Mutex<Count>> {
        Arc::clone(&self.located)
    }
}

/// Behaviour mode of [`CheckFake`].
enum Mode {
    /// Delegates to an in-memory RyoQL checker for port contract proofs.
    Real(CheckService<ContractCheckEnv>),
    /// Replays scripted responses and records observed requests.
    Scripted {
        /// Shared cross-port call log.
        log: Option<CallLog>,
        /// Scripted check results matched by root query text.
        by_root: Vec<RootAnswer>,
        /// FIFO check answers when `by_root` does not match.
        answers: Mutex<VecDeque<Result<CheckedQuery, CheckError>>>,
        /// FIFO summaries returned on success.
        summaries: Mutex<VecDeque<QuerySummary>>,
        /// Captured requests passed to `check`.
        asked: Arc<Mutex<Vec<QueryRequest>>>,
        /// Fixed attribution returned by `locate`.
        place: Attribution,
        /// Count of `locate` calls.
        located: Arc<Mutex<Count>>,
    },
}

/// What the core's tests stand in for `check` with.
pub struct CheckFake {
    /// Selected execution mode.
    mode: Mode,
}

impl CheckFake {
    /// Builds a fake that satisfies the full `CheckPort` contract.
    pub(crate) fn contract() -> Self {
        Self {
            mode: Mode::Real(real_check_service()),
        }
    }

    /// Builds a scripted fake for use-case tests.
    pub(crate) fn scripted(
        log: Option<CallLog>,
        answers: Vec<Result<CheckedQuery, CheckError>>,
        summaries: Vec<QuerySummary>,
        place: Attribution,
    ) -> ScriptedCheck {
        let asked = Arc::new(Mutex::new(Vec::new()));
        let located = Arc::new(Mutex::new(Count::from(0_usize)));
        let fake = Self {
            mode: Mode::Scripted {
                log,
                by_root: Vec::new(),
                answers: Mutex::new(answers.into()),
                summaries: Mutex::new(summaries.into()),
                asked: Arc::clone(&asked),
                place,
                located: Arc::clone(&located),
            },
        };
        ScriptedCheck {
            fake,
            asked,
            located,
        }
    }

    /// Builds a scripted fake that selects check answers by exact root text.
    pub(crate) fn by_root(
        log: Option<CallLog>,
        by_root: Vec<RootAnswer>,
        summaries: Vec<QuerySummary>,
        place: Attribution,
    ) -> Self {
        Self {
            mode: Mode::Scripted {
                log,
                by_root,
                answers: Mutex::new(VecDeque::new()),
                summaries: Mutex::new(summaries.into()),
                asked: Arc::new(Mutex::new(Vec::new())),
                place,
                located: Arc::new(Mutex::new(Count::from(0_usize))),
            },
        }
    }
}

impl CheckPort for CheckFake {
    fn check(&self, request: QueryRequest) -> Result<CheckedQuery, CheckError> {
        match &self.mode {
            Mode::Real(service) => service.check(request),
            Mode::Scripted {
                log,
                by_root,
                answers,
                asked,
                ..
            } => {
                if let Some(entries) = log {
                    entries.push(CallStep::Check);
                }
                let root_text = <&str>::from(root(&request.text)).to_owned();
                asked
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(request);
                if let Some(entry) = by_root
                    .iter()
                    .find(|entry| <&str>::from(query_text_text(&entry.root)) == root_text)
                {
                    return entry.answer.clone();
                }
                answers
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .pop_front()
                    .unwrap_or_else(|| {
                        Err(CheckError::ObservationInputs {
                            message: RefusalMessage::default(),
                        })
                    })
            }
        }
    }

    fn summary(&self, checked: &CheckedQuery) -> QuerySummary {
        match &self.mode {
            Mode::Real(service) => service.summary(checked),
            Mode::Scripted { log, summaries, .. } => {
                if let Some(entries) = log {
                    entries.push(CallStep::Summary);
                }
                summaries
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .pop_front()
                    .unwrap_or_else(|| QuerySummary {
                        relations: Vec::new(),
                        operators: Vec::new(),
                    })
            }
        }
    }

    fn locate(&self, checked: &CheckedQuery, word: QueryView<'_>) -> Attribution {
        match &self.mode {
            Mode::Real(service) => service.locate(checked, word),
            Mode::Scripted {
                log,
                place,
                located,
                ..
            } => {
                if let Some(entries) = log {
                    entries.push(CallStep::Locate);
                }
                let mut count = located.lock().unwrap_or_else(PoisonError::into_inner);
                *count = Count::from(usize::from(*count) + 1_usize);
                place.clone()
            }
        }
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
