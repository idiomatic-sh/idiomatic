# outbound/profile: Technical Requirements

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.171.21 | the spec work for this crate (drafting, review, owner audit) | open |
| ryo-fmx3.1.13.23.4.175.17 | the fix turn after the deep review (profile review, ledger L48 and L77) | open |
| ryo-fmx3.1.13.23.5.28 | the crate's build and the profiler package's (brief.md) | open |

## 1. Purpose

`outbound/profile` (package `idiomatic-sh-ryo-profile`, library `ryo_profile`, published) holds every real measuring
tool, each as one adapter of the one trait `ryo_measure::Instruments`: a clock, allocation counts, row counts, trace
spans, Callgrind instructions, perf samples, heap snapshots, hardware counters and build 139's run clocks, plus a tenth
adapter, `InstrumentsOnAdapter`, which runs at once the five tools that need no outside observer and no counting
allocator. It is its own crate so that no default build links any real tool: the product, every gate image,
`Linter::new` and the `ryo` binary pass `InstrumentsOff` and never name this crate, and a caller who wants measuring
opts in by depending on it and passing one of its adapters. What is measured is decided only by the adapter an edge
passes to `new`.

These pages also describe the profiler package `idiomatic-sh-ryo-profiler` (section 4), the two binaries that pass
these adapters to the command line: it sits in the repository's tools, so installing `idiomatic-sh-ryo` builds and
installs `ryo` only and compiles no profiling tool crate.

## 2. Scope

| In | Out |
|---|---|
| one adapter per real tool, and `InstrumentsOnAdapter` for the five in-process tools | the `Instruments` trait, `InstrumentsOff`, `Unmeasured` (domain/measure) |
| each tool's measuring code, once, in `tools/<tool>/service.rs` | placing points in the engine (each engine crate) |
| the ports `InstrumentsPort` (METER rows) and `RunClocksPort` (the clock line) | Main’s benchmark Linux port runs jeprof, perf and c++filt; build 139’s separate benchmark/profile_tools runner uses heaptrack, perf and Cachegrind. The Callgrind client adapter belongs here. |
| summing build 139's clock keys from the owners' points (`InstrumentsRunCountersAdapter`, section 9) | the session's counter keys of `CHECK_SESSION live` (inbound/lint's session report) |
| direct tests of profile adapters | picking an adapter (edges: the profiler package, the `*_metered` images, an SDK user) |
| the profiler package `tools/profiler` (`ryo-profile`, `ryo-profile-alloc`), described here | the command line's `run` and `CommandLine` (edges/cli) |

## 3. Definitions

| Term | Meaning |
|---|---|
| tool | one way of measuring a point: clock, allocations, counts, trace, instructions, samples, heap snapshot, hardware, run counters. |
| adapter | a `pub(crate)` struct implementing `Instruments` and `InstrumentsPort`, built by one `factory::<dir>(..)`. |
| point | a named place in an engine crate where `enter` and `leave` are called (`PointName`); this crate has none. |
| METER row | one line of a tool's report, `METER\t<point>\t<crate>\t<tool>\t<key>=<value>..`, answered by `InstrumentsPort::lines`. |
| clock line | build 139's clock keys as one `CHECK_SESSION clocks` line, answered by `RunClocksPort::clocks`. |
| `Unmeasured` | ryo_measure's empty start value; every adapter here uses it, keeping its state inside itself. |
| run clocks | build 139's phase clock keys `prep read_parse first second project assembly admission bound_proofs` and the new key `worker_cpu`. |
| owner thread | the caller of this specific scheduler invocation (jobs.rs:11-15) |
| profiler package | `idiomatic-sh-ryo-profiler` in `tools/profiler`: the binaries `ryo-profile` and `ryo-profile-alloc` (section 4). |
| G5, G6 | gate checks: no tool symbol in `ryo`, `tm`, `vec`, `vec_ts`, `vec_rust` (G5); an install of idiomatic-sh-ryo compiles no profiling tool crate (G6). |
| build 139 | the perf branch tip, commit 2a207464c. |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| measure | cpu-time =1.0.0, serde_json =1.0.151, dhat =0.3.3 (build 139's lock); on Linux only libc =0.2.190, crabgrind =0.6.0, perf-event2 =0.7.4 (each in its tool module only) | the profiler package's two binaries, the `*_metered` images' mains, an SDK user through `Linter::instrumented` | point (in a measuring composition only) |

Measure is the sole Ryo dependency of this library's normal build; its one Ryo dev-dependency is measure's checks
crate, `idiomatic-sh-ryo-measure-test` (5.5). Its other tests implement mock traits locally. Each adapter test drives
its own implementation. The library exports production code only.

The profiler package, `tools/profiler` (owner D5; ledger L48, L77):

| Part | What it is |
|---|---|
| Place | `tools/profiler`, beside the harness's `tools/benchmark` (benchmarks/spec.md:26), a member of the tools' manifest `tools/Cargo.toml`, never of `crates/ryo`'s workspace; package `idiomatic-sh-ryo-profiler`, `publish = false`, no library, no feature |
| `ryo-profile` (`src/main.rs`) | the global allocator as `ryo` installs it (jemalloc; mimalloc on Windows); takes `--tool <name>` (and, with `samples`, `--perf-control <fifo>`) out of `std::env::args_os()`, hands the rest to `ryo_cli::resources::run(here, machine, CommandLine(rest), adapter)`, then writes `lines()` to stderr and, for `run_counters` and no `--tool`, `clocks()` |
| its tools | no `--tool`: `factory::on(trace_file)`; `clock`, `counts`, `trace`, `instructions`, `samples`, `hardware`, `run_counters`: that factory; `allocations` and `heap`: exit 2, naming `ryo-profile-alloc` |
| `ryo-profile-alloc` (`src/bin/ryo_profile_alloc/composition.rs`) | `#[global_allocator] static ALLOC: dhat::Alloc = dhat::Alloc;` (PM ruling R2); no `--tool` or `--tool allocations`: `factory::allocations()`; `--tool heap`: `factory::heap_snapshot()`; any other name: exit 2, naming `ryo-profile` |
| The trace file | build 139's: `std::env::temp_dir()` + `ryo-trace-<pid>.json`, said on stderr (2a207464c:crates/ryo/cli/src/timings.rs:130-136), handed in as a `TraceFile` |
| Integration test | tools/profiler/tests/profile.rs drives the two profiler binaries with local inputs and checks their output and exit status. |
| Imports | the command line library's listed `run` and `CommandLine` only, `ryo_profile`, `ryo_measure`, `ryo_language` (`RootPath`), `ryo_scheduler` (`WorkerCount`), dhat, jemalloc, mimalloc; never another edge's private item |
| What an install builds | `cargo install idiomatic-sh-ryo` builds and installs `ryo` only and compiles no profiling tool crate; `ryo-profile` is built from the repository's tools (G6) |

After the command completes its render and pager, write the METER and applicable clocks records to stderr, call
finish after all workers join, then return the command status. Preserve command stdout, stderr and status on a pager
launch failure, with zero calls to rows. Metered diagnostics follow command completion.

Benchmarks owns the system-allocator heap workers and the external process observer. The collector reads those
artifacts. The two tools/profiler binaries supply the in-process R2 diagnostics in the assembled tools workspace.

## 5. Contract

### 5.1 Use cases (what the crate offers)

```rust
// none: the crate offers no use case of its own; it implements ryo_measure::Instruments for an edge to pass
```

### 5.2 Ports (what the crate needs or implements)

```rust
/// An Instruments (ryo_measure's one trait) that also answers its METER rows; every adapter of this crate implements
/// it, so an edge can pass any of them as `I: Instruments` and print what it measured afterwards.
pub trait InstrumentsPort: ryo_measure::instruments::interface::Instruments {
    /// The METER rows this adapter measured so far, one per point entered and tool; called by the edge after the run.
    fn lines(&self) -> MeterLines;
    /// Finalize instance output after joins so the edge can safely exit; repeated calls are harmless.
    fn finish(&self);
}

/// An InstrumentsPort that also holds build 139's run counters: the run-counters adapter and InstrumentsOnAdapter.
pub trait RunClocksPort: InstrumentsPort {
    /// The one `CHECK_SESSION clocks` line of build 139's clock keys (section 9); called by the edge after the run.
    fn clocks(&self) -> ClocksLine;
}

/// All the METER rows an adapter answers, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MeterLines(pub Vec<MeterLine>);

/// One METER row, printed as it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MeterLine(String);

/// The run counters' `CHECK_SESSION clocks` line, printed as it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClocksLine(String);
```

Group by entered point, emitting library and tool. Resolve the static prefix using the crate map (sdk maps to ryo).
Language libraries supply their own prefix. The shared contract uses language.*. Count supplied outcomes verbatim
at their producing point.
Profile tests supply nested events, row counts and named outcomes directly to each adapter. For each entered point,
check the METER emitter, tool, call total and the fields that tool reports.

| Tool (`<tool>`) | Keys | Read from |
|---|---|---|
| `clock` | `calls cpu_ns self_cpu_ns wall_ns off_cpu_ns p50_ns p90_ns p99_ns max_ns` | At leave retain exact max_ns and log2 wall-ns bucket counts. For p50/p90/p99 return the lower edge of the first bucket reaching ceil(p*N); zero has its own bucket. Emit no row for an unentered point. self_cpu_ns excludes child CPU on this thread. |
| `allocations` | `calls allocs alloc_bytes` | dhat's process-wide `total_blocks`, `total_bytes` between enter and leave |
| `counts` | `calls rows_in rows_out`, one `outcome.<name>` per outcome | `leave` and `outcome` |
| `trace` | `calls` | the Chrome trace file holds the spans |
| `instructions` | `calls` (`collect=unsupported` off Linux) | Callgrind's output holds the instructions |
| `samples` | calls; control=unsupported on unavailable control | perf's output holds the samples |
| `heap` (the heap snapshot) | `calls live_bytes live_blocks peak_bytes peak_growth_bytes` | dhat's `curr_bytes`, `curr_blocks`, `max_bytes` |
| `hardware` | `calls cycles instructions cache_misses branch_misses`, each `unsupported` where refused | Per-thread PMU group. Reader computes IPC as instructions/cycles only for supported nonzero cycles, otherwise unsupported. |
| `run_counters` | `calls cpu_ns` | `cpu_time::ThreadTime` |

Count one store.pool.take per table batch including multi-column writes. Measure buffer-set construction separately
from per-file clear.

Every adapter keeps its state in fields that are `Arc`s shared by its clones: each thread's open points in one
`Arc<Mutex<HashMap<ThreadId, Vec<..>>>>` (one lock taken by every worker at each enter and leave), holding `Duration`s,
counts and point names, never a `!Send` reading (`cpu_time::ThreadTime`, an entered-span guard). No `static`, no
`thread_local!`.

### 5.3 Factories (how an edge builds it)

```rust
// ryo_profile::outbound::instruments::factory; each builds its pub(crate) adapter; every Start is Unmeasured

/// Thread CPU, wall, self CPU, off-CPU and a latency histogram per point; returns the clock adapter.
pub fn clock() -> impl InstrumentsPort;
/// dhat's allocated blocks and bytes per point; starts the process's one dhat profiler, so the binary's global
/// allocator is `dhat::Alloc` and it builds no other dhat adapter; returns the allocations adapter.
pub fn allocations() -> impl InstrumentsPort;
/// Calls, rows in, rows out and outcomes per point; returns the counts adapter.
pub fn counts() -> impl InstrumentsPort;
/// Record Chrome begin/end events through this instance’s writer; finish flushes the named file after joins.
pub fn trace(file: TraceFile) -> impl InstrumentsPort;
/// Toggle Callgrind at each thread’s outermost enter and final leave for per-worker instruction counts.
pub fn instructions(control: InstructionControl) -> impl InstrumentsPort;
/// Share the injected FIFO session across workers and independently constructed adapters for one observer.
pub fn samples(control: PerfControl) -> impl InstrumentsPort;
/// dhat's live and peak bytes per point (the same one-profiler rule as `allocations`); returns the heap snapshot
/// adapter.
pub fn heap_snapshot() -> impl InstrumentsPort;
/// Cycles, instructions and misses through perf_event_open, `unsupported` where the host refuses or off Linux; returns
/// the hardware adapter.
pub fn hardware() -> impl InstrumentsPort;
/// Build 139's run clocks: METER rows and the clock line (section 9); returns the run-counters adapter.
pub fn run_counters() -> impl RunClocksPort;
/// The five in-process tools at once (hardware, trace, counts, run counters, clock), their rows in tool order and the
/// run counters' clock line; returns InstrumentsOnAdapter.
pub fn on(file: TraceFile) -> impl RunClocksPort;

```

### 5.4 Key types

```rust
use std::sync::Mutex;

/// The file the trace tool writes its Chrome trace to; the edge names it (build 139's `ryo-trace-<pid>.json`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TraceFile(pub std::path::PathBuf);

/// Shares executing-thread Callgrind depths across independently built adapters.
#[derive(Clone, Debug)]
pub struct InstructionControl {
    /// Serializes depth transitions for the child process.
    depths: std::sync::Arc<Mutex<std::collections::HashMap<std::thread::ThreadId, usize>>>,
}
/// Construct the control once in the controlled child.
impl InstructionControl {
    /// Start with collection off on every thread.
    pub fn new() -> Self { Self { depths: Default::default() } }
}

/// Shared FIFO control session so every user of this observer serializes transitions.
#[derive(Clone, Debug)]
pub struct PerfControl {
    /// One FIFO session shared by all adapters using this observer, including its depth and write state.
    session: std::sync::Arc<Mutex<ControlSession>>,
}
/// Associate the collector’s observer with its shared control state.
impl PerfControl {
    /// Create the child’s single session for this FIFO; pass clones to its users.
    pub fn new(path: std::path::PathBuf) -> Self { Self { session: Mutex::new(ControlSession::new(path)).into() } }
}

// MeterLines, MeterLine, ClocksLine (5.2); the rest is ryo_measure's: Instruments, PointName, RowsIn, RowsOut,
// OutcomeName, Unmeasured
// 29 public lines in all: 0 USE CASES, 14 PORTS, 15 FACTORIES
```

Both text records own a private String. Each converts from and into String and implements AsRef<str>.

### 5.5 Contract checks

- `Instruments` (domain/measure) is implemented by the ten adapters of this crate, each behind a function of
  `ryo_profile::outbound::instruments::factory`. Dev-dependency `idiomatic-sh-ryo-measure-test`. Each adapter's test
  file makes one call, `ryo_measure_test::instruments_cases!(<make>)`:

| Adapter | `<make>` | File |
|---|---|---|
| `InstrumentsClockAdapter` | `factory::clock()` | `src/outbound/instruments/adapters/clock/adapter_test.rs` |
| `InstrumentsAllocationsAdapter` | `factory::allocations()` | `tests/allocations.rs` |
| `InstrumentsCountsAdapter` | `factory::counts()` | `src/outbound/instruments/adapters/counts/adapter_test.rs` |
| `InstrumentsTraceAdapter` | `factory::trace(` a `TraceFile` in a temporary directory `)` | `src/outbound/instruments/adapters/trace/adapter_test.rs` |
| `InstrumentsInstructionsAdapter` | `factory::instructions(` an `InstructionControl` `)` | `src/outbound/instruments/adapters/instructions/adapter_test.rs` |
| `InstrumentsSamplesAdapter` | `factory::samples(` a `PerfControl` over a temporary FIFO `)` | `src/outbound/instruments/adapters/samples/adapter_test.rs` |
| `InstrumentsHeapSnapshotAdapter` | `factory::heap_snapshot()` | `tests/heap_snapshot.rs` |
| `InstrumentsHardwareAdapter` | `factory::hardware()` | `src/outbound/instruments/adapters/hardware/adapter_test.rs` |
| `InstrumentsRunCountersAdapter` | `factory::run_counters()` | `src/outbound/instruments/adapters/run_counters/adapter_test.rs` |
| `InstrumentsOnAdapter` | `factory::on(` a `TraceFile` in a temporary directory `)` | `src/outbound/instruments/adapters/on/adapter_test.rs` |

  The two dhat adapters run the call in their own test process, as their other tests do. `InstrumentsPort` and
  `RunClocksPort` are this crate's own ports; their ten adapters are checked by the adapters' own tests, not a checks
  crate.

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-PROFILE-1 | Every adapter MUST be a whole `Instruments`: any of the nine, or `factory::on(..)`, can be passed wherever `InstrumentsOff` is. | the ten adapters' `ryo_measure_test::instruments_cases!` calls (tests.tsv), `run_counters_clones_share_rows` |
| REQ-PROFILE-2 | No default build MUST link it: the `ryo` binary, the `idiomatic-sh-ryo` package, the SDK, every engine crate and every gate image never name this crate; an install of idiomatic-sh-ryo compiles no profiling tool crate. | G5 `nm` lines; G6 (`cargo tree -p idiomatic-sh-ryo --edges normal` lists no `idiomatic-sh-ryo-profile`); Tastemaker `instruments-composed-at-edge` |
| REQ-PROFILE-3 | The crate MUST NOT have a tool feature or a runtime switch: its Cargo feature map is empty; it reads no tool list and no environment; the adapter passed is the choice. | B4 checks metadata and reviews src/ for tool-list, environment and mode dispatch |
| REQ-PROFILE-4 | State MUST be per thread, inside the adapter: every `Start` is `Unmeasured`; the state is `Arc` fields the adapter instance owns (section 5.2), never a `static` or `thread_local!`; no adapter type leaks into an engine signature. | listing check; Tastemaker `stateless-adapters`; the `instruments_cases!` checks over threaded points |
| REQ-PROFILE-5 | Build 139's clock keys MUST survive with their meaning: `InstrumentsRunCountersAdapter` sums thread CPU at the points of section 9's key table and answers `prep read_parse first second project assembly admission bound_proofs worker_cpu` in one `CHECK_SESSION clocks` line through `RunClocksPort::clocks`. | `run_counters_adapter_passes_instruments_cases`, `run_counters_sums_build_139_keys`, `spread_counts_only_the_cpu_of_jobs_off_the_calling_thread` |
| REQ-PROFILE-6 | `lines()` MUST hold METER rows only, each with section 5.2's tool name and keys, so `checks/profiling.py outputs` reads every tool. | each adapter's test (it parses every row) |
| REQ-PROFILE-7 | A tool that needs an outside observer or allocator MUST switch it without measuring less: instructions use per-thread depth and samples serialize transitions per FIFO session; allocations and heap read dhat in a binary whose allocator is `dhat::Alloc`. | `instructions_adapter_passes_instruments_cases`, `samples_adapter_passes_instruments_cases`, `tests/allocations.rs`, `tests/heap_snapshot.rs` |

## 7. Behaviour

```gherkin
Feature: measure a composition

  Scenario: the product measures nothing
    Given the product composition
    When it is built
    Then it passes InstrumentsOff to every service
    And no symbol of ryo_profile is in the binary
    And installing idiomatic-sh-ryo compiles no profiling tool crate

  Scenario: ryo-profile with no tool
    Given ryo-profile with no --tool argument
    When it composes the command line
    Then it passes factory::on(trace_file) to every service's new
    And lines() answers the five tools' rows in tool order
    And clocks() answers one CHECK_SESSION clocks line

  Scenario: a caller picks one tool
    Given ryo-profile --tool clock
    When it composes the command line
    Then it passes factory::clock()
    And only clock rows are written

  Scenario: allocation counts
    Given ryo-profile-alloc, whose global allocator is dhat::Alloc
    When it runs with no --tool
    Then it passes factory::allocations()
    And allocations rows count the blocks and bytes allocated inside each point

Feature: each adapter keeps the contract

  Scenario: balanced points
    Given any adapter of the crate
    When points are entered and left, nested and on several threads
    Then every enter is left
    And lines() parses as METER rows naming each point entered, with the tool's keys

  Scenario: a host that refuses hardware counters
    Given a host that refuses perf_event_open for cycles
    When the hardware adapter leaves a point
    Then it writes unsupported, never a number

  Scenario: an observer switched by depth
    Given the samples adapter over a control FIFO
    When two nested points are entered and a third on another thread, and all are left
    Then the FIFO receives one enable and one disable

  Scenario: the run clocks
    Given the run-counters adapter
    When the owners' points of the key table are entered and left
    Then the CHECK_SESSION clocks line holds build 139's clock keys and worker_cpu
    And worker_cpu counts only jobs off the owner thread
```

## 8. Performance

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| none (no perf-gains.tsv row); it costs the product nothing because no default composition links it | the whole crate | every `Start = Unmeasured`; default compositions pass `ryo_measure::InstrumentsOff` |

| Mechanism it must not change | Why |
|---|---|
| none of mechanisms.md belongs to it; M46's ledger columns come back as its METER rows | it measures; it is never on a default path |

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| G5: tool symbols in `tm`, `vec`, `vec_ts`, `vec_rust`, `ryo` | none | 0 |
| G6: profiling tool crates in an install of idiomatic-sh-ryo | none | `cargo tree -p idiomatic-sh-ryo --edges normal` lists no `idiomatic-sh-ryo-profile`; `nm` over `ryo` finds no adapter |
| G1, G3, bar cells, landing-gate lines | n/a: absent from every gate image | the `*_metered` images never stand for a bar cell |

Time identical balanced enter/outcome/leave loops at N=4096 and 4N, fixed worker, release build, median of three
paired samples. Record same-loop InstrumentsOff baseline at each size and both absolute ns/point costs. Fail if
growth-percent=100*((t4N/(4*N))/(tN/N)-1) exceeds 10 for any tool. Run allocations and heap separately as fresh
processes of the dedicated dhat allocator bench, with the baseline in the same allocator environment.

Two costs of measuring that a reading of these rows must keep in mind. In `InstrumentsOnAdapter` the outer tools'
bookkeeping falls inside the inner tools' windows only where it is entered inside them: the clock is entered last and
left first, so its window holds no other tool's work, while hardware, entered first, counts the other four tools'
bookkeeping. And `ryo-profile` monomorphises the engine once per adapter type its `--tool` arms name (eight), which
multiplies its compile time and size; the `ryo` binary is untouched.

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| `factory::clock()`, `counts()`, `hardware()`, `run_counters()` | nothing: each adapter holds only its own tool's per-thread state | `ryo-profile`'s `main` (the factory `--tool <name>` names), the `*_metered` images' mains, an SDK user before `Linter::instrumented(.., adapter, ..)` |
| `factory::trace(TraceFile)`, `factory::on(TraceFile)` | the trace file, named by the edge | `ryo-profile`'s `main` (no `--tool`, or `--tool trace`), the `*_metered` images, an SDK user |
| `factory::instructions(InstructionControl)` | shared per-thread depths | controlled child |
| `factory::samples(PerfControl)` | perf's control FIFO, made by the run's collector | `ryo-profile --tool samples --perf-control <fifo>` |
| `factory::allocations()`, `factory::heap_snapshot()` | nothing; each starts the process's one dhat profiler | `ryo-profile-alloc`'s `main` (one of the two per process) |

| Never builds or reaches for itself | Handed in instead |
|---|---|
| a store, a scheduler, another Ryo crate's service, any engine crate, the SDK | not used |
| a global switch, a static configuration, an environment variable, a tool list | the adapter an edge picks |
| a file path of its own (the trace file, perf's FIFO) | `TraceFile`, `PerfControl` from the edge |
| per-thread state in a `static` or `thread_local!` | `Arc` fields of each adapter instance |

| No flags: build 139 behaviour switch | Replaced by |
|---|---|
| `--timings tree\|chrome\|phases` (2a207464c:crates/ryo/cli/src/timings.rs:21-33, :102-126) | `ryo-profile --tool clock`, `--tool trace` (or no `--tool`), `--tool run_counters` |
| the `phase-diagnostic` cargo feature (cli/Cargo.toml:87-88; timings.rs:8-9) | `ryo-profile --tool run_counters` |
| the SDK's `bench-hooks` feature gating `print_measurement` (sdk/Cargo.toml:49-50) | the run-counters adapter's clock line in the measuring images; the counter keys are inbound/lint's session report |
| `VEC_STEP_TIME` (2a207464c:crates/ryo/crates/executor/src/finish.rs:33-39) | the clock adapter at `operators.kernel.<word>` (ledger L3) |

`InstrumentsHardwareAdapter` answers `unsupported` where the PMU refuses, decided by the host's answer, never by a flag.
The Linux-only calls (crabgrind, perf-event2) sit under `#[cfg(target_os = "linux")]` and answer `unsupported`
elsewhere; that target cfg is the only cfg besides `test`.

| Measuring point | Where | Rows in / out |
|---|---|---|
| none | a point inside a tool would measure the measuring | no |

The run counters' key table. Each key sums the thread CPU (`cpu_time::ThreadTime`, build 139's `thread_cpu`,
2a207464c:crates/ryo/crates/executor/src/bench_support.rs:3-6) between enter and leave of its points. An entry nested
in an open entry of the same phase counts once per thread. Each scheduler.job frame starts classified on-owner; an
immediately nested scheduler.off_owner_job marks that callback off its own caller. A nested callback starts a fresh
classification. Jobs are measured on their executing thread (jobs.rs:11-15). Paths are under
2a207464c:crates/ryo/crates/. The execute points that carry no
build 139 clock (`execute.scan.clear`, `execute.open.seeded`, `execute.open.tree`, `execute.share`, `execute.close`) add
to no key; each execute point's window is the one its line on application/execute/api.txt names.

| Key | Points | Threads | Build 139 |
|---|---|---|---|
| `prep` | `execute.open` (per worker: the host-table part), `execute.scan.bind` (once per compatible load and language during share, upgrades.md §4), `execute.scan.demand` (per file), `lint.lint.load` | every | `Clock.prepare`: executor/src/check_session.rs:957 (`open`), :897-914 and :950-991 (`scan.bind`), :1019-1064 (`scan.demand`); executor/src/check_session/replay/batch.rs:221-235 (`load`) |
| `read_parse` | `lint.lint.versions` (grouped lookup/read including early continue), `execute.scan.read_parse`, `execute.scan.fill`, `execute.scan.named` | every | `Clock.read_parse`: check_session.rs:998-1008, :1069-1147, :1202-1278, :1335-1359 |
| `first` | `execute.scan.contents`, `execute.scan.checks` | every | `Clock.screen`: check_session.rs:1148-1201 (first part), :1279-1314 (second part) |
| `bound_proofs` | `execute.scan.checks` (session cumulative, published on `lint.lint` outcome `epoch_complete`; also in `first`; its nested `execute.scan.publish`, :1302-1307, counts inside it, never again) | every | check_session.rs:1312-1314 |
| `second` | `execute.scan.evaluation` including rule, project-table and next-file subwindows, counted once on charged exit | every | `Clock.evaluate`: check_session.rs:1374-1611, of which :1392-1431 (`scan.project_tables`) and :1432 (`next_file`) |
| `project` | `cross_file.cross_file`; `lint.lint.register` only on terminal outcome `charged` before leave (early success and refusal are balanced but uncharged); `cross_file.spread.job` off this invocation’s caller | every; every; off-owner | `project + project_workers_cpu`: sdk/src/resources/linter/lint/session/entry.rs:363; executor/src/check_session/replay/batch.rs:675-776 and :885 (`finish_projects`), :313-365 (the closed route inside `register_query`, lint's code), :775 |
| `assembly` | `lint.lint.decode` around actual delivery only; and `lint.lint.decode_chunk` off-owner | every; off-owner | `assemble + delivery_workers_cpu`: entry.rs:363, :728-818, :755 |
| `worker_cpu` (a new key) | `scheduler.off_owner_job` | off-owner | `child_cpu`: entry.rs:313-316 (delivery, file, project and admission workers); jobs.rs:11-15 |
| `admission` | none: `worker_cpu` less `prep`, `read_parse`, `first`, `second`, `project`, `assembly` | n/a | sdk/src/resources/linter/lint/session/measure.rs:67 |

Commit fill read_parse only at check_session.rs:1278 and evaluation only at :1611. Discard unposted deltas on fill
refusal (:1228) and layout return (:1420). Stage off-owner chunk CPU per enclosing delivery until entry.rs:755 after
successful joins. Post assembly only at :818. Receipt and part errors (:739,744) discard pending deltas. Every leave
still records METER. Consume typed charged outcomes at the postings. Each session owns one active delivery through
joins.

At RoundTally publication lint emits `epoch_complete` on `lint.lint` once per completed nonempty epoch. On that
outcome the kit replaces its published bound_proofs with the session’s cumulative proof CPU. Each live
session uses its own run-counters kit and worker clones. Accumulate the phase and worker deltas. The live reporter
writes counters and zero legacy clock fields even when metered. Off emits no real readings. The edge prints
measured seconds to six decimals only in CHECK_SESSION clocks. Build 139’s replay line computes admission another
way, the enclosing registration CPU less the
nested `prep` and `project`, with `project` leaving out the workers (executor/src/check_session/replay.rs:222,
:277-293); no composition of this build passes the run counters to a replay (benchmarks: no `tm_metered`), so the
adapter prints the live line's formula only.

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | Where does the crate live? | `crates/ryo/crates/outbound/idiomatic-sh-ryo-profile`, by the tree rules | Accepted | owner: "they can turn it on if they want sure but the default must not be that"; `tools/` is unpublished and an edge never imports an edge |
| 2 | Tools chosen by the adapter passed in, or by a cargo feature and a runtime list? | the adapter passed in: ten adapters, no feature, no runtime list | Accepted | owner: "the "feature flags" should be different adapters passed in" |
| 3 | How does one adapter run several tools? | the tenth adapter `InstrumentsOnAdapter` calls the same crate-private tool modules; no application service, no type with nine type parameters; what it costs (the outer tools' bookkeeping inside inner windows, one engine copy per `--tool` arm) is section 8's | Settled | owner: "simplify it"; PATTERN.md rule 3 holds with no exception |
| 4 | Where does `ryo-profile` live, and what does an install of idiomatic-sh-ryo build? | its own package `idiomatic-sh-ryo-profiler` in `tools/profiler` (`publish = false`, a member of `tools/Cargo.toml`, no library), outside the `ryo` package; installing idiomatic-sh-ryo builds and installs `ryo` only and compiles no profiling tool crate; the Linux-only tools sit under a target cfg and answer `unsupported` elsewhere | Accepted | owner: "5. agreed shouldbnt be part of ryo" (D5); `tools/` rather than a third edge is the PM's applied default, as no answer came on the place (ledger L77) |
| 5 | Where do allocation and heap counts come from? | dhat, build 139's counter: the allocations and heap snapshot tools read `dhat::HeapStats` in a second binary, `ryo-profile-alloc`, whose global allocator is `dhat::Alloc`; each tool's adapter owns the process's one dhat profiler; no hand-written allocator and no tikv-jemalloc-ctl | Accepted | owner: "6. we want maxium instrumentation so we can default make great decisions" (D6); PM ruling R2 (no `unsafe`: 2a207464c:crates/ryo/Cargo.toml:80-81); dhat as 2a207464c:crates/ryo/crates/core/src/outbound/scheduler/fixtures/fake.rs:53-55 |
| 6 | How do the run counters map points to build 139's keys? | Section 9’s grouped reads, terminal charged registration, posted delivery and evaluation and batch-relative worker windows; per-session epoch proof replacement and signed admission | Made | the code's way: bench_support.rs:3-6, jobs.rs:11-15, session/measure.rs:58-67, entry.rs:313-316, :360-364, check_session.rs's `thread_cpu` sites |
| 7 | Where does the clock line come out? | Separate METER rows and one measured clocks record; live carries counters and zero legacy clock fields | Made | ledger L48: "`lines()` holds METER rows only, the `CHECK_SESSION clocks` text is the run-counters adapter's own output"; the type says which adapters have the line, so no edge branches on an empty answer |
| 8 | Which tools does `InstrumentsOnAdapter` run? | the five in-process tools: hardware, trace, counts, run counters, clock; the instructions and samples tools (switched for an outside observer) and the allocations and heap snapshot tools (dhat's allocator) are passed alone by the run that sets up their observer or allocator | Made | instructions and samples measure nothing without Callgrind or perf started with collection off (finding 4), and dhat needs its own binary (decision 5); every tool still runs, in the run that can read it (D6) |
| 9 | How do the instructions and samples tools switch their observer? | With --collect-atstart=no, toggle Callgrind on the executing thread at its outermost enter and final leave. Keep depths by ThreadId across every adapter sharing the child’s InstructionControl; outside Valgrind requests do nothing. Off Linux report collect=unsupported. The collector creates a distinct FIFO and observer per child and passes only its path. The child constructs one PerfControl::new(path), clones it into its samples adapters and joins workers before finish. Hold the shared mutex across both depth transition and command. On Linux open write-only with O_NONBLOCK; write enable\n at 0→1 and disable\n at 1→0 in a single write. Absent reader, full pipe, disconnect, short write or other failure marks the session control=unsupported and releases the lock without retry. Off Linux report unsupported. | Settled | M2.84; Callgrind switches collection state with its executing thread. |
| 10 | How does build 139's `--timings=chrome` survive? | Each instance owns a locked Chrome JSON writer for its TraceFile. Write named B/E events with pid, stable per-thread tid and monotonic microsecond timestamps on every enter/leave directly to that writer, including on reused workers. Escape names with serde_json. After workers join, finish closes the JSON array and flushes exactly once even with surviving clones. TraceReadings derives Clone and implements Debug manually without formatting the writer. | Settled | M2.85 preserves the Chrome events of cli/src/timings.rs:113-136. |
| 11 | What does a METER row hold per tool? | Group by point, tool and emitting library from the static prefix; sdk maps to ryo. Only the shared language contract emits language.*. | Made | the reader's contract: checks/profiling.py:391-397 (KEYS and TWIN_TOOLS) (ledger L48) |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| `tm check` against the three template scenarios tm-entries.md 10d specifies for this layout (`tools/` placement, `library-only` on a root of `pub mod outbound;`, `io-at-boundary` for `tools/samples/service.rs`, which opens perf's control FIFO) | integration I4 | require selected releases and positive and planted scenarios on the actual paths |
| each tool's cost at a point, as the bench measures it | the build (Integrator I6 to I8) | no timed run yet |
| crabgrind's build needs Valgrind's headers (`valgrind/valgrind.h`), or its client requests panic at run time (crabgrind 0.6.0 build.rs:405-420) | the build | the profiler package's build host must carry them; a default install never builds crabgrind |
