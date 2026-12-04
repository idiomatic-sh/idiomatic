// Compile probes of domain/measure: its listed interface used the way the moved code uses it.
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use ryo_measure::{
    Instruments, InstrumentsOff, OutcomeName, PointName, RecordedEvent, RecordedEvents,
    RecordingInstruments, RowsIn, RowsOut, Unmeasured,
};

/// L1 type-only support (values/src/profile.rs:83,113). What a step ledger adapter's `enter` hands back to `leave`: the point and the clock reading taken at it.
struct LedgerStart {
    /// The point entered.
    point: PointName,
    /// The clock reading at the enter.
    began: Instant,
}

/// L1 type-only support (values/src/profile.rs:120). What the ledger keeps per point: rows read, rows made, nanoseconds spent.
#[derive(Default)]
struct LedgerStep {
    /// Rows the point read, summed over its leaves.
    rows_in: u64,
    /// Rows the point made, summed over its leaves.
    rows_out: u64,
    /// Nanoseconds between enter and leave, summed.
    took: u64,
}

/// L1 type-only witness of associated state and worker sharing, independent of CPU or nested-ledger arithmetic.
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
        let step = steps.entry(start.point.into()).or_default();
        step.rows_in += u64::from(rows_in);
        step.rows_out += u64::from(rows_out);
        step.took += took;
    }
    fn outcome(&self, point: PointName, outcome: OutcomeName) {
        let mut steps = self.steps.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        steps.entry(point.into()).or_default();
        steps.entry(outcome.into()).or_default().rows_out += 1;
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
        let start = self.instruments.enter(PointName::literal(b"language.walk"));
        let made = RowsOut::from(u64::from(rows));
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
    let start = kit.enter(PointName::literal(b"operators.kernel.select"));
    let kept = rows.iter().filter(|row| **row % 2 == 0).count();
    kit.leave(start, RowsIn::from(u64::try_from(rows.len()).unwrap_or(u64::MAX)), RowsOut::from(u64::try_from(kept).unwrap_or(u64::MAX)));
    let worker = kit.clone();
    let joined = std::thread::spawn(move || worker.outcome(PointName::literal(b"operators.kernel.select"), OutcomeName::literal(b"kept"))).join();
    if joined.is_err() { 0 } else { kept }
}

/// M1.2, findings 8/23. Every adapter the crate lists is an `Instruments` an edge or a test may hand to `new` (findings 1 and N15; mirrors
/// `pub fn enter(node: usize, input: usize) -> Option<ThreadTime> {` @2a207464c:crates/ryo/crates/values/src/profile.rs:83):
/// the Off and the recorder pass the bound, the recorder has `Default`, and the Off's start is `Unmeasured`.
fn listed_adapters() -> usize {
    fn adapter<I: Instruments>(instruments: I) -> I {
        instruments
    }
    let off: InstrumentsOff = adapter(InstrumentsOff::new());
    let qualified: ryo_measure::instruments::service::InstrumentsService = off;
    let alias: ryo_measure::instruments::service::InstrumentsOff = qualified;
    let start: Unmeasured = alias.enter(PointName::literal(b"measure.probe"));
    off.leave(start, RowsIn::from(0), RowsOut::from(0));
    let recorder = adapter(RecordingInstruments::default());
    let _erased = (erase(off), erase(recorder.clone()), erase(StepLedger { steps: Arc::default() }));
    let _walk = linked(recorder.clone());
    let count = u64::from(recorder.enters(PointName::literal(b"measure.probe")));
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

/// M1.3/M3.40, finding 11: type-check the flat and qualified helper calls on a populated snapshot.
/// The contract cases every adapter runs, and the check each crate's `<crate>_enters_every_point` test runs (finding 4:
/// both in `instruments::fixtures::tool_contract`; mirrors `pub fn leave(start: ThreadTime, kind: &str, rows: usize, ran: bool) {`
/// @2a207464c:crates/ryo/crates/values/src/profile.rs:113).
fn contract_cases(recorder: RecordingInstruments) {
    let point = PointName::literal(b"operators.run");
    let start = recorder.enter(point);
    recorder.leave(start, RowsIn::from(1), RowsOut::from(2));
    ryo_measure::tool_contract(recorder.clone());
    ryo_measure::reports_every_point(&recorder.events(), &[point]);
    ryo_measure::instruments::fixtures::tool_contract::tool_contract(recorder.clone());
    ryo_measure::instruments::fixtures::tool_contract::reports_every_point(
        &recorder.events(),
        &[PointName::literal(b"operators.run")],
    );
}

/// M1.5, finding 15: const contexts accept the opaque constructors (values/src/profile.rs:83,113).
/// Generic associated constants defer evaluation of the generated stub bodies.
struct StaticInputs<const N: usize>;

impl<const N: usize> StaticInputs<N> {
    /// The library owns the static spelling at declaration.
    const WALK: PointName = PointName::literal(b"language.walk");
    /// Const outcome literals need no allocation.
    const OK: OutcomeName = OutcomeName::literal(b"ok");
    /// Static input counts use little-endian construction.
    const READ: RowsIn = RowsIn::from_le_bytes(13u64.to_le_bytes());
    /// Static output counts have their own nominal type.
    const MADE: RowsOut = RowsOut::from_le_bytes(7u64.to_le_bytes());
    /// The fixture exposes the same conversion for its count.
    const ENTERED: ryo_measure::EnterCount = ryo_measure::EnterCount::from_le_bytes(1u64.to_le_bytes());
}

/// M1.4, finding 21: each worker closes distinct nested spans on its own stack (profile.rs:115–125).
fn worker_spans<I: Instruments>(kit: I) -> std::thread::Result<()> {
    std::thread::scope(|scope| {
        let run = || {
            let outer = kit.enter(PointName::literal(b"measure.outer"));
            let inner = kit.enter(PointName::literal(b"measure.inner"));
            kit.leave(inner, RowsIn::from(5), RowsOut::from(3));
            kit.leave(outer, RowsIn::from(17), RowsOut::from(11));
        };
        let other = scope.spawn(run);
        run();
        other.join()
    })
}
