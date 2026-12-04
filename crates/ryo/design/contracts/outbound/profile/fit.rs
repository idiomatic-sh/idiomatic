// Compile probes of outbound/profile: its listed ports and factories used the way an edge and the moved tools use them.
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::ThreadId;
use std::time::{Duration, Instant};

use ryo_measure::{Instruments, OutcomeName, PointName, RowsIn, RowsOut, Unmeasured};
use ryo_profile::outbound::instruments::factory;
use ryo_profile::outbound::instruments::fixtures::fake::InstrumentsFake;
use ryo_profile::outbound::instruments::interface::{InstrumentsPort, RunClocksPort};
use ryo_profile::outbound::instruments::types::{ClocksLine, MeterLine, MeterLines, PerfControl, TraceFile};

/// One of build 139's clock keys, or the new `worker_cpu` (sdk session/measure.rs:58-67, entry.rs:313-316, :361-364).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum ClockKey {
    /// `prep`: `Clock.prepare`.
    Prep,
    /// `read_parse`: `Clock.read_parse`.
    ReadParse,
    /// `first`: `Clock.screen`.
    First,
    /// `second`: `Clock.evaluate`.
    Second,
    /// `project`: `Clock.project` plus `project_workers_cpu`.
    Project,
    /// `assembly`: `Clock.assemble` plus `delivery_workers_cpu`.
    Assembly,
    /// `bound_proofs`: `Clock.bound_proofs`.
    BoundProofs,
    /// `worker_cpu`: the CPU of jobs off the owner thread (entry.rs:313-316).
    WorkerCpu,
}

/// On which threads a point's CPU counts toward its keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Counted {
    /// Every thread that enters the point.
    EveryThread,
    /// Only a thread that holds no open enclosing point (jobs.rs:11-15).
    OffOwner,
}

/// One row of spec.md section 9's key table: a point name, or a prefix ending in `.`, and what its CPU adds to.
struct KeyRow {
    /// The point's name, or a prefix of names when it ends in `.`.
    point: &'static str,
    /// The keys the point's CPU is added to.
    keys: &'static [ClockKey],
    /// On which threads it counts.
    counted: Counted,
}

/// The key table (spec.md section 9), each row with the build 139 lines it reads.
const TABLE: &[KeyRow] = &[
    // check_session.rs:957 (the host-table part of `Clock.prepare`, per worker)
    KeyRow { point: "execute.open", keys: &[ClockKey::Prep], counted: Counted::EveryThread },
    // check_session.rs:897-914, :950-991 (screens merged, bind and merged plan, per worker and language)
    KeyRow { point: "execute.scan.bind", keys: &[ClockKey::Prep], counted: Counted::EveryThread },
    // check_session.rs:1019-1064 (a file's demand)
    KeyRow { point: "execute.scan.demand", keys: &[ClockKey::Prep], counted: Counted::EveryThread },
    // replay/batch.rs:221-235 (`prepare_rules`, `prepared_rule`)
    KeyRow { point: "lint.lint.load", keys: &[ClockKey::Prep], counted: Counted::EveryThread },
    // check_session.rs:1069-1147
    KeyRow { point: "execute.scan.read_parse", keys: &[ClockKey::ReadParse], counted: Counted::EveryThread },
    // check_session.rs:1202-1278
    KeyRow { point: "execute.scan.fill", keys: &[ClockKey::ReadParse], counted: Counted::EveryThread },
    // check_session.rs:1335-1359
    KeyRow { point: "execute.scan.named", keys: &[ClockKey::ReadParse], counted: Counted::EveryThread },
    // check_session.rs:1148-1201
    KeyRow { point: "execute.scan.contents", keys: &[ClockKey::First], counted: Counted::EveryThread },
    // check_session.rs:1279-1314 (its nested `execute.scan.publish` counts inside it)
    KeyRow {
        point: "execute.scan.checks",
        keys: &[ClockKey::First, ClockKey::BoundProofs],
        counted: Counted::EveryThread,
    },
    // check_session.rs:1374-1611
    KeyRow { point: "execute.rule.", keys: &[ClockKey::Second], counted: Counted::EveryThread },
    // check_session.rs:1392-1431
    KeyRow { point: "execute.scan.project_tables", keys: &[ClockKey::Second], counted: Counted::EveryThread },
    // check_session.rs:1432
    KeyRow { point: "execute.scan.next_file", keys: &[ClockKey::Second], counted: Counted::EveryThread },
    // replay/batch.rs:675-776, :885 (`finish_projects`)
    KeyRow { point: "cross_file.cross_file", keys: &[ClockKey::Project], counted: Counted::EveryThread },
    // replay/batch.rs:313-365 (the closed route inside `register_query`): lint's registration point, ledger L86 (R8)
    KeyRow { point: "lint.lint.register", keys: &[ClockKey::Project], counted: Counted::EveryThread },
    // replay/batch.rs:775 (`project_workers_cpu`)
    KeyRow { point: "cross_file.spread.job", keys: &[ClockKey::Project], counted: Counted::OffOwner },
    // entry.rs:728-818
    KeyRow { point: "lint.lint.decode", keys: &[ClockKey::Assembly], counted: Counted::EveryThread },
    // entry.rs:742-755 (`delivery_workers_cpu`)
    KeyRow { point: "lint.lint.decode_chunk", keys: &[ClockKey::Assembly], counted: Counted::OffOwner },
    // entry.rs:313-316 and jobs.rs:11-15 (`child_cpu`)
    KeyRow { point: "scheduler.job", keys: &[ClockKey::WorkerCpu], counted: Counted::OffOwner },
];

/// The points whose open entry makes a thread the owner of the jobs it runs (jobs.rs:11, the `owner` thread).
const OWNER_POINTS: [&str; 2] = ["scheduler.spread", "scheduler.run"];

/// One open point on a thread's stack: its name and the thread's clock at its enter.
#[derive(Clone, Copy, Debug)]
struct OpenPoint {
    /// The point entered.
    point: PointName,
    /// The thread's clock at the enter: a `Duration`, never the `!Send` `cpu_time::ThreadTime` (finding 18).
    began: Duration,
}

/// A run-counters adapter written as the tool module must write it: per-thread stacks and the key sums behind
/// `Arc`s, so every clone shares them and the adapter is `Clone + Send + Sync + 'static` in safe Rust (findings 1 and 18; mirrors
/// `let start = (std::thread::current().id() != owner).then(super::thread_cpu);` @2a207464c:crates/ryo/crates/executor/src/check_session/jobs.rs:13).
#[derive(Clone, Debug)]
struct RunClocks {
    /// Each thread's open points, innermost last: one lock shared by every worker on each enter and leave.
    open: Arc<Mutex<HashMap<ThreadId, Vec<OpenPoint>>>>,
    /// Each key's summed CPU.
    sums: Arc<Mutex<HashMap<ClockKey, Duration>>>,
    /// Each point's calls and summed CPU, for the METER rows.
    points: Arc<Mutex<HashMap<&'static str, (u64, Duration)>>>,
    /// The start of the probe's stand-in clock (the tool reads `cpu_time::ThreadTime`, not a stub dependency).
    origin: Instant,
}

impl RunClocks {
    /// A fresh adapter.
    fn new() -> Self {
        Self { open: Arc::default(), sums: Arc::default(), points: Arc::default(), origin: Instant::now() }
    }

    /// The table rows a point matches.
    fn rows(point: PointName) -> impl Iterator<Item = &'static KeyRow> {
        TABLE.iter().filter(move |row| {
            if row.point.ends_with('.') { point.0.starts_with(row.point) } else { point.0 == row.point }
        })
    }

    /// The seconds of one key, printed as build 139 prints them (`{:.6}`, session/measure.rs:61).
    fn seconds(sums: &HashMap<ClockKey, Duration>, key: ClockKey) -> f64 {
        sums.get(&key).copied().unwrap_or_default().as_secs_f64()
    }
}

impl Instruments for RunClocks {
    type Start = Unmeasured;
    fn enter(&self, point: PointName) -> Self::Start {
        let began = self.origin.elapsed();
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        open.entry(std::thread::current().id()).or_default().push(OpenPoint { point, began });
        Unmeasured
    }
    fn leave(&self, _start: Self::Start, _rows_in: RowsIn, _rows_out: RowsOut) {
        let now = self.origin.elapsed();
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        let stack = open.entry(std::thread::current().id()).or_default();
        let Some(left) = stack.pop() else { return };
        let spent = now.saturating_sub(left.began);
        let owner = stack.iter().any(|outer| OWNER_POINTS.contains(&outer.point.0));
        let mut sums = self.sums.lock().unwrap_or_else(PoisonError::into_inner);
        for row in Self::rows(left.point) {
            let nested = stack.iter().any(|outer| Self::rows(outer.point).any(|r| r.keys == row.keys));
            if nested || (row.counted == Counted::OffOwner && owner) {
                continue;
            }
            for key in row.keys {
                *sums.entry(*key).or_default() += spent;
            }
        }
        let mut points = self.points.lock().unwrap_or_else(PoisonError::into_inner);
        let entry = points.entry(left.point.0).or_default();
        entry.0 += 1;
        entry.1 += spent;
    }
    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

impl InstrumentsPort for RunClocks {
    fn lines(&self) -> MeterLines {
        let points = self.points.lock().unwrap_or_else(PoisonError::into_inner);
        let mut rows: Vec<MeterLine> = points
            .iter()
            .map(|(point, (calls, cpu))| {
                let segment = point.split('.').next().unwrap_or_default();
                let library = if segment == "sdk" { "ryo".to_owned() } else { format!("ryo_{segment}") };
                let cpu_ns = cpu.as_nanos();
                MeterLine(format!("METER\t{point}\t{library}\trun_counters\tcalls={calls}\tcpu_ns={cpu_ns}").into())
            })
            .collect();
        rows.sort_by(|a, b| a.0.cmp(&b.0));
        MeterLines(rows)
    }
}

impl RunClocksPort for RunClocks {
    fn clocks(&self) -> ClocksLine {
        let sums = self.sums.lock().unwrap_or_else(PoisonError::into_inner);
        let s = |key| Self::seconds(&sums, key);
        let parts = [
            ClockKey::Prep,
            ClockKey::ReadParse,
            ClockKey::First,
            ClockKey::Second,
            ClockKey::Project,
            ClockKey::Assembly,
        ];
        let admission = s(ClockKey::WorkerCpu) - parts.iter().map(|key| s(*key)).sum::<f64>();
        ClocksLine(
            format!(
                concat!(
                    "CHECK_SESSION clocks prep={:.6} read_parse={:.6} first={:.6} second={:.6} project={:.6}",
                    " assembly={:.6} admission={:.6} bound_proofs={:.6} worker_cpu={:.6}",
                ),
                s(ClockKey::Prep),
                s(ClockKey::ReadParse),
                s(ClockKey::First),
                s(ClockKey::Second),
                s(ClockKey::Project),
                s(ClockKey::Assembly),
                admission,
                s(ClockKey::BoundProofs),
                s(ClockKey::WorkerCpu),
            )
            .into(),
        )
    }
}

/// Finding 1 and ledger L3 (the four derivations): a job on a thread with an open `scheduler.spread` is the owner's and
/// adds nothing to `worker_cpu`; a job on another thread adds its CPU; `admission` is `worker_cpu` less the six parts
/// (mirrors `m.worker_cpu - m.parts.iter().sum::<f64>(),` @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/measure.rs:67).
fn owner_and_workers() -> ClocksLine {
    let clocks = RunClocks::new();
    let spread = clocks.enter(PointName("scheduler.spread"));
    let on_owner = clocks.enter(PointName("scheduler.job"));
    clocks.leave(on_owner, RowsIn(1), RowsOut(1));
    let worker = clocks.clone();
    let joined = std::thread::spawn(move || {
        let job = worker.enter(PointName("scheduler.job"));
        let checks = worker.enter(PointName("execute.scan.checks"));
        worker.leave(checks, RowsIn(1), RowsOut(1));
        worker.leave(job, RowsIn(1), RowsOut(1));
    })
    .join();
    clocks.leave(spread, RowsIn(2), RowsOut(2));
    if joined.is_err() {
        return ClocksLine("".into());
    }
    clocks.clocks()
}

/// Finding 2: an edge keeps a clone of the adapter, hands the other to every service as `I: Instruments`, and after the
/// run prints the METER rows and, for the two adapters that hold the run counters, the clock line (mirrors
/// `eprintln!(` @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/measure.rs:60, the live line).
fn printed_after_run<P: RunClocksPort>(adapter: P) -> (MeterLines, ClocksLine) {
    let kept = adapter.clone();
    service(adapter);
    (kept.lines(), kept.clocks())
}

/// A measured service as every engine crate writes it: the adapter through `new`, a point around its work, a clone
/// moved to a worker (mirrors `pub fn leave(start: ThreadTime, kind: &str, rows: usize, ran: bool) {` @2a207464c:crates/ryo/crates/values/src/profile.rs:113).
fn service<I: Instruments>(instruments: I) {
    let start = instruments.enter(PointName("execute.scan"));
    let worker = instruments.clone();
    let joined = std::thread::spawn(move || {
        let job = worker.enter(PointName("scheduler.job"));
        worker.leave(job, RowsIn(1), RowsOut(1));
    })
    .join();
    instruments.leave(start, RowsIn(1), RowsOut(u64::from(joined.is_ok())));
}

/// Findings 2, 4, 6 and 7, ledger L48 and PM ruling R2: the composition the profiler package's two binaries make, one
/// arm per `--tool`; the trace file and perf's control FIFO are handed in, the run counters and `on` answer a clock
/// line, and the allocator tools take nothing (their binary's global allocator is `dhat::Alloc`) (mirrors
/// `let (layer, guard) = tracing_chrome::ChromeLayerBuilder::new().file(file).build();` @2a207464c:crates/ryo/cli/src/timings.rs:115).
fn compose(tool: &str, trace: TraceFile, control: PerfControl) -> (MeterLines, ClocksLine) {
    let lines_only = |lines: MeterLines| (lines, ClocksLine("".into()));
    match tool {
        "clock" => lines_only(measured(factory::clock())),
        "counts" => lines_only(measured(factory::counts())),
        "trace" => lines_only(measured(factory::trace(trace))),
        "instructions" => lines_only(measured(factory::instructions())),
        "samples" => lines_only(measured(factory::samples(control))),
        "hardware" => lines_only(measured(factory::hardware())),
        "allocations" => lines_only(measured(factory::allocations())),
        "heap" => lines_only(measured(factory::heap_snapshot())),
        "run_counters" => printed_after_run(factory::run_counters()),
        _ => printed_after_run(factory::on(trace)),
    }
}

/// A single-tool adapter's run: the service measured, then its METER rows.
fn measured<P: InstrumentsPort>(adapter: P) -> MeterLines {
    let kept = adapter.clone();
    service(adapter);
    kept.lines()
}

/// Finding 4: one process-wide depth count behind an `Arc`, shared by every clone and thread, switches perf (or
/// Callgrind) only on the first open point and after the last close, so nested points and other threads' leaves never
/// switch it off under a point still open (mirrors
/// `let start = (std::thread::current().id() != owner).then(super::thread_cpu);` @2a207464c:crates/ryo/crates/executor/src/check_session/jobs.rs:13).
#[derive(Clone, Debug, Default)]
struct DepthSwitch {
    /// Open points in the whole process.
    depth: Arc<AtomicUsize>,
    /// The commands written to the control FIFO, in order (the tool writes `enable\n` and `disable\n`).
    written: Arc<Mutex<Vec<&'static str>>>,
}

impl Instruments for DepthSwitch {
    type Start = Unmeasured;
    fn enter(&self, _point: PointName) -> Self::Start {
        if self.depth.fetch_add(1, Ordering::SeqCst) == 0 {
            self.written.lock().unwrap_or_else(PoisonError::into_inner).push("enable");
        }
        Unmeasured
    }
    fn leave(&self, _start: Self::Start, _rows_in: RowsIn, _rows_out: RowsOut) {
        if self.depth.fetch_sub(1, Ordering::SeqCst) == 1 {
            self.written.lock().unwrap_or_else(PoisonError::into_inner).push("disable");
        }
    }
    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

impl InstrumentsPort for DepthSwitch {
    fn lines(&self) -> MeterLines {
        let written = self.written.lock().unwrap_or_else(PoisonError::into_inner);
        MeterLines(vec![MeterLine(
            format!("METER\tprofile.probe\tryo_profile\tsamples\tcalls={}", written.len() / 2).into(),
        )])
    }
}

/// Finding 4: two nested points on one thread and one on a worker switch the observer once on and once off.
fn nested_switch() -> usize {
    let switch = DepthSwitch::default();
    let outer = switch.enter(PointName("execute.scan"));
    let inner = switch.enter(PointName("execute.scan.read_parse"));
    let worker = switch.clone();
    let joined = std::thread::spawn(move || {
        let job = worker.enter(PointName("scheduler.job"));
        worker.leave(job, RowsIn(0), RowsOut(0));
    })
    .join();
    switch.leave(inner, RowsIn(0), RowsOut(0));
    switch.leave(outer, RowsIn(0), RowsOut(0));
    let written = switch.written.lock().unwrap_or_else(PoisonError::into_inner).len();
    written + usize::from(joined.is_ok())
}

/// Note 14: the fake records through a private shared cell, so a clone on another thread records into the same rows,
/// and it stands in for `on` where an edge prints the clock line
/// (mirrors `pub fn enter(node: usize, input: usize) -> Option<ThreadTime> {` @2a207464c:crates/ryo/crates/values/src/profile.rs:83).
fn fake_on_two_threads() -> MeterLines {
    let fake = InstrumentsFake::default();
    service(fake.clone());
    let (_, clocks) = printed_after_run(fake.clone());
    let mut rows = fake.lines();
    rows.0.push(MeterLine(clocks.0));
    rows
}

/// The edge's paths: build 139's Chrome trace file and a collector's FIFO (mirrors
/// `let file = std::env::temp_dir().join(format!("ryo-trace-{}.json", std::process::id()));` @2a207464c:crates/ryo/cli/src/timings.rs:132).
fn edge_paths() -> (TraceFile, PerfControl) {
    let trace = TraceFile(std::env::temp_dir().join(format!("ryo-trace-{}.json", std::process::id())));
    (trace, PerfControl(PathBuf::from("perf-control.fifo")))
}

/// Every probe, so none is dead.
pub fn probes() -> usize {
    let (trace, control) = edge_paths();
    let (rows, clocks) = compose("on", trace, control);
    rows.0.len() + clocks.0.len() + owner_and_workers().0.len() + nested_switch() + fake_on_two_threads().0.len()
}
