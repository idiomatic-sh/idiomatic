//! Verify statement dispatch through a fresh borrowed session per query.

use super::typing;
use super::typing::TypedControl;
use crate::graph as setup;
use ryo_plan::statement_typing::interface::StatementTypingServicePort;
use ryo_plan::typing::interface::TypingServicePort;
use ryo_plan::typing::types::LocatedFault;
use ryo_plan::typing::types::PreparedTyping;
use ryo_plan::typing::types::TypedQuery;
use ryo_plan::typing::types::TypingRefusal;
use ryo_plan::typing_sessions::interface::TypingSessionsServicePort;
use ryo_replay::Capture;
use ryo_replay::OperationId;
use ryo_replay::OracleChecks;
use ryo_replay::Preparation;
use ryo_replay::RecordingKit;
use ryo_replay::ReplayCase;
use ryo_replay::ReplayError;
use std::sync::Arc;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;

/// Observe the selected session while the checker prepares the real catalog and vocabulary.
struct ObservedSessions<S> {
    /// Production statement sessions and their selected recorder.
    sessions: S,
    /// Number of statements dispatched through this owner.
    runs: Arc<AtomicUsize>,
}

impl<S: TypingSessionsServicePort> TypingSessionsServicePort for ObservedSessions<S> {
    type Instruments = S::Instruments;

    fn instruments(&self) -> &Self::Instruments {
        self.sessions.instruments()
    }

    fn session(&self) -> impl StatementTypingServicePort {
        ObservedStatement {
            statement: self.sessions.session(),
            runs: &self.runs,
        }
    }
}

/// Count dispatch to the real statement checker.
struct ObservedStatement<'a, S> {
    /// Borrowed statement checker.
    statement: S,
    /// Runs observed by the prepared replay.
    runs: &'a AtomicUsize,
}
impl<S: StatementTypingServicePort> StatementTypingServicePort for ObservedStatement<'_, S> {
    fn run_typing(&self, prepared: PreparedTyping<'_>) -> Result<TypedQuery, TypingRefusal> {
        let _previous = self.runs.fetch_add(1, Ordering::Relaxed);
        self.statement.run_typing(prepared)
    }
}

/// Bind the observer and the production checker before timing begins.
pub(crate) fn observed_checker(
    kit: &RecordingKit,
) -> (impl TypingServicePort + use<>, Arc<AtomicUsize>) {
    let runs = Arc::new(AtomicUsize::new(0));
    let owner = ObservedSessions {
        sessions: setup::sessions(kit.at_point("ryo_plan::typing_sessions::service::session")),
        runs: Arc::clone(&runs),
    };
    let checker = setup::typing(setup::relations(owner.instruments().clone()), owner);
    (checker, runs)
}

/// Verify that one successful direct query runs one fresh statement session.
pub(crate) struct StatementSessionReplay;

impl<L: TypingServicePort + 'static> ReplayCase<RecordingKit, (L, Arc<AtomicUsize>)>
    for StatementSessionReplay
{
    const OPERATION: OperationId = OperationId::new("plan.typing.session");
    type Prepared = (TypedControl<L>, Arc<AtomicUsize>);
    type Expected = Vec<String>;
    type Output<'a> = (Result<TypedQuery, Box<LocatedFault>>, usize);

    fn prepare(
        capture: &Capture,
        kit: (L, Arc<AtomicUsize>),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (checker, runs) = kit;
        let control =
            typing::prepare_typed(capture, "controls/direct.ryoql", "TYPED-SELECT\t", checker)?;
        Ok(Preparation {
            prepared: (control.prepared, runs),
            expected: control.expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let (control, runs) = state;
        let result = control.service.check(&control.query);
        (result, runs.load(Ordering::Relaxed))
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        typing::verify_typed(
            "session-headings",
            "TYPED-SELECT",
            expected,
            &actual.0,
            checks,
        );
        checks.check(
            "one-statement-session",
            if actual.1 == 1 {
                Ok(())
            } else {
                Err(ReplayError::new("expected one statement session per query"))
            },
        );
    }
}
