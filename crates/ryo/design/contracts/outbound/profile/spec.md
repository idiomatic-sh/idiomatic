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
| one adapter per real tool, and `InstrumentsOnAdapter` for the five in-process tools | the `Instruments` trait, `InstrumentsOff`, `Unmeasured`, `tool_contract` (domain/measure) |
| each tool's measuring code, once, in `tools/<tool>/service.rs` | placing points in the engine (each engine crate) |
| the ports `InstrumentsPort` (METER rows) and `RunClocksPort` (the clock line) | the out-of-process observer runner: heaptrack, perf, Callgrind (`tools/profile_tools`, the collector's library) |
| summing build 139's clock keys from the owners' points (`InstrumentsRunCountersAdapter`, section 9) | the session's counter keys of `CHECK_SESSION live` (inbound/lint's session report) |
| the port's fake `InstrumentsFake` and its contract | picking an adapter (edges: the profiler package, the `*_metered` images, an SDK user) |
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
| owner thread | a thread holding an open `scheduler.spread` or `scheduler.run`: the caller whose jobs build 139's `jobs::run` left out of `child_cpu` (jobs.rs:11-15). |
| profiler package | `idiomatic-sh-ryo-profiler` in `tools/profiler`: the binaries `ryo-profile` and `ryo-profile-alloc` (section 4). |
| G5, G6 | gate checks: no tool symbol in `ryo`, `tm`, `vec`, `vec_ts`, `vec_rust` (G5); an install of idiomatic-sh-ryo compiles no profiling tool crate (G6). |
| build 139 | the perf branch tip, commit 2a207464c. |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| measure | cpu-time =1.0.0, tracing =0.1.44, tracing-subscriber =0.3.23, tracing-chrome =0.7.2, dhat =0.3.3 (build 139's lock); on Linux only crabgrind =0.6.0, perf-event2 =0.7.4 (each in its tool module only) | the profiler package's two binaries, the `*_metered` images' mains, an SDK user through `Linter::instrumented` | point (in a measuring composition only) |

The profiler package, `tools/profiler` (owner D5; ledger L48, L77):

| Part | What it is |
|---|---|
| Place | `tools/profiler`, beside the harness's `tools/benchmark` (benchmarks/spec.md:26), a member of the tools' manifest `tools/Cargo.toml`, never of `crates/ryo`'s workspace; package `idiomatic-sh-ryo-profiler`, `publish = false`, no library, no feature |
| `ryo-profile` (`src/main.rs`) | the global allocator as `ryo` installs it (jemalloc; mimalloc on Windows); takes `--tool <name>` (and, with `samples`, `--perf-control <fifo>`) out of `std::env::args_os()`, hands the rest to `ryo_cli::resources::run(here, machine, CommandLine(rest), adapter)`, then writes `lines()` to stderr and, for `run_counters` and no `--tool`, `clocks()` |
| its tools | no `--tool`: `factory::on(trace_file)`; `clock`, `counts`, `trace`, `instructions`, `samples`, `hardware`, `run_counters`: that factory; `allocations` and `heap`: exit 2, naming `ryo-profile-alloc` |
| `ryo-profile-alloc` (`src/bin/ryo_profile_alloc/composition.rs`) | `#[global_allocator] static ALLOC: dhat::Alloc = dhat::Alloc;` (PM ruling R2); no `--tool` or `--tool allocations`: `factory::allocations()`; `--tool heap`: `factory::heap_snapshot()`; any other name: exit 2, naming `ryo-profile` |
| The trace file | build 139's: `std::env::temp_dir()` + `ryo-trace-<pid>.json`, said on stderr (2a207464c:crates/ryo/cli/src/timings.rs:130-136), handed in as a `TraceFile` |
| Imports | the command line library's listed `run` and `CommandLine` only, `ryo_profile`, `ryo_measure`, `ryo_language` (`RootPath`), `ryo_scheduler` (`WorkerCount`), dhat, jemalloc, mimalloc; never another edge's private item |
| What an install builds | `cargo install idiomatic-sh-ryo` builds and installs `ryo` only and compiles no profiling tool crate; `ryo-profile` is built from the repository's tools (G6) |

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
}

/// An InstrumentsPort that also holds build 139's run counters: the run-counters adapter, InstrumentsOnAdapter and the
/// port's fake.
pub trait RunClocksPort: InstrumentsPort {
    /// The one `CHECK_SESSION clocks` line of build 139's clock keys (section 9); called by the edge after the run.
    fn clocks(&self) -> ClocksLine;
}

/// All the METER rows an adapter answers, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MeterLines(pub Vec<MeterLine>);

/// One METER row, printed as it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MeterLine(pub Box<str>);

/// The run counters' `CHECK_SESSION clocks` line, printed as it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClocksLine(pub Box<str>);
```

What each tool writes in its METER rows, one row per point entered (`<crate>` is the library of the point's first
segment, `ryo_<segment>`, and `ryo` for `sdk`; the keys `checks/profiling.py:317-319` reads are the first ones):

| Tool (`<tool>`) | Keys | Read from |
|---|---|---|
| `clock` | `calls cpu_ns self_cpu_ns wall_ns off_cpu_ns p50_ns p90_ns p99_ns max_ns` | `cpu_time::ThreadTime`, `std::time::Instant`; self CPU leaves out nested points on the thread |
| `allocations` | `calls allocs alloc_bytes` | dhat's process-wide `total_blocks`, `total_bytes` between enter and leave |
| `counts` | `calls rows_in rows_out`, one `outcome.<name>` per outcome | `leave` and `outcome` |
| `trace` | `calls` | the Chrome trace file holds the spans |
| `instructions` | `calls` (`collect=unsupported` off Linux) | Callgrind's output holds the instructions |
| `samples` | `calls` (`control=unsupported` where the FIFO cannot be opened) | perf's output holds the samples |
| `heap` (the heap snapshot) | `calls live_bytes live_blocks peak_bytes peak_growth_bytes` | dhat's `curr_bytes`, `curr_blocks`, `max_bytes` |
| `hardware` | `calls cycles instructions cache_misses branch_misses`, each `unsupported` where refused | perf_event_open, one group per thread |
| `run_counters` | `calls cpu_ns` | `cpu_time::ThreadTime` |

Every adapter keeps its state in fields that are `Arc`s shared by its clones: each thread's open points in one
`Arc<Mutex<HashMap<ThreadId, Vec<..>>>>` (one lock taken by every worker at each enter and leave), holding `Duration`s,
counts and span values, never a `!Send` reading (`cpu_time::ThreadTime`, an entered-span guard). No `static`, no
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
/// One span per point entry in build 139's Chrome trace, written to `file` when the last clone drops; returns the
/// trace adapter.
pub fn trace(file: TraceFile) -> impl InstrumentsPort;
/// Callgrind collection switched on at the process's first open point and off after its last close (a no-op outside
/// Valgrind; Linux only); returns the instructions adapter.
pub fn instructions() -> impl InstrumentsPort;
/// perf sampling enabled and disabled through the control FIFO `control` on the same depth transitions; returns the
/// samples adapter.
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

/// Behind `fixtures`: the port's fake, recording each point entered and one METER row per leave, for tests of the
/// crates that take a kit; implements Instruments (Start = Unmeasured), InstrumentsPort and RunClocksPort (the clock
/// line with build 139's nine keys, each `0.000000`: it reads no clock), so it stands in for any adapter.
#[derive(Clone, Debug, Default)]
pub struct InstrumentsFake {
    /// Each thread's open points and the rows so far, shared by every clone (a private field).
    recorded: Arc<Mutex<(HashMap<ThreadId, Vec<PointName>>, Vec<MeterLine>)>>,
}
```

### 5.4 Key types

```rust
/// The file the trace tool writes its Chrome trace to; the edge names it (build 139's `ryo-trace-<pid>.json`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TraceFile(pub std::path::PathBuf);

/// perf's control FIFO, which the run's collector made and passed to `perf record --control=fifo:<path>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PerfControl(pub std::path::PathBuf);

// MeterLines, MeterLine, ClocksLine (5.2); the rest is ryo_measure's: Instruments, PointName, RowsIn, RowsOut,
// OutcomeName, Unmeasured
// 24 public lines in all: 0 USE CASES, 7 PORTS, 17 FACTORIES
```

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-PROFILE-1 | Every adapter MUST be a whole `Instruments`: any of the nine, or `factory::on(..)`, can be passed wherever `InstrumentsOff` is. | the ten adapters' contract tests (tests.tsv), `fake_passes_the_contract` |
| REQ-PROFILE-2 | No default build MUST link it: the `ryo` binary, the `idiomatic-sh-ryo` package, the SDK, every engine crate and every gate image never name this crate; an install of idiomatic-sh-ryo compiles no profiling tool crate. | G5 `nm` lines; G6 (`cargo tree -p idiomatic-sh-ryo --edges normal` lists no `idiomatic-sh-ryo-profile`); Tastemaker `instruments-composed-at-edge` |
| REQ-PROFILE-3 | The crate MUST NOT have a tool feature or a runtime switch: its one feature, `fixtures`, is test support; it reads no tool list and no environment; the adapter passed is the choice. | `cargo metadata` prints `{'fixtures': []}` |
| REQ-PROFILE-4 | State MUST be per thread, inside the adapter: every `Start` is `Unmeasured`; the state is `Arc` fields the adapter instance owns (section 5.2), never a `static` or `thread_local!`; no adapter type leaks into an engine signature. | listing check; Tastemaker `stateless-adapters`; the contract tests over threaded points |
| REQ-PROFILE-5 | Build 139's clock keys MUST survive with their meaning: `InstrumentsRunCountersAdapter` sums thread CPU at the points of section 9's key table and answers `prep read_parse first second project assembly admission bound_proofs worker_cpu` in one `CHECK_SESSION clocks` line through `RunClocksPort::clocks`. | `run_counters_adapter_passes_tool_contract`, `run_counters_sums_build_139_keys`, `spread_counts_only_the_cpu_of_jobs_off_the_calling_thread` |
| REQ-PROFILE-6 | `lines()` MUST hold METER rows only, each with section 5.2's tool name and keys, so `checks/profiling.py outputs` reads every tool. | each contract test (the contract parses every row) |
| REQ-PROFILE-7 | A tool that needs an outside observer or allocator MUST switch it without measuring less: instructions and samples keep one process-wide depth count; allocations and heap read dhat in a binary whose allocator is `dhat::Alloc`. | `instructions_adapter_passes_tool_contract`, `samples_adapter_passes_tool_contract`, `tests/allocations.rs`, `tests/heap_snapshot.rs` |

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

The cost of each real tool at a point (what a profile run adds) is measured by the crate's own bench,
`benches/performance.rs`, and its run profile (`benchmark-collector profile crate:ryo_profile`); the two dhat tools'
cost by the profile run of `ryo-profile-alloc`. It is not a gate cell, since it changes only the measuring images
(profiling.md section 9).

Two costs of measuring that a reading of these rows must keep in mind. In `InstrumentsOnAdapter` the outer tools'
bookkeeping falls inside the inner tools' windows only where it is entered inside them: the clock is entered last and
left first, so its window holds no other tool's work, while hardware, entered first, counts the other four tools'
bookkeeping. And `ryo-profile` monomorphises the engine once per adapter type its `--tool` arms name (eight), which
multiplies its compile time and size; the `ryo` binary is untouched.

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| `factory::clock()`, `counts()`, `instructions()`, `hardware()`, `run_counters()` | nothing: each adapter holds only its own tool's per-thread state | `ryo-profile`'s `main` (the factory `--tool <name>` names), the `*_metered` images' mains, an SDK user before `Linter::instrumented(.., adapter, ..)` |
| `factory::trace(TraceFile)`, `factory::on(TraceFile)` | the trace file, named by the edge | `ryo-profile`'s `main` (no `--tool`, or `--tool trace`), the `*_metered` images, an SDK user |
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
elsewhere; that target cfg is the only cfg besides `test` and `fixtures`.

| Measuring point | Where | Rows in / out |
|---|---|---|
| none | a point inside a tool would measure the measuring | no |

The run counters' key table. Each key sums the thread CPU (`cpu_time::ThreadTime`, build 139's `thread_cpu`,
2a207464c:crates/ryo/crates/executor/src/bench_support.rs:3-6) between enter and leave of its points. An entry nested
in an open entry of a point of the same key on its thread counts once. An off-owner row counts only on a thread that is
not an owner thread: the adapter records a thread as owner while it holds an open `scheduler.spread` or `scheduler.run`
(build 139's `owner`, jobs.rs:11-15). Paths are under 2a207464c:crates/ryo/crates/. The execute points that carry no
build 139 clock (`execute.scan.clear`, `execute.open.seeded`, `execute.open.tree`, `execute.share`, `execute.close`) add
to no key; each execute point's window is the one its line on application/execute/api.txt names.

| Key | Points | Threads | Build 139 |
|---|---|---|---|
| `prep` | `execute.open` (per worker: the host-table part), `execute.scan.bind` (per worker and language, at its first file: owner D1, mechanisms.md M8), `execute.scan.demand` (per file), `lint.lint.load` | every | `Clock.prepare`: executor/src/check_session.rs:957 (`open`), :897-914 and :950-991 (`scan.bind`), :1019-1064 (`scan.demand`); executor/src/check_session/replay/batch.rs:221-235 (`load`) |
| `read_parse` | `execute.scan.read_parse`, `execute.scan.fill`, `execute.scan.named` | every | `Clock.read_parse`: check_session.rs:1069-1147, :1202-1278, :1335-1359 |
| `first` | `execute.scan.contents`, `execute.scan.checks` | every | `Clock.screen`: check_session.rs:1148-1201 (first part), :1279-1314 (second part) |
| `bound_proofs` | `execute.scan.checks` (also in `first`; its nested `execute.scan.publish`, :1302-1307, counts inside it, never again) | every | check_session.rs:1312-1314 |
| `second` | every point named `execute.rule.*`, `execute.scan.project_tables`, `execute.scan.next_file` | every | `Clock.evaluate`: check_session.rs:1374-1611, of which :1392-1431 (`scan.project_tables`) and :1432 (`next_file`) |
| `project` | `cross_file.cross_file` (`finish_projects`); lint's registration point (ledger L86; asked of lint as `lint.lint.register`, requests/profile.md R8) around the closed route of a request's registration; and `cross_file.spread.job` off-owner | every; every; off-owner | `project + project_workers_cpu`: sdk/src/resources/linter/lint/session/entry.rs:363; executor/src/check_session/replay/batch.rs:675-776 and :885 (`finish_projects`), :313-365 (the closed route inside `register_query`, lint's code), :775 |
| `assembly` | `lint.lint.decode`; and `lint.lint.decode_chunk` off-owner | every; off-owner | `assemble + delivery_workers_cpu`: entry.rs:363, :552-554, :728-818, :755 |
| `worker_cpu` (a new key) | `scheduler.job` off-owner | off-owner | `child_cpu`: entry.rs:313-316 (delivery, file, project and admission workers); jobs.rs:11-15 |
| `admission` | none: `worker_cpu` less `prep`, `read_parse`, `first`, `second`, `project`, `assembly` | n/a | sdk/src/resources/linter/lint/session/measure.rs:67 |

The line reproduces build 139's live line (`CHECK_SESSION live`, measure.rs:58-74), the line of the SDK path every
image runs: the keys keep its names and order, printed in seconds as `{:.6}`, and stay in that `CHECK_SESSION live`
line, inbound/lint's session report; this adapter carries their readings in its own `CHECK_SESSION clocks` line
(ledger L3, L48). Build 139's replay line computes `admission` another way, the enclosing registration CPU less the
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
| 6 | How do the run counters map points to build 139's keys? | the key table of section 9: each key's points, the once-per-nesting rule, the off-owner rule and `admission` as the live line computes it | Made | the code's way: bench_support.rs:3-6, jobs.rs:11-15, session/measure.rs:58-67, entry.rs:313-316, :360-364, check_session.rs's `thread_cpu` sites |
| 7 | Where does the clock line come out? | `RunClocksPort::clocks` (a `ClocksLine`), implemented by the run-counters adapter and `InstrumentsOnAdapter`; `lines()` holds METER rows only | Made | ledger L48: "`lines()` holds METER rows only, the `CHECK_SESSION clocks` text is the run-counters adapter's own output"; the type says which adapters have the line, so no edge branches on an empty answer |
| 8 | Which tools does `InstrumentsOnAdapter` run? | the five in-process tools: hardware, trace, counts, run counters, clock; the instructions and samples tools (switched for an outside observer) and the allocations and heap snapshot tools (dhat's allocator) are passed alone by the run that sets up their observer or allocator | Made | instructions and samples measure nothing without Callgrind or perf started with collection off (finding 4), and dhat needs its own binary (decision 5); every tool still runs, in the run that can read it (D6) |
| 9 | How do the instructions and samples tools switch their observer? | one process-wide depth count in the adapter (`Arc<AtomicUsize>`), switching only from 0 to 1 and from 1 to 0; the collector starts Callgrind with `--collect-atstart=no` and perf with `--delay=-1 --control=fifo:<path>` | Made | ledger L48: "both keep one process-wide depth count"; perf's enable and Callgrind's toggle act on the whole process, so a per-thread switch would turn collection off under points still open |
| 10 | How does build 139's `--timings=chrome` survive? | the trace tool writes build 139's Chrome trace with tracing-chrome through its own `tracing::Dispatch` (no global subscriber) to the `TraceFile` the edge names, as build 139 named it | Made | the code's way: 2a207464c:crates/ryo/cli/src/timings.rs:113-136; ledger L48 |
| 11 | What does a METER row hold per tool? | section 5.2's table: the tool name (`heap` for the heap snapshot), its keys, and `<crate>` the library of the point's first segment (`ryo` for `sdk`) | Made | the reader's contract: checks/profiling.py:317-319, :364-373 (ledger L48) |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| `tm check` against the three spec changes tm-entries.md 10d lists for this layout (`tools/` placement, `library-only` on a root of `pub mod outbound;`, `io-at-boundary` for `tools/samples/service.rs`, which opens perf's control FIFO) | the tm-steward | the specs are not released |
| each tool's cost at a point, as the bench measures it | the build (Integrator I6 to I8) | no timed run yet |
| crabgrind's build needs Valgrind's headers (`valgrind/valgrind.h`), or its client requests panic at run time (crabgrind 0.6.0 build.rs:405-420) | the build | the profiler package's build host must carry them; a default install never builds crabgrind |
