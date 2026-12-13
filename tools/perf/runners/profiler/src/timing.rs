//! Timed spans on the worker that opened them. Only registration and final
//! collection take the shared registry lock. The application joins its workers
//! before collecting, so independent worker clocks never have to synchronize.
use cpu_time::ThreadTime;
use instrumentation::recording::{Recorder, SpanStart};
use instrumentation::{Instruments, MeasurementCount, OutcomeName, PointName};
use serde::Serialize;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::thread::{self, ThreadId};
use std::time::Instant;

/// Paired readings, compared only on the same thread.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Reading {
    /// Monotonic wall nanoseconds.
    pub wall_ns: u128,
    /// Thread CPU nanoseconds.
    pub cpu_ns: u128,
}

impl Reading {
    /// Reject clock reversals instead of reporting a zero cost.
    fn since(self, earlier: Self) -> Option<Self> {
        Some(Self {
            wall_ns: self.wall_ns.checked_sub(earlier.wall_ns)?,
            cpu_ns: self.cpu_ns.checked_sub(earlier.cpu_ns)?,
        })
    }

    /// Reject overflowing totals before publishing a partial record.
    fn plus(self, other: Self) -> Option<Self> {
        Some(Self {
            wall_ns: self.wall_ns.checked_add(other.wall_ns)?,
            cpu_ns: self.cpu_ns.checked_add(other.cpu_ns)?,
        })
    }
}

/// Clock selected at the profiling root.
pub trait Clock: Clone + Send + Sync + 'static {
    /// Return a sample, or signal failure to read the clock.
    fn read(&self) -> Option<Reading>;
}

/// Native monotonic clock paired with CPU consumed on the calling thread.
#[derive(Clone, Copy, Debug)]
pub struct NativeClock(Instant);

impl Default for NativeClock {
    fn default() -> Self {
        Self(Instant::now())
    }
}

impl Clock for NativeClock {
    fn read(&self) -> Option<Reading> {
        Some(Reading {
            wall_ns: self.0.elapsed().as_nanos(),
            cpu_ns: ThreadTime::try_now().ok()?.as_duration().as_nanos(),
        })
    }
}

/// Sums over complete invocations of a point on a single thread.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Times {
    /// Time in this point, excluding instrumented child calls on its thread.
    pub own: Reading,
    /// Own time plus all child intervals. Nested spans overlap in this column.
    pub inclusive: Reading,
}

/// Observations for a single worker and point, including outcomes without a span.
#[derive(Clone, Debug, Serialize)]
pub struct PointReport {
    /// Number of finished invocations.
    pub calls: u64,
    /// Time spent in this point.
    pub time: Times,
    /// Logical counts supplied at the production call site.
    pub counts: BTreeMap<&'static str, u64>,
    /// Outcome counts supplied at the production call site.
    pub outcomes: BTreeMap<&'static str, u64>,
}

/// One worker, identified within this process.
#[derive(Clone, Debug, Serialize)]
pub struct WorkerReport {
    /// Thread identity, independent of the order workers registered.
    pub thread: String,
    /// Observations ordered by point name.
    pub points: BTreeMap<&'static str, PointReport>,
}

/// An open frame. A parent is paused while its children run.
#[derive(Debug, Default)]
struct Frame {
    /// Time already spent executing outside child calls.
    own: Reading,
    /// Accumulated inclusive durations of immediate children.
    children: Reading,
}

/// Each worker has an independent logical recorder and timing stack.
#[derive(Debug, Default)]
struct Worker {
    /// Existing recorder validates nesting, counts, and outcomes.
    counts: Recorder,
    /// Outermost span first.
    stack: Vec<Frame>,
    /// Start of the current contiguous segment on this thread.
    resumed: Option<Reading>,
    /// Aggregates across completed invocations.
    totals: BTreeMap<&'static str, Times>,
    /// Failed clocks or invalid timing arithmetic invalidate the entire profile.
    invalid: bool,
}

impl Worker {
    /// End the current segment before observing a nested event.
    fn pause(&mut self, now: Option<Reading>) -> Option<()> {
        if let Some(active) = self.stack.last_mut() {
            active.own = active.own.plus(now?.since(self.resumed.take()?)?)?;
        }
        Some(())
    }

    /// Credit this invocation to its point and to the parent exactly once.
    fn close(&mut self, point: &'static str, now: Option<Reading>) -> Option<()> {
        self.pause(now)?;
        let frame = self.stack.pop()?;
        let inclusive = frame.own.plus(frame.children)?;
        if let Some(parent) = self.stack.last_mut() {
            parent.children = parent.children.plus(inclusive)?;
        }
        let total = self.totals.entry(point).or_default();
        total.own = total.own.plus(frame.own)?;
        total.inclusive = total.inclusive.plus(inclusive)?;
        Some(())
    }

    /// Extract both kinds of measurement only after recording finishes.
    fn report(&self, id: ThreadId) -> Result<WorkerReport, String> {
        let mut observations = self.counts.snapshot().map_err(|error| error.to_string())?;
        if self.invalid || !self.stack.is_empty() {
            return Err(format!("invalid or incomplete timing on {id:?}"));
        }
        let worker = observations
            .threads
            .remove(&id)
            .ok_or_else(|| format!("no observations on {id:?}"))?;
        let points = worker
            .points
            .into_iter()
            .map(|(name, recorded)| {
                let time = self.totals.get(name).copied().unwrap_or_default();
                (
                    name,
                    PointReport {
                        calls: recorded.calls,
                        time,
                        counts: recorded.counts,
                        outcomes: recorded.outcomes,
                    },
                )
            })
            .collect();
        Ok(WorkerReport {
            thread: format!("{id:?}"),
            points,
        })
    }
}

/// Index the per-worker buffers by native thread identity.
type Registry = Mutex<HashMap<ThreadId, Arc<Mutex<Worker>>>>;

/// Cache a weak handle so an idle worker cannot keep a finished profile alive.
#[derive(Default)]
struct Last {
    /// Distinguish successive profiles on a reused thread.
    owner: Weak<Registry>,
    /// This thread's buffer, owned by the registry.
    worker: Weak<Mutex<Worker>>,
}
thread_local! {
    /// Fast path for calls on a previously registered worker.
    static LAST: RefCell<Last> = RefCell::new(Last::default());
}

/// Recover the inner state for diagnostics after a failed observation.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Shared profiling adapter. Each instance represents one invocation.
#[derive(Clone, Debug)]
pub struct TimedRecorder<C> {
    /// Native or deterministic paired clock.
    clock: C,
    /// Participating workers, retained until results are read.
    workers: Arc<Registry>,
}

/// The recording contract's validation token and point name.
#[derive(Debug)]
pub struct Start(SpanStart, &'static str);

impl<C: Clock> TimedRecorder<C> {
    /// Bind the measurement clock once at composition.
    pub fn new(clock: C) -> Self {
        Self {
            clock,
            workers: Arc::default(),
        }
    }

    /// Reuse the current thread's registration, or allocate it on the first call.
    fn worker(&self) -> Arc<Mutex<Worker>> {
        LAST.with_borrow_mut(|last| {
            if std::ptr::eq(last.owner.as_ptr(), Arc::as_ptr(&self.workers))
                && let Some(worker) = last.worker.upgrade()
            {
                return worker;
            }
            let worker = Arc::clone(
                lock(&self.workers)
                    .entry(thread::current().id())
                    .or_default(),
            );
            last.owner = Arc::downgrade(&self.workers);
            last.worker = Arc::downgrade(&worker);
            worker
        })
    }

    /// Collect all joined workers, including those that already exited.
    ///
    /// # Errors
    /// Reject incomplete spans, wrong ownership, invalid counts, and broken clocks.
    pub fn snapshot(&self) -> Result<Vec<WorkerReport>, String> {
        let mut reports = lock(&self.workers)
            .iter()
            .map(|(id, worker)| lock(worker).report(*id))
            .collect::<Result<Vec<_>, _>>()?;
        reports.sort_unstable_by(|first, second| first.thread.cmp(&second.thread));
        Ok(reports)
    }
}

impl<C: Clock> Instruments for TimedRecorder<C> {
    type Start = Start;

    fn enter(&self, point: PointName) -> Start {
        let now = self.clock.read();
        let worker = self.worker();
        let mut state = lock(&worker);
        if state.pause(now).is_none() {
            state.invalid = true;
        }
        let start = state.counts.enter(point);
        state.stack.push(Frame::default());
        state.resumed = self.clock.read();
        Start(start, point.into())
    }

    fn leave(&self, start: Start, counts: &[MeasurementCount]) {
        let now = self.clock.read();
        let worker = self.worker();
        let mut state = lock(&worker);
        state.counts.leave(start.0, counts);
        if state.close(start.1, now).is_none() {
            state.invalid = true;
        }
        if !state.stack.is_empty() {
            state.resumed = self.clock.read();
        }
    }

    fn outcome(&self, point: PointName, outcome: OutcomeName) {
        let now = self.clock.read();
        let worker = self.worker();
        let mut state = lock(&worker);
        if state.pause(now).is_none() {
            state.invalid = true;
        }
        state.counts.outcome(point, outcome);
        if !state.stack.is_empty() {
            state.resumed = self.clock.read();
        }
    }
}
