//! Compose an independently observed caller and a priced scalar in one projection.
use instrumentation::{Instruments, MeasurementCount, OutcomeName, PointName, PullPoint};
use ryo_replay::{ComponentKit, RecordingKit, ReplayError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::thread::ThreadId;

/// The single enclosing physical operation of the captured spelling workloads.
pub(crate) const SELECT: &str =
    "ryo_operators::operator_catalog::collections::operators::select::item::run";

/// Opening the candidate input is a separate production measurement.
pub(crate) const OPEN: &str =
    "ryo_operators::operator_catalog::concepts::candidate_cursor::service::open";

/// Legal entry and return order for one scalar projection.
#[derive(Clone, Copy, Debug, Default)]
enum Projection {
    /// Preparation may invoke unrelated services.
    #[default]
    Preparing,
    /// Waiting for the worker to enter its select operation.
    Ready,
    /// The enclosing select is running on this thread.
    Selecting(ThreadId),
    /// One cursor is opening under the select.
    Opening(ThreadId),
    /// The cursor opened before any row could be emitted.
    Opened(ThreadId),
    /// One writer entered on the selecting thread.
    Writing(ThreadId),
    /// The writer returned and its caller must now return.
    Written(ThreadId),
    /// Exactly one enclosing select and one nested writer returned.
    Complete,
    /// An out-of-order, extra, or cross-thread call invalidated this invocation.
    Rejected,
}

/// Keep the projection visible without charging its setup and publication to the scalar.
#[derive(Clone)]
pub(crate) struct ProjectionKit {
    /// Caller spans are checked independently of the component timing.
    caller: Arc<Mutex<Projection>>,
    /// Every other dispatch must be the single captured writer.
    writer: ComponentKit,
}
impl ProjectionKit {
    /// Install separate observations for this invocation.
    pub(crate) fn new(kit: &RecordingKit) -> Self {
        Self {
            caller: Arc::default(),
            writer: kit.component(),
        }
    }
    /// Clear preparation history at the same boundary as the suite's component recorder.
    pub(crate) fn begin_run(&self) {
        *self.state() = Projection::Ready;
    }
    /// Borrow the current call state without holding the lock over a production body.
    fn state(&self) -> MutexGuard<'_, Projection> {
        self.caller.lock().unwrap_or_else(PoisonError::into_inner)
    }
    /// Verify both calls completed with the writer inside its caller on the same thread.
    pub(crate) fn verify_caller(&self) -> Result<(), ReplayError> {
        let state = *self.state();
        if matches!(state, Projection::Complete) {
            Ok(())
        } else {
            Err(ReplayError::new(format!(
                "expected one select enclosing a cursor open and one same-thread scalar writer, observed {state:?}"
            )))
        }
    }
}
impl Instruments for ProjectionKit {
    type Start = <ComponentKit as Instruments>::Start;
    fn enter(&self, point: PointName) -> Self::Start {
        self.writer.enter(point)
    }
    fn enter_pull(&self, point: PullPoint) -> Self::Start {
        self.writer.enter_pull(point)
    }
    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]) {
        self.writer.leave(start, counts);
    }
    fn outcome(&self, point: PointName, outcome: OutcomeName) {
        self.writer.outcome(point, outcome);
    }
    fn measure_result<T, E>(
        &self,
        point: PointName,
        operation: impl FnOnce() -> Result<T, E>,
    ) -> Result<T, E> {
        self.writer.measure_result(point, operation)
    }
    fn measure<T>(&self, point: PointName, operation: impl FnOnce() -> T) -> T {
        let name = <&str>::from(point);
        let writer = name.starts_with("ryo_operators::compare::collections::functions::")
            && name.ends_with("::item::write");
        let id = thread::current().id();
        {
            let mut state = self.state();
            *state = match (*state, name) {
                (Projection::Preparing, _) => Projection::Preparing,
                (Projection::Ready, SELECT) => Projection::Selecting(id),
                (Projection::Selecting(owner), OPEN) if owner == id => Projection::Opening(id),
                (Projection::Opened(owner), _) if owner == id && writer => Projection::Writing(id),
                _ => Projection::Rejected,
            };
        }
        let value = if matches!(name, SELECT | OPEN) {
            operation()
        } else {
            self.writer.measure(point, operation)
        };
        let mut state = self.state();
        *state = match (*state, name) {
            (Projection::Preparing, _) => Projection::Preparing,
            (Projection::Opening(owner), OPEN) if owner == id => Projection::Opened(id),
            (Projection::Writing(owner), _) if owner == id && writer => Projection::Written(id),
            (Projection::Written(owner), SELECT) if owner == id => Projection::Complete,
            _ => Projection::Rejected,
        };
        value
    }
}
