//! Verify statement dispatch through a fresh borrowed session per query.
use super::typing::{TypedControl, prepare_typed, verify_typed};
use ryo_plan::typing::{
    interface::TypingServicePort,
    types::{LocatedFault, PreparedTyping, TypedQuery, TypingRefusal},
};
use ryo_plan::typing_sessions::interface::{StatementTypingServicePort, TypingSessionsServicePort};
use ryo_relations::CatalogService;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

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
    kit: &ryo_replay::RecordingKit,
) -> (impl TypingServicePort + use<>, Arc<AtomicUsize>) {
    let runs = Arc::new(AtomicUsize::new(0));
    let owner = ObservedSessions {
        sessions: ryo_plan::factory::new(
            kit.at_point("ryo_plan::typing_sessions::service::session"),
        )
        .sessions(),
        runs: Arc::clone(&runs),
    };
    let checker = ryo_plan::factory::new((
        CatalogService,
        ryo_relations::DescriptionService,
        ryo_relations::TermsService,
        owner,
    ))
    .typing();
    (checker, runs)
}

/// Verify that one successful direct query runs one fresh statement session.
pub(crate) struct StatementSessionReplay;

impl<L: TypingServicePort + 'static> ReplayCase<ryo_replay::RecordingKit, (L, Arc<AtomicUsize>)>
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
        let control = prepare_typed(capture, "controls/direct.ryoql", "TYPED-SELECT\t", checker)?;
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
        verify_typed(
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
