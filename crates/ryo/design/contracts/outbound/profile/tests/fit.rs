// Compile probes of outbound/profile: its listed ports and factories used the way an edge and the moved tools use them.
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::ThreadId;
use std::time::{Duration, Instant};

use instrumentation::{Instruments, OutcomeName, PointName, MeasurementCount, Unmeasured};
use ryo_profile::outbound::instruments::factory;
use ryo_profile::outbound::instruments::interface::{InstrumentsPort, RunClocksPort};
use ryo_profile::outbound::instruments::types::{InstructionControl, ClocksLine, MeterLine, MeterLines, PerfControl, TraceFile};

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
    /// Only a callback running off its own batch caller (jobs.rs:11-15).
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
    // check_session.rs:897-914, :950-991 (screens merged, bind and merged plan, once per compatible load and language during share)
    KeyRow { point: "execute.scan.bind", keys: &[ClockKey::Prep], counted: Counted::EveryThread },
    // check_session.rs:1019-1064 (a file's demand)
    KeyRow { point: "execute.scan.demand", keys: &[ClockKey::Prep], counted: Counted::EveryThread },
    // replay/batch.rs:221-235 (`prepare_rules`, `prepared_rule`)
    KeyRow { point: "lint.lint.load", keys: &[ClockKey::Prep], counted: Counted::EveryThread },
    // check_session.rs:998-1008, before the early continue.
    KeyRow { point: "lint.lint.versions", keys: &[ClockKey::ReadParse], counted: Counted::EveryThread },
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
    // One outer evaluation posting covers all rule, layout and next-file subwindows.
    KeyRow { point: "execute.scan.evaluation", keys: &[ClockKey::Second], counted: Counted::EveryThread },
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
    KeyRow { point: "scheduler.off_owner_job", keys: &[ClockKey::WorkerCpu], counted: Counted::OffOwner },
];

/// One open point on a thread's stack: its name and the thread's clock at its enter.
#[derive(Clone, Copy, Debug)]
struct OpenPoint {
    /// The point entered.
    point: PointName,
    /// The thread's clock at the enter: a `Duration`, never the `!Send` `cpu_time::ThreadTime` (finding 18).
    began: Duration,
    /// Whether this phase reached its original posting before the matching leave.
    charged: bool,
}

/// A run-counters adapter written as the tool module must write it: per-thread stacks and the key sums behind
/// `Arc`s, so every clone shares them and the adapter is `Clone + Send + Sync + 'static` in safe Rust (findings 1 and 18; mirrors
/// `let start = (std::thread::current().id() != owner).then(super::thread_cpu);` @2a207464c:crates/ryo/crates/executor/src/check_session/jobs.rs:13).
#[derive(Clone, Debug)]
struct RunClocks {
    /// Each thread's open points, innermost last: one lock shared by every worker on each enter and leave.
    open: Arc<Mutex<HashMap<ThreadId, Vec<OpenPoint>>>>,
    /// Off-owner render deltas for the single delivery active in this session until it joins (entry.rs:742-755).
    delivery_workers: Arc<Mutex<Duration>>,
    /// Each key's summed CPU.
    sums: Arc<Mutex<HashMap<ClockKey, Duration>>>,
    /// Each point's calls and summed CPU, for the METER rows.
    points: Arc<Mutex<HashMap<&'static str, (u64, Duration)>>>,
    /// Last completed epoch's cumulative proof total for this session (entry.rs:336).
    published_proofs: Arc<Mutex<Duration>>,
    /// The start of the probe's stand-in clock (the tool reads `cpu_time::ThreadTime`, not a stub dependency).
    origin: Instant,
}

impl RunClocks {
    /// A fresh adapter for one live session.
    fn new() -> Self {
        Self { delivery_workers: Arc::default(), open: Arc::default(), sums: Arc::default(), points: Arc::default(), published_proofs: Arc::default(), origin: Instant::now() }
    }

    /// Publish this session's cumulative total by replacement at epoch completion (entry.rs:334-336).
    fn publish_epoch(&self) {
        let sums = self.sums.lock().unwrap_or_else(PoisonError::into_inner);
        let value = sums.get(&ClockKey::BoundProofs).copied().unwrap_or_default();
        *self.published_proofs.lock().unwrap_or_else(PoisonError::into_inner) = value;
    }

    /// The table rows a point matches.
    fn rows(point: PointName) -> impl Iterator<Item = &'static KeyRow> {
        TABLE.iter().filter(move |row| {
            if row.point.ends_with('.') { <&'static str>::from(point).starts_with(row.point) } else { <&'static str>::from(point) == row.point }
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
        open.entry(std::thread::current().id()).or_default().push(OpenPoint { point, began, charged: false });
        Unmeasured
    }
    fn leave(&self, _start: Self::Start, _: &[MeasurementCount]) {
        let now = self.origin.elapsed();
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        let stack = open.entry(std::thread::current().id()).or_default();
        let Some(left) = stack.pop() else { return };
        let spent = now.saturating_sub(left.began);
        let name = <&'static str>::from(left.point);
        let callback = stack.iter().rev().map(|frame| <&'static str>::from(frame.point))
            .find(|p| matches!(*p, "scheduler.job" | "scheduler.off_owner_job"));
        let off_owner = name == "scheduler.off_owner_job" || callback == Some("scheduler.off_owner_job");
        let mut sums = self.sums.lock().unwrap_or_else(PoisonError::into_inner);
        for row in Self::rows(left.point) {
            let nested = stack.iter().any(|outer| Self::rows(outer.point).any(|r| r.keys == row.keys));
            let needs_charge = matches!(name, "lint.lint.register" | "execute.scan.fill"
                | "execute.scan.evaluation" | "lint.lint.decode");
            if needs_charge && !left.charged || nested || row.counted == Counted::OffOwner && !off_owner {
                continue;
            }
            if name == "lint.lint.decode_chunk" {
                *self.delivery_workers.lock().unwrap_or_else(PoisonError::into_inner) += spent;
                continue;
            }
            for key in row.keys {
                *sums.entry(*key).or_default() += spent;
            }
        }
        if name == "lint.lint.decode" {
            *self.delivery_workers.lock().unwrap_or_else(PoisonError::into_inner) = Duration::ZERO;
        }
        let mut points = self.points.lock().unwrap_or_else(PoisonError::into_inner);
        let entry = points.entry(name).or_default();
        entry.0 += 1;
        entry.1 += spent;
    }
    fn outcome(&self, point: PointName, outcome: OutcomeName) {
        const EPOCH_COMPLETE: OutcomeName = instrumentation::outcome_literal(b"epoch_complete");
        if <&'static str>::from(point) == "lint.lint" && outcome == EPOCH_COMPLETE {
            self.publish_epoch();
            return;
        }
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        if <&'static str>::from(outcome) == "charged" {
            if <&'static str>::from(point) == "lint.lint.decode_chunk" {
                let mut sums = self.sums.lock().unwrap_or_else(PoisonError::into_inner);
                let mut worker = self.delivery_workers.lock().unwrap_or_else(PoisonError::into_inner);
                *sums.entry(ClockKey::Assembly).or_default() += std::mem::take(&mut *worker);
                return;
            }
            if let Some(frame) = open.get_mut(&std::thread::current().id()).and_then(|stack| stack.last_mut()) {
                frame.charged = frame.point == point;
            }
        }
    }
}

impl InstrumentsPort for RunClocks {
    fn finish(&self) {}
    fn lines(&self) -> MeterLines {
        let points = self.points.lock().unwrap_or_else(PoisonError::into_inner);
        let mut rows: Vec<MeterLine> = points
            .iter()
            .map(|(point, (calls, cpu))| {
                let segment = point.split('.').next().unwrap_or_default();
                let library = if segment == "sdk" { "ryo".to_owned() } else { format!("ryo_{segment}") };
                let cpu_ns = cpu.as_nanos();
                MeterLine::from(format!("METER\t{point}\t{library}\trun_counters\tcalls={calls}\tcpu_ns={cpu_ns}"))
            })
            .collect();
        rows.sort_by(|a, b| a.as_ref().cmp(b.as_ref()));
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
        ClocksLine::from(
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
                self.published_proofs.lock().unwrap_or_else(PoisonError::into_inner).as_secs_f64(),
                s(ClockKey::WorkerCpu),
            ),
        )
    }
}

/// Exercises batch-labelled callbacks, terminal registration and a grouped read across shared worker clones
/// (jobs.rs:11-15, batch.rs:365, check_session.rs:998-1008); returns a typed snapshot.
fn owner_and_workers() -> ClocksLine {
    let clocks = RunClocks::new();
    let spread = clocks.enter(PointName::from("scheduler.spread"));
    let on_owner = clocks.enter(PointName::from("scheduler.job"));
    clocks.leave(on_owner, &row_counts(1.into(), 1.into()));
    let worker = clocks.clone();
    let joined = std::thread::spawn(move || {
        let job = worker.enter(PointName::from("scheduler.job"));
        let marker = worker.enter(PointName::from("scheduler.off_owner_job"));
        let versions = worker.enter(PointName::from("lint.lint.versions"));
        worker.leave(versions, &row_counts(1.into(), 1.into()));
        let register = worker.enter(PointName::from("lint.lint.register"));
        worker.outcome(PointName::from("lint.lint.register"), OutcomeName::from("charged"));
        worker.leave(register, &row_counts(1.into(), 1.into()));
        let delivery = worker.enter(PointName::from("lint.lint.decode"));
        worker.outcome(PointName::from("lint.lint.decode"), OutcomeName::from("charged"));
        worker.leave(delivery, &row_counts(1.into(), 1.into()));
        let checks = worker.enter(PointName::from("execute.scan.checks"));
        worker.leave(checks, &row_counts(1.into(), 1.into()));
        worker.leave(marker, &[]);
        worker.leave(job, &row_counts(1.into(), 1.into()));
    })
    .join();
    clocks.leave(spread, &row_counts(2.into(), 2.into()));
    if joined.is_err() {
        return ClocksLine::from(String::new());
    }
    clocks.outcome(PointName::from("lint.lint"), OutcomeName::from("epoch_complete"));
    clocks.clocks()
}

/// Finding 2: an edge keeps a clone of the adapter, hands the other to every service as `I: Instruments`, and after the
/// run prints the METER rows and, for the two adapters that hold the run counters, the clock line (mirrors
/// `eprintln!(` @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/measure.rs:60, the live line).
fn printed_after_run<P: RunClocksPort>(adapter: P) -> (MeterLines, ClocksLine) {
    let kept = adapter.clone();
    service(adapter);
    let records = (kept.lines(), kept.clocks());
    kept.finish();
    records
}

/// A measured service as every engine crate writes it: the adapter through `new`, a point around its work, a clone
/// moved to a worker (mirrors `pub fn leave(start: ThreadTime, kind: &str, rows: usize, ran: bool) {` @2a207464c:crates/ryo/crates/values/src/profile.rs:113).
fn service<I: Instruments>(instruments: I) {
    const WALK: PointName = instrumentation::point_literal(b"language.walk");
    let start = instruments.enter(WALK);
    let worker = instruments.clone();
    let joined = std::thread::spawn(move || {
        let job = worker.enter(PointName::from("scheduler.job"));
        worker.leave(job, &row_counts(1.into(), 1.into()));
    })
    .join();
    instruments.leave(start, &row_counts(1.into(), u64::from(joined.is_ok()).into()));
}

/// Findings 2, 4, 6 and 7, ledger L48 and PM ruling R2: the composition the profiler package's two binaries make, one
/// arm per `--tool`; the trace file and perf's control FIFO are handed in, the run counters and `on` answer a clock
/// line, and the allocator tools take nothing (their binary's global allocator is `dhat::Alloc`) (mirrors
/// `let (layer, guard) = tracing_chrome::ChromeLayerBuilder::new().file(file).build();` @2a207464c:crates/ryo/cli/src/timings.rs:115).
fn compose(tool: &str, trace: TraceFile, control: PerfControl) -> (MeterLines, ClocksLine) {
    let lines_only = |lines: MeterLines| (lines, ClocksLine::from(String::new()));
    match tool {
        "clock" => lines_only(measured(factory::clock())),
        "counts" => lines_only(measured(factory::counts())),
        "trace" => lines_only(measured(factory::trace(trace))),
        "instructions" => lines_only(measured(factory::instructions(InstructionControl::new()))),
        "samples" => lines_only(measured(factory::samples(control))),
        "hardware" => lines_only(measured(factory::hardware())),
        "allocations" => lines_only(measured(factory::allocations())),
        "heap" => lines_only(measured(factory::heap_snapshot())),
        "run_counters" => printed_after_run(factory::run_counters()),
        _ => printed_after_run(factory::on(trace)),
    }
}

/// Consume one factory product through its generic port and finish before return (timings.rs:113-124).
fn measured<P: InstrumentsPort>(adapter: P) -> MeterLines {
    let kept = adapter.clone();
    service(adapter);
    let rows = kept.lines();
    kept.finish();
    rows
}

/// Perf control transition model (M2.84); depth and command order share the same mutex.
#[derive(Clone, Debug, Default)]
struct DepthSwitch {
    /// Open windows and their command stream belong to one observer session.
    session: Arc<Mutex<(usize, Vec<&'static str>)>>,
}

impl DepthSwitch {
    /// Model the serialized enable command on first entry.
    fn enter(&self) {
        let mut session = self.session.lock().unwrap_or_else(PoisonError::into_inner);
        if session.0 == 0 {
            session.1.push("enable");
        }
        session.0 += 1;
    }
    /// Model the serialized disable command on last leave.
    fn leave(&self) {
        let mut session = self.session.lock().unwrap_or_else(PoisonError::into_inner);
        session.0 -= 1;
        if session.0 == 0 {
            session.1.push("disable");
        }
    }
}

/// Exercise nested and adjacent cross-thread windows and check the sequence in the model (M2.84).
fn nested_switch() -> usize {
    let session = DepthSwitch::default();
    session.enter();
    std::thread::scope(|scope| {
        scope.spawn(|| { session.enter(); session.leave(); });
    });
    session.leave();
    std::thread::scope(|scope| {
        scope.spawn(|| { session.enter(); session.leave(); });
    });
    let guard = session.session.lock().unwrap_or_else(PoisonError::into_inner);
    assert_eq!(guard.1, ["enable", "disable", "enable", "disable"]);
    guard.1.len()
}


/// Finish two independent writers after a reused worker joins, even with owner clones alive (timings.rs:113-124).
fn finish_writers(a: TraceFile, b: TraceFile) {
    let first = factory::trace(a);
    let second = factory::trace(b);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            let left = first.enter(PointName::from("execute.scan"));
            first.leave(left, &row_counts(1.into(), 2.into()));
            let right = second.enter(PointName::from("lint.lint.decode"));
            second.leave(right, &row_counts(3.into(), 4.into()));
        });
    });
    let kept = first.clone();
    first.finish();
    kept.finish();
    second.finish();
}

/// Both independent samples adapters receive handles to the same FIFO session (M2.84).
fn shared_control(control: PerfControl) {
    let first = factory::samples(control.clone());
    let second = factory::samples(control);
    let a = first.enter(PointName::from("execute.scan"));
    service(second);
    first.leave(a, &[]);
}
/// The edge's paths: build 139's Chrome trace file and a collector's FIFO (mirrors
/// `let file = std::env::temp_dir().join(format!("ryo-trace-{}.json", std::process::id()));` @2a207464c:crates/ryo/cli/src/timings.rs:132).
fn edge_paths() -> (TraceFile, PerfControl) {
    let trace = TraceFile(std::env::temp_dir().join(format!("ryo-trace-{}.json", std::process::id())));
    (trace, PerfControl::new(PathBuf::from("perf-control.fifo")))
}

/// Manual Debug formats the instance identity even when the writer itself lacks Debug (timings.rs:113-124).
fn debug_writer() -> String {
    /// Instance state shared by clones across workers.
    #[derive(Clone)]
    struct Writer(Arc<Mutex<Output>>);
    /// A writer backend without Debug.
    struct Output(Vec<u8>);
    impl std::fmt::Debug for Writer {
        fn fmt(&self, fmt: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            fmt.debug_struct("Writer").finish_non_exhaustive()
        }
    }
    use std::io::Write;
    let writer = Writer(Arc::new(Mutex::new(Output(Vec::new()))));
    let owner = writer.clone();
    std::thread::scope(|scope| {
        scope.spawn(|| {
            let mut guard = owner.0.lock().unwrap_or_else(PoisonError::into_inner);
            assert!(guard.0.write_all(b"[]").is_ok());
        });
    });
    format!("{writer:?}")
}

/// Distinct synthetic producer prefixes survive point conversion and aggregation (values/src/profile.rs:113).
fn library_rows() -> MeterLines {
    let kit = RunClocks::new();
    for name in ["alpha.walk.syntax", "beta.walk.syntax"] {
        let point = kit.enter(PointName::from(name));
        kit.leave(point, &row_counts(1.into(), 1.into()));
    }
    let lines = kit.lines();
    assert!(lines.0.iter().any(|row| row.as_ref().contains("\tryo_alpha\t")));
    assert!(lines.0.iter().any(|row| row.as_ref().contains("\tryo_beta\t")));
    lines
}

/// Two independent session accumulators publish cumulative proofs without adding a previous epoch twice (entry.rs:336).
fn session_epochs() -> (ClocksLine, ClocksLine) {
    let first = RunClocks::new();
    let second = RunClocks::new();
    for (kit, millis) in [(&first, 4), (&second, 7), (&first, 6)] {
        kit.sums.lock().unwrap_or_else(PoisonError::into_inner)
            .insert(ClockKey::BoundProofs, Duration::from_millis(millis));
        let published = kit.clocks();
        kit.outcome(PointName::from("lint.lint.register"), OutcomeName::from("epoch_complete"));
        kit.outcome(PointName::from("lint.lint"), OutcomeName::from("charged"));
        assert_eq!(kit.clocks(), published);
        kit.clone().outcome(PointName::from("lint.lint"), OutcomeName::from("epoch_complete"));
    }
    let a = first.clocks();
    let b = second.clocks();
    assert!(a.as_ref().contains("bound_proofs=0.006000"));
    assert!(b.as_ref().contains("bound_proofs=0.007000"));
    (a, b)
}

/// Finding 20: track exact maximum independently from log2 quantiles (new P9 tool; timings.rs:113-124 is wall evidence).
fn latency_samples(samples: &[u64]) -> Vec<u64> {
    if samples.is_empty() {
        return Vec::new();
    }
    let mut histogram = std::collections::BTreeMap::new();
    let mut maximum = 0;
    for &value in samples {
        maximum = maximum.max(value);
        let edge = value.checked_ilog2().map_or(0, |exponent| 1u64 << exponent);
        *histogram.entry(edge).or_insert(0usize) += 1;
    }
    let mut answer = Vec::new();
    for percent in [50, 90, 99] {
        let rank = (samples.len() * percent).div_ceil(100);
        let mut seen = 0;
        for (&edge, &count) in &histogram {
            seen += count;
            if seen >= rank {
                answer.push(edge);
                break;
            }
        }
    }
    answer.push(maximum);
    answer
}

/// Finding 25: derive each worker's Callgrind switches from its own stack, including nested local points
/// (jobs.rs:11-15 identifies the thread executing each callback; actual Ir is checked by tests.tsv).
fn thread_switches() {
    let depths = Mutex::new(HashMap::<ThreadId, usize>::new());
    let both_open = std::sync::Barrier::new(2);
    std::thread::scope(|scope| {
        for _ in 0..2 {
            scope.spawn(|| {
                let id = std::thread::current().id();
                let step = |enter: bool| {
                    let mut depths = depths.lock().unwrap_or_else(PoisonError::into_inner);
                    let current = depths.entry(id).or_default();
                    if enter {
                        *current += 1;
                        *current == 1
                    } else {
                        *current -= 1;
                        *current == 0
                    }
                };
                assert!(step(true));
                both_open.wait();
                assert!(!step(true));
                assert!(!step(false));
                assert!(step(false));
            });
        }
    });
}

/// Two separately built kits nest on one thread using the child's sole control (Callgrind; jobs.rs:13).
fn instruction_windows() {
    let control = InstructionControl::new();
    let outer = factory::instructions(control.clone());
    let inner = factory::instructions(control);
    let point = PointName::from("probe.nested");
    let a = outer.enter(point);
    let b = inner.enter(point);
    inner.leave(b, &row_counts(1.into(), 1.into()));
    outer.leave(a, &row_counts(1.into(), 1.into()));
    inner.finish();
    outer.finish();
}

/// Refused fill, layout and delivery still emit METER while their unposted phase deltas disappear.
fn refused_windows() {
    let kit = RunClocks::new();
    let baseline = kit.clocks();
    for name in ["execute.scan.fill", "execute.scan.evaluation", "lint.lint.decode"] {
        let start = kit.enter(PointName::from(name));
        if name == "execute.scan.evaluation" {
            let layout = kit.enter(PointName::from("execute.scan.project_tables"));
            kit.leave(layout, &row_counts(1.into(), 0.into()));
        }
        if name == "lint.lint.decode" {
            std::thread::scope(|scope| {
                scope.spawn(|| {
                    let off = kit.enter(PointName::from("scheduler.off_owner_job"));
                    let chunk = kit.enter(PointName::from("lint.lint.decode_chunk"));
                    kit.leave(chunk, &row_counts(1.into(), 0.into()));
                    kit.leave(off, &row_counts(1.into(), 0.into()));
                });
            });
        }
        kit.leave(start, &row_counts(1.into(), 0.into()));
        assert!(kit.lines().0.iter().any(|row| row.as_ref().contains(name)));
        let sums = kit.sums.lock().unwrap_or_else(PoisonError::into_inner);
        for phase in [ClockKey::Assembly, ClockKey::Second, ClockKey::ReadParse] {
            assert_eq!(RunClocks::seconds(&sums, phase), 0.0);
        }
    }
    assert!(baseline.as_ref().contains("assembly=0.000000"));
}

/// Exercise accepted/refused with zero output rows and independent per-point totals (entry.rs:319-336).
fn supplied_outcomes() {
    const ACCEPTED: OutcomeName = instrumentation::outcome_literal(b"accepted");
    const REFUSED: OutcomeName = instrumentation::outcome_literal(b"refused");
    let kit = factory::counts();
    for name in ["alpha.judge", "beta.lower"] {
        let point = PointName::from(name);
        for answer in [ACCEPTED, REFUSED, ACCEPTED] {
            let start = kit.enter(point);
            kit.outcome(point, answer);
            kit.leave(start, &row_counts(1.into(), 0.into()));
        }
        let records = kit.lines();
        let line = records.0.iter().find(|row| row.as_ref().split('\t').nth(1) == Some(name)).unwrap();
        for field in ["calls=3", "rows_in=3", "rows_out=0", "outcome.accepted=2", "outcome.refused=1"] {
            assert!(line.as_ref().split('\t').any(|value| value == field));
        }
    }
    let point = PointName::from("alpha.scan");
    let start = kit.enter(point);
    kit.leave(start, &[MeasurementCount {
        name: instrumentation::count_literal(b"files_scanned"), value: 4.into(),
    }]);
    let records = kit.lines();
    let scan = records.0.iter().find(|row| row.as_ref().split('\t').nth(1) == Some("alpha.scan")).unwrap();
    assert!(scan.as_ref().split('\t').any(|field| field == "files_scanned=4"));
    assert!(!scan.as_ref().split('\t').any(|field| field.starts_with("rows_")));
    kit.finish();
}

/// A joined delivery may post worker CPU separately from the owner assembly (entry.rs:755,818).
fn delivery_postings() {
    let kit = RunClocks::new();
    let owner = PointName::from("lint.lint.decode");
    let chunk = PointName::from("lint.lint.decode_chunk");
    for publish in [false, true] {
        let start = kit.enter(owner);
        // Supply a deterministic thread delta at the boundary immediately after join.
        *kit.delivery_workers.lock().unwrap_or_else(PoisonError::into_inner) = Duration::from_secs(2);
        if publish {
            kit.outcome(chunk, OutcomeName::from("charged"));
            let sums = kit.sums.lock().unwrap_or_else(PoisonError::into_inner);
            assert_eq!(RunClocks::seconds(&sums, ClockKey::Assembly), 2.0);
        }
        kit.leave(start, &row_counts(1.into(), 0.into()));
        assert!(kit.delivery_workers.lock().unwrap_or_else(PoisonError::into_inner).is_zero());
    }
    let sums = kit.sums.lock().unwrap_or_else(PoisonError::into_inner);
    assert_eq!(RunClocks::seconds(&sums, ClockKey::Assembly), 2.0);
}

/// Exercise the factory and session probes (timings.rs:113-136, session/entry.rs:313-336).
pub fn probes() -> usize {
    supplied_outcomes();
    delivery_postings();
    instruction_windows();
    refused_windows();
    thread_switches();
    assert_eq!(latency_samples(&[0, 8, 9]), [8, 8, 8, 9]);
    assert!(latency_samples(&[]).is_empty());
    let _records = (session_epochs(), library_rows(), debug_writer());
    let (trace, control) = edge_paths();
    shared_control(control.clone());
    finish_writers(trace.clone(), TraceFile(PathBuf::from("second.json")));
    let (rows, clocks) = compose("on", trace, control);
    rows.0.len() + clocks.as_ref().len() + owner_and_workers().as_ref().len() + nested_switch()
}

/// The two counters this Ryo operation reports.
fn row_counts(input: instrumentation::CountAmount, output: instrumentation::CountAmount) -> [MeasurementCount; 2] {
    use instrumentation::count_literal;
    [
        MeasurementCount { name: count_literal(b"rows_in"), value: input },
        MeasurementCount { name: count_literal(b"rows_out"), value: output },
    ]
}
