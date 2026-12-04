// Compile probes of domain/measure: its listed interface used the way the moved code uses it.
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use ryo_measure::{
    EnterCount, Instruments, InstrumentsOff, OutcomeName, PointName, RecordedEvent, RecordedEvents,
    RecordingInstruments, RowsIn, RowsOut, Unmeasured,
};

/// What a step ledger adapter's `enter` hands back to `leave`: the point and the clock reading taken at it.
struct LedgerStart {
    /// The point entered.
    point: PointName,
    /// The clock reading at the enter.
    began: Instant,
}

/// What the ledger keeps per point: rows read, rows made, nanoseconds spent.
#[derive(Default)]
struct LedgerStep {
    /// Rows the point read, summed over its leaves.
    rows_in: u64,
    /// Rows the point made, summed over its leaves.
    rows_out: u64,
    /// Nanoseconds between enter and leave, summed.
    took: u64,
}

/// An adapter of `Instruments` that keeps state across workers, as `ryo_profile`'s adapters do (mirrors
/// `pub fn leave(start: ThreadTime, kind: &str, rows: usize, ran: bool) {` @2a207464c:crates/ryo/crates/values/src/profile.rs:113):
/// a shared `Mutex<HashMap>` behind an `Arc` meets `Clone + Send + Sync + 'static` in safe Rust.
#[derive(Clone)]
struct StepLedger {
    /// Every point's step, shared by every clone of the adapter.
    steps: Arc<Mutex<HashMap<&'static str, LedgerStep>>>,
}

impl Instruments for StepLedger {
    type Start = LedgerStart;
    fn enter(&self, point: PointName) -> Self::Start {
        LedgerStart { point, began: Instant::now() }
    }
    fn leave(&self, start: Self::Start, rows_in: RowsIn, rows_out: RowsOut) {
        let took = u64::try_from(start.began.elapsed().as_nanos()).unwrap_or(u64::MAX);
        let mut steps = self.steps.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let step = steps.entry(start.point.0).or_default();
        step.rows_in += rows_in.0;
        step.rows_out += rows_out.0;
        step.took += took;
    }
    fn outcome(&self, point: PointName, outcome: OutcomeName) {
        let mut steps = self.steps.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        steps.entry(point.0).or_default();
        steps.entry(outcome.0).or_default().rows_out += 1;
    }
}

/// Finding 1 and ledger L1 (proof): `Instruments` is `'static`, so an adapter erases into a boxed `Any` with no bound of
/// the caller's own (mirrors `walker: Arc<dyn WalkEngine>,` @2a207464c:crates/ryo/crates/executor/src/check_session/linked.rs:18).
fn erase<I: ryo_measure::Instruments>(i: I) -> Box<dyn std::any::Any + Send + Sync> {
    Box::new(i)
}

/// The engine a language hands the run, erased once per run (a local stand-in for outbound/language's `WalkEngine`).
trait WalkEngine: Send + Sync {
    /// Walks one file of `rows` rows and answers the rows it made.
    fn walk(&self, rows: RowsIn) -> RowsOut;
}

/// A walk service generic over the injected adapter, as `factory::linked<I: Instruments>` builds it.
struct MeasuredWalk<I: Instruments> {
    /// The adapter the edge passed to `new`.
    instruments: I,
}

impl<I: Instruments> WalkEngine for MeasuredWalk<I> {
    fn walk(&self, rows: RowsIn) -> RowsOut {
        let start = self.instruments.enter(PointName("language.walk"));
        let made = RowsOut(rows.0);
        self.instruments.leave(start, rows, made);
        made
    }
}

/// Finding 1: a factory bounded only by `I: Instruments` erases its service into `Arc<dyn ..>` (E0310 without the
/// trait's `'static`; mirrors `walker: Arc<dyn WalkEngine>,` @2a207464c:crates/ryo/crates/executor/src/check_session/linked.rs:18).
fn linked<I: Instruments>(instruments: I) -> Arc<dyn WalkEngine> {
    Arc::new(MeasuredWalk { instruments })
}

/// Finding 1: a point as an operator opens and closes it, and a clone of the adapter moved to a spawned worker with no
/// `'static` written by the caller (mirrors `pub fn enter(node: usize, input: usize) -> Option<ThreadTime> {`
/// @2a207464c:crates/ryo/crates/values/src/profile.rs:83): the `Start` is moved across the work and handed back.
fn operator_point<I: Instruments>(kit: &I, rows: &[u64]) -> usize {
    let start = kit.enter(PointName("operators.kernel.select"));
    let kept = rows.iter().filter(|row| **row % 2 == 0).count();
    kit.leave(start, RowsIn(rows.len() as u64), RowsOut(kept as u64));
    let worker = kit.clone();
    let joined = std::thread::spawn(move || worker.outcome(PointName("operators.kernel.select"), OutcomeName("kept"))).join();
    if joined.is_err() { 0 } else { kept }
}

/// Every adapter the crate lists is an `Instruments` an edge or a test may hand to `new` (findings 1 and N15; mirrors
/// `pub fn enter(node: usize, input: usize) -> Option<ThreadTime> {` @2a207464c:crates/ryo/crates/values/src/profile.rs:83):
/// the Off and the recorder pass the bound, the recorder has `Default`, and the Off's start is `Unmeasured`.
fn listed_adapters() -> usize {
    fn adapter<I: Instruments>(instruments: I) -> I {
        instruments
    }
    let off: InstrumentsOff = adapter(InstrumentsOff::new());
    let _unmeasured: Unmeasured = off.enter(PointName("measure.probe"));
    let recorder = adapter(RecordingInstruments::default());
    let _erased = (erase(off), erase(recorder.clone()), erase(StepLedger { steps: Arc::default() }));
    let _walk = linked(recorder.clone());
    let EnterCount(count) = recorder.enters(PointName("measure.probe"));
    usize::try_from(count).unwrap_or(usize::MAX)
}

/// Profile request R1: `Unmeasured` is a unit struct, so an adapter outside measure answers the value itself from
/// `enter` (mirrors `pub fn enter(node: usize, input: usize) -> Option<ThreadTime> {`
/// @2a207464c:crates/ryo/crates/values/src/profile.rs:83, whose dormant ledger answers no start).
#[derive(Clone)]
struct CountsOnly {
    /// Outcomes counted, shared by every clone of the adapter.
    outcomes: Arc<Mutex<u64>>,
}

impl Instruments for CountsOnly {
    type Start = Unmeasured;
    fn enter(&self, _point: PointName) -> Self::Start {
        Unmeasured
    }
    fn leave(&self, _start: Self::Start, _rows_in: RowsIn, _rows_out: RowsOut) {}
    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {
        *self.outcomes.lock().unwrap_or_else(std::sync::PoisonError::into_inner) += 1;
    }
}

/// Finding N15: `RecordedEvent` is `Copy`, so a test reads an event out of the recorder's list and keeps comparing it
/// (mirrors `metrics[0] += u64::from(ran);` @2a207464c:crates/ryo/crates/values/src/profile.rs:122).
fn first_left(events: &RecordedEvents) -> usize {
    let left = events.0.iter().copied().filter(|event| matches!(event, RecordedEvent::Left(..))).count();
    let first = events.0.first().copied();
    left + usize::from(first.is_some_and(|event| events.0.contains(&event)))
}

/// The contract cases every adapter runs, and the check each crate's `<crate>_enters_every_point` test runs (finding 4:
/// both in `instruments::fixtures::tool_contract`; mirrors `pub fn leave(start: ThreadTime, kind: &str, rows: usize, ran: bool) {`
/// @2a207464c:crates/ryo/crates/values/src/profile.rs:113).
fn contract_cases(recorder: RecordingInstruments) {
    ryo_measure::instruments::fixtures::tool_contract::tool_contract(recorder.clone());
    ryo_measure::instruments::fixtures::tool_contract::reports_every_point(
        &recorder.events(),
        &[PointName("operators.run")],
    );
}
