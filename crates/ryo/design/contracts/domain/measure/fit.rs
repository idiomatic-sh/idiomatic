// Compile probes of domain/measure: its listed interface used the way the moved code uses it.
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use ryo_measure::instruments::service;
use ryo_measure::{
    Instruments, InstrumentsOff, OutcomeName, PointName, RowsIn, RowsOut, Unmeasured,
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
    /// Completed calls distinguish nested leaves across worker clones.
    leaves: usize,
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
        step.leaves += 1;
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
        let start = self.instruments.enter(service::point_literal(b"language.walk"));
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
    let start = kit.enter(service::point_literal(b"operators.kernel.select"));
    let kept = rows.iter().filter(|row| **row % 2 == 0).count();
    kit.leave(start, RowsIn::from(u64::try_from(rows.len()).unwrap_or(u64::MAX)), RowsOut::from(u64::try_from(kept).unwrap_or(u64::MAX)));
    let worker = kit.clone();
    let joined = std::thread::spawn(move || worker.outcome(service::point_literal(b"operators.kernel.select"), service::outcome_literal(b"kept"))).join();
    if joined.is_err() { 0 } else { kept }
}

/// M1.2, findings 8/23. Every adapter the crate lists is an `Instruments` an edge or a test may hand to `new` (findings 1 and N15; mirrors
/// `pub fn enter(node: usize, input: usize) -> Option<ThreadTime> {` @2a207464c:crates/ryo/crates/values/src/profile.rs:83):
/// the Off and a local adapter pass the bound, and the Off start is Unmeasured.
fn listed_adapters() -> usize {
    fn require_bounds<T: Clone + Send + Sync + 'static>(_: &T) {}
    fn witness<I: Instruments>(kit: &I) {
        require_bounds(kit);
    }
    fn adapter<I: Instruments>(instruments: I) -> I {
        instruments
    }
    let off: InstrumentsOff = adapter(service::off());
    let qualified: ryo_measure::instruments::service::InstrumentsService = off;
    let alias: ryo_measure::instruments::service::InstrumentsOff = qualified;
    let start: Unmeasured = alias.enter(service::point_literal(b"measure.probe"));
    off.leave(start, RowsIn::from(0), RowsOut::from(0));
    let ledger = StepLedger { steps: Arc::default() };
    witness(&off);
    witness(&ledger);
    let _erased = erase(ledger.clone());
    let walk = linked(ledger.clone());
    assert_eq!(u64::from(walk.walk(RowsIn::from(7))), 7);
    let totals = ledger.steps.lock().unwrap();
    assert_eq!(totals["language.walk"].rows_out, 7);
    totals.len()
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

/// Exercise the contract on both the default and a local implementation with observable state.
fn local_worker_cases() {
    let ledger = StepLedger { steps: Arc::default() };
    check_constants::<1>(&ledger);
    worker_spans(service::off()).unwrap();
    worker_spans(ledger.clone()).unwrap();
    let leaves: usize = ledger.steps.lock().unwrap().values().map(|point| point.leaves).sum();
    assert_eq!(leaves, 5); // one local span and four spans in the local two-worker exercise
    let steps = ledger.steps.lock().unwrap();
    assert_eq!((steps["measure.outer"].rows_in, steps["measure.outer"].rows_out), (34, 22));
    assert_eq!((steps["measure.inner"].rows_in, steps["measure.inner"].rows_out), (10, 6));
    assert_eq!(steps["refused"].rows_out, 2);
}

/// M1.5, finding 15: const contexts accept the opaque constructors (values/src/profile.rs:83,113).
/// Generic associated constants defer evaluation of the generated stub bodies.
struct StaticInputs<const N: usize>;

impl<const N: usize> StaticInputs<N> {
    /// The library owns the static spelling at declaration.
    const WALK: PointName = service::point_literal(b"language.walk");
    /// Const outcome literals need no allocation.
    const OK: OutcomeName = service::outcome_literal(b"ok");

}

/// M1.4, finding 21: each worker closes distinct nested spans on its own stack (profile.rs:115–125).
fn worker_spans<I: Instruments>(kit: I) -> std::thread::Result<()> {
    std::thread::scope(|scope| {
        let run = || {
            let outer = kit.enter(service::point_literal(b"measure.outer"));
            let inner = kit.enter(service::point_literal(b"measure.inner"));
            kit.outcome(service::point_literal(b"measure.inner"), service::outcome_literal(b"refused"));
            kit.leave(inner, RowsIn::from(5), RowsOut::from(3));
            kit.leave(outer, RowsIn::from(17), RowsOut::from(11));
        };
        let other = scope.spawn(run);
        run();
        other.join()
    })
}

/// Use both caller-owned constant names and observe the paired row counts through the local mock.
fn check_constants<const N: usize>(kit: &StepLedger) {
    let point = StaticInputs::<N>::WALK;
    let start = kit.enter(point);
    kit.outcome(point, StaticInputs::<N>::OK);
    kit.leave(start, RowsIn::from(13), RowsOut::from(7));
    let steps = kit.steps.lock().unwrap();
    assert_eq!(steps["language.walk"].rows_in, 13);
    assert_eq!(steps["language.walk"].rows_out, 7);
}
