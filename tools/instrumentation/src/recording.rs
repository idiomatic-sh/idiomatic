//! An in-memory recorder that attributes calls, counts and outcomes to the current thread.
use crate::{Instruments, MeasurementCount, OutcomeName, PointName};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    error::Error,
    fmt,
    sync::{Arc, Mutex, MutexGuard, Weak},
    thread::{self, ThreadId},
};

/// All completed observations for one point on one thread.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PointSnapshot {
    /// Number of successfully completed spans.
    pub calls: u64,
    /// Logical amounts accumulated by caller-defined name, including named zero.
    pub counts: BTreeMap<&'static str, u64>,
    /// Number of occurrences of each outcome at this point.
    pub outcomes: BTreeMap<&'static str, u64>,
}

/// Observations attributed to one thread.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ThreadSnapshot {
    /// Results by point, in lexical order.
    pub points: BTreeMap<&'static str, PointSnapshot>,
}

/// Owned, consistent view of all participating threads.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    /// Results keyed by the identity of the thread that did the work.
    pub threads: HashMap<ThreadId, ThreadSnapshot>,
}

/// Why a recording cannot provide a complete snapshot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum RecordingError {
    /// One call supplied the same count name twice.
    DuplicateCount {
        /// Point whose span supplied the duplicate.
        point: &'static str,
        /// Repeated count name.
        count: &'static str,
    },
    /// Adding this quantity would exceed the full-width count.
    CountOverflow {
        /// Point on the observed thread.
        point: &'static str,
        /// Count whose sum overflowed.
        count: &'static str,
    },
    /// The number of completed calls exceeded u64.
    CallsOverflow {
        /// Point whose call total overflowed.
        point: &'static str,
    },
    /// The number of occurrences of one outcome exceeded u64.
    OutcomeOverflow {
        /// Point reporting the outcome.
        point: &'static str,
        /// Outcome whose total overflowed.
        outcome: &'static str,
    },
    /// A start was closed by a different recorder.
    WrongRecorder,
    /// A start was closed on a different thread.
    WrongThread,
    /// The outer span closed before the innermost one.
    OutOfOrder,
    /// A span is still open. Retry only if its worker can still close it.
    /// Dropping a start without closing it leaves this recording incomplete permanently.
    OpenSpans,
}

impl fmt::Display for RecordingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateCount { point, count } => write!(f, "{point} supplied {count} twice"),
            Self::CountOverflow { point, count } => write!(f, "{point} overflowed {count}"),
            Self::CallsOverflow { point } => write!(f, "{point} overflowed its call count"),
            Self::OutcomeOverflow { point, outcome } => {
                write!(f, "{point} overflowed outcome {outcome}")
            }
            Self::WrongRecorder => f.write_str("span closed by a different recorder"),
            Self::WrongThread => f.write_str("span closed on a different thread"),
            Self::OutOfOrder => f.write_str("spans must close innermost first"),
            Self::OpenSpans => f.write_str("unclosed spans remain"),
        }
    }
}

impl Error for RecordingError {}

#[derive(Debug, Default)]
struct Worker {
    depth: usize,
    snapshot: ThreadSnapshot,
    seen: HashSet<&'static str>,
}

#[derive(Debug, Default)]
struct State {
    workers: HashMap<ThreadId, Worker>,
    error: Option<RecordingError>,
}

/// An open span, consumed exactly once by its originating recorder.
#[derive(Debug)]
pub struct SpanStart {
    owner: Weak<Mutex<State>>,
    thread: ThreadId,
    depth: usize,
    point: &'static str,
}

/// Share a recorder by cloning it. Every clone contributes to the same snapshot.
#[derive(Clone, Debug, Default)]
pub struct Recorder(Arc<Mutex<State>>);

impl Recorder {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Read the completed point totals of every worker.
    ///
    /// # Errors
    ///
    /// A span is still open, or an earlier observation invalidated the recording.
    /// An invalid recording retains its first error and exposes no partial snapshot.
    /// If a worker abandoned its start (for example during unwinding), discard the incomplete recording.
    pub fn snapshot(&self) -> Result<Snapshot, RecordingError> {
        let state = self.state();
        if let Some(error) = state.error {
            return Err(error);
        }
        let mut threads = HashMap::with_capacity(state.workers.len());
        for (thread, worker) in &state.workers {
            if worker.depth != 0 {
                return Err(RecordingError::OpenSpans);
            }
            threads.insert(*thread, worker.snapshot.clone());
        }
        Ok(Snapshot { threads })
    }
}

impl Instruments for Recorder {
    type Start = SpanStart;

    fn enter(&self, point: PointName) -> SpanStart {
        let thread = thread::current().id();
        let mut state = self.state();
        let worker = state.workers.entry(thread).or_default();
        worker.depth += 1;
        SpanStart {
            owner: Arc::downgrade(&self.0),
            thread,
            depth: worker.depth,
            point: point.into(),
        }
    }

    fn leave(&self, start: SpanStart, counts: &[MeasurementCount]) {
        let mut state = self.state();
        if state.error.is_some() {
            return;
        }
        if !Weak::ptr_eq(&start.owner, &Arc::downgrade(&self.0)) {
            state.error = Some(RecordingError::WrongRecorder);
        } else if start.thread != thread::current().id() {
            state.error = Some(RecordingError::WrongThread);
        } else if let Some(worker) = state.workers.get_mut(&start.thread) {
            state.error = close(worker, &start, counts).err();
        }
    }

    fn outcome(&self, point: PointName, outcome: OutcomeName) {
        let mut state = self.state();
        if state.error.is_some() {
            return;
        }
        let point = point.into();
        let outcome = outcome.into();
        let worker = state.workers.entry(thread::current().id()).or_default();
        let entry = worker
            .snapshot
            .points
            .entry(point)
            .or_default()
            .outcomes
            .entry(outcome)
            .or_default();
        if let Some(total) = entry.checked_add(1) {
            *entry = total;
        } else {
            state.error = Some(RecordingError::OutcomeOverflow { point, outcome });
        }
    }
}

fn close(
    worker: &mut Worker,
    start: &SpanStart,
    counts: &[MeasurementCount],
) -> Result<(), RecordingError> {
    if start.depth != worker.depth {
        return Err(RecordingError::OutOfOrder);
    }
    worker.depth -= 1;
    worker.seen.clear();
    let point = start.point;
    let totals = worker.snapshot.points.entry(point).or_default();
    totals.calls = totals
        .calls
        .checked_add(1)
        .ok_or(RecordingError::CallsOverflow { point })?;
    for count in counts {
        let name = count.name.into();
        if !worker.seen.insert(name) {
            return Err(RecordingError::DuplicateCount { point, count: name });
        }
        let amount = totals.counts.entry(name).or_default();
        *amount = amount
            .checked_add(count.value.into())
            .ok_or(RecordingError::CountOverflow { point, count: name })?;
    }
    Ok(())
}
