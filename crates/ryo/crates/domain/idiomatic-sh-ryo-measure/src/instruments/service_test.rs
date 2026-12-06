//! Off and recording adapter cases across workers and batches.

use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::{Instruments, InstrumentsOff, OutcomeName, PointName, RowsIn, RowsOut, Unmeasured};
use std::sync::{Arc, Mutex};
use std::thread::{self, ThreadId};

/// The enclosing worker point.
const OUTER: PointName = super::service::point_literal(b"measure.outer");
/// The worker's fallible inner point.
const INNER: PointName = super::service::point_literal(b"measure.inner");
/// The batch surrounding the row loop.
const BATCH: PointName = super::service::point_literal(b"measure.batch");
/// The outcome reported by the fallible step.
const REFUSED: OutcomeName = super::service::outcome_literal(b"refused");

/// The outcome reported when the inner operation finishes.
const COMPLETED: OutcomeName = super::service::outcome_literal(b"completed");

/// One call made to the adapter.
#[derive(Debug, PartialEq, Eq)]
enum Event {
    /// A point has opened.
    Enter(PointName),
    /// A particular outcome occurred.
    Outcome(PointName, OutcomeName),
    /// The matching start was closed with the indicated counts.
    Leave(PointName, RowsIn, RowsOut),
}

/// Shares observations between worker clones.
#[derive(Clone, Default)]
struct Recorder(Arc<Mutex<Vec<(ThreadId, Event)>>>);

impl Recorder {
    /// Appends an event with the identity of the caller.
    fn record(&self, event: Event) {
        self.0
            .lock()
            .expect("history lock")
            .push((thread::current().id(), event));
    }
}

impl Instruments for Recorder {
    type Start = (ThreadId, PointName);
    fn enter(&self, point: PointName) -> Self::Start {
        self.record(Event::Enter(point));
        (thread::current().id(), point)
    }
    fn leave(&self, start: Self::Start, rows_in: RowsIn, rows_out: RowsOut) {
        assert_eq!(start.0, thread::current().id(), "start crossed threads");
        self.record(Event::Leave(start.1, rows_in, rows_out));
    }
    fn outcome(&self, point: PointName, outcome: OutcomeName) {
        self.record(Event::Outcome(point, outcome));
    }
}

/// The inner operation can refuse early, after closing its own point.
fn inner(instruments: &impl Instruments, refuse: bool) -> Result<(), OutcomeName> {
    let start = instruments.enter(INNER);
    if refuse {
        instruments.outcome(INNER, REFUSED);
        instruments.leave(start, 5.into(), 3.into());
        return Err(REFUSED);
    }
    instruments.outcome(INNER, COMPLETED);
    instruments.leave(start, 5.into(), 3.into());
    Ok(())
}

/// Returns the worker identity after both nested starts have closed.
fn worker(instruments: &impl Instruments, refuse: bool) -> ThreadId {
    let start = instruments.enter(OUTER);
    let result = inner(instruments, refuse);
    instruments.leave(start, 17.into(), 11.into());
    assert_eq!(
        result,
        if refuse { Err(REFUSED) } else { Ok(()) },
        "worker result"
    );
    thread::current().id()
}

/// Drives two independent clones through nested work.
fn workers(instruments: &impl Instruments) -> [ThreadId; 2] {
    let handles = [true, false].map(|refuse| {
        let adapter = instruments.clone();
        thread::spawn(move || worker(&adapter, refuse))
    });
    handles.map(|handle| handle.join().expect("worker completed"))
}

/// Verify the Off start type and exercise two workers.
fn off_nested_workers() {
    let off = super::service::off();
    let start: Unmeasured = off.enter(OUTER);
    off.leave(start, 0.into(), 0.into());
    let [first, second] = workers(&off);
    assert_ne!(first, second, "the test ran on two workers");
}

/// Verify the per-worker call order and exact batch counts independently.
fn local_nested_batch() {
    let recorder = Recorder::default();
    let [refusing, succeeding] = workers(&recorder);
    let history = recorder.0.lock().expect("worker history");
    for (id, outcome) in [(refusing, REFUSED), (succeeding, COMPLETED)] {
        let observed: Vec<_> = history
            .iter()
            .filter(|(worker, _)| *worker == id)
            .map(|(_, event)| event)
            .collect();
        assert_eq!(
            observed,
            [
                &Event::Enter(OUTER),
                &Event::Enter(INNER),
                &Event::Outcome(INNER, outcome),
                &Event::Leave(INNER, 5.into(), 3.into()),
                &Event::Leave(OUTER, 17.into(), 11.into()),
            ],
            "nested events for {id:?}"
        );
    }
    drop(history);
    for count in [64_u64, 256] {
        let batch = Recorder::default();
        let start = batch.enter(BATCH);
        let kept = (0..count).filter(|row| row.is_multiple_of(2)).count();
        batch.leave(
            start,
            count.into(),
            u64::try_from(kept).expect("bounded batch").into(),
        );
        let id = thread::current().id();
        assert_eq!(
            *batch.0.lock().expect("batch history"),
            [
                (id, Event::Enter(BATCH)),
                (id, Event::Leave(BATCH, count.into(), (count / 2).into()))
            ],
            "one span for the whole batch of {count}"
        );
    }
}

/// Checks the adapter and start have no storage.
fn zero_sized() {
    assert_eq!(size_of::<InstrumentsOff>(), 0, "Off storage");
    assert_eq!(size_of::<Unmeasured>(), 0, "start storage");
}

/// The input to a case.
type Input = fn();
/// The answer compared by the runner.
type Value = ();
/// A successful operation has no failure.
type Failure = ();

/// Exercises the case through the public measurement contract.
fn subject(input: Input) -> Result<Value, Failure> {
    std::panic::catch_unwind(input).map_err(|_panic| ())
}

/// Named cases required by the measurement contract.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("zero_sized"),
        word: Word::Succeeds,
        input: || zero_sized,
        expect: Expect::Value(()),
    },
    Case {
        name: CaseName("off_nested_workers"),
        word: Word::Succeeds,
        input: || off_nested_workers,
        expect: Expect::Value(()),
    },
    Case {
        name: CaseName("local_nested_batch"),
        word: Word::Succeeds,
        input: || local_nested_batch,
        expect: Expect::Value(()),
    },
];

#[test]
fn succeeds() -> std::io::Result<()> {
    run(
        CASES,
        Word::Succeeds,
        subject,
        &mut std::io::stdout().lock(),
    )
}
