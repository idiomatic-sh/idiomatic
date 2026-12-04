# Profiling: Technical Requirements

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.166 | every crate profiled every way: checklist N and work-order lines for all crates | open |
| ryo-fmx3.1.13.23.4.166.1 to .23 | per-crate profiling specs (`<crate>/spec.md section 9`): points, swappable parts, constructors | closed |

## 1. Purpose

Every crate is measured every way, as a first-class part of the architecture, and measuring costs nothing in the
product. Owner: "every single crate needs to have profiling for every type of profiling set on it"; "it must be a first
class thing"; "we noop them when we dont want to measure ... we're just not paying the price to run the tooling". This
page defines the one measuring contract (`ryo_measure::Instruments`), how every crate reports through it, which binary
or image composes which tool, the inventory of every measurable (P1 to P40), the coverage of each measure per crate, the
mechanisms that close the gaps, and the checks that hold every crate to it.

## 2. Scope

| In | Out |
|---|---|
| The `Instruments` contract (domain/measure) and its real adapters (outbound/profile) | Each crate's own points, swappable parts and constructors (locked per crate in each crate's spec.md section 9) |
| Every measurable (section 8.2) and its coverage per crate (section 8.3) | The cost of each real tool at a point (not measured; section 11) |
| Which image or binary each reading comes from | The one-edit bar (unchanged here) |
| The brief item every crate carries and the script that checks it | |

## 3. Definitions

| Term | Meaning |
|---|---|
| Instruments | The one measuring trait, `ryo_measure::Instruments`: `enter`, `leave`, `outcome`. |
| `InstrumentsOff` | The one Off adapter: zero-sized, inline enter returns Unmeasured, inline leave/outcome return unit; every default composition passes it. |
| Real adapter | An `Instruments` adapter in `ryo_profile` that measures something (clock, allocations, counts, trace, instructions, samples, heap snapshot, hardware, run counters, or the five-tool combination). |
| Point | A typed place a crate measures: a variant of the crate's `<Crate>Point` enum, mapped to a stable `PointName` such as `operators.kernel.select`. |
| METER row | One output row per point and tool: `METER\t<point>\t<crate>\t<tool>\t<key>=<value>..`. |
| Metered image | A `*_metered` image: a gate image's code with a real adapter in its `main`; never stands for a bar cell. |
| Observer | An out-of-process tool wrapping a run (Callgrind, Cachegrind, perf, heaptrack, strace, the heap observer). |
| CROSSED | A sheet's line saying how often an interface is crossed (per file, step, worker, request, cell). |
| P<n> | A measure of the inventory (section 8.2). |
| M<n> (this page) | A mechanism of section 8.4 that closes coverage gaps; not mechanisms.md's rows. |
| O<n> | A decision of section 10. |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| `ryo_measure` imports no Ryo crate and no outside crate; every crate may import it; `ryo_profile` imports only `ryo_measure` and outside crates | `cpu-time`, `tracing`, Callgrind client requests, perf, heaptrack (in `ryo_profile` and the collector only) | every engine crate's services; the edges' compositions | point |

## 5. Contract

### 5.1 Use cases (what the crate offers)

```rust
/// The one measuring contract: every service takes it through `new` and calls it at its typed points, so the adapter an
/// edge passes decides what is measured and the crate never reads a clock itself.
pub trait ryo_measure::instruments::interface::Instruments: Clone + Send + Sync + 'static {
    /// What `enter` hands back to `leave` (a start time, a counter snapshot, or `Unmeasured` when Off).
    type Start;
    /// Marks entry into a point; called before the work the point covers.
    fn enter(&self, point: ryo_measure::instruments::types::PointName) -> Self::Start;
    /// Close each span once on its originating thread, innermost first, including refusals and early returns.
    /// Marks the end of the point's work, with the rows it read and made.
    fn leave(&self, start: Self::Start, rows_in: ryo_measure::instruments::types::RowsIn, rows_out: ryo_measure::instruments::types::RowsOut);
    /// Records how a point answered (ok, refused, found, missing), for outcome rates.
    fn outcome(&self, point: ryo_measure::instruments::types::PointName, outcome: ryo_measure::instruments::types::OutcomeName);
}
```

### 5.2 Ports (what the crate needs or implements)

The real tools are adapters of the port in `ryo_profile` (outbound/profile), which adds the output:

```rust
/// A real measuring tool: an `Instruments` adapter that can also print what it measured.
pub trait ryo_profile::outbound::instruments::interface::InstrumentsPort: ryo_measure::instruments::interface::Instruments {
    /// The METER rows of this run, printed by `ryo-profile` or a metered image after the run.
    fn lines(&self) -> ryo_profile::outbound::instruments::types::MeterLines;
    /// Finalize all instance writers after joins so the caller may exit. Repeated calls are harmless.
    fn finish(&self);
}

/// The run counters' tool (the run-counters adapter and `on`): it also answers build 139's clock keys.
pub trait ryo_profile::outbound::instruments::interface::RunClocksPort: InstrumentsPort {
    /// The one `CHECK_SESSION clocks` line (outbound/profile/spec.md section 9), printed after the run.
    fn clocks(&self) -> ryo_profile::outbound::instruments::types::ClocksLine;
}
```

### 5.3 Factories (how an edge builds it)

```rust
/// The Off adapter every default and gate composition passes; its `Start` is `Unmeasured` and every call is empty.
pub const fn ryo_measure::instruments::service::InstrumentsOff::new() -> Self;
/// Thread CPU, wall, self CPU, off-CPU and latency histogram per point (`ryo_profile::outbound::instruments::factory`).
pub fn clock() -> impl InstrumentsPort;
/// dhat's allocated blocks and bytes per point, in a binary whose global allocator is `dhat::Alloc`.
pub fn allocations() -> impl InstrumentsPort;
/// Calls, rows in and rows out per point.
pub fn counts() -> impl InstrumentsPort;
/// One span per point entry in build 139's Chrome trace, written to the file the edge names.
pub fn trace(file: TraceFile) -> impl InstrumentsPort;
/// Callgrind toggled at each executing thread’s outermost enter and final leave, for a run started with collection off.
pub fn instructions() -> impl InstrumentsPort;
/// One shared FIFO session serializes depth transitions and nonblocking perf writes; failures mark unsupported.
pub fn samples(control: PerfControl) -> impl InstrumentsPort;
/// dhat's live and peak bytes per point, in a binary whose global allocator is `dhat::Alloc`.
pub fn heap_snapshot() -> impl InstrumentsPort;
/// Hardware cache and branch counters, where the host supports them.
pub fn hardware() -> impl InstrumentsPort;
/// Build 139's run clocks: METER rows and one `CHECK_SESSION clocks` line through `RunClocksPort::clocks`.
pub fn run_counters() -> impl RunClocksPort;
/// The five in-process tools at once (hardware, trace, counts, run counters, clock): `ryo-profile` with no `--tool`.
pub fn on(file: TraceFile) -> impl RunClocksPort;
```

| Composition | Passes |
|---|---|
| The product: the SDK's `Linter::new`, the `ryo` binary, the `tm`, `vec`, `vec_ts`, `vec_rust` images | `InstrumentsOff::new()` |
| `ryo-profile` (the profiler package `idiomatic-sh-ryo-profiler` in `tools/profiler`, outside the `ryo` package) | `factory::on(trace_file)`, or the one adapter `--tool <name>` names |
| `ryo-profile-alloc` (the same package; its global allocator is `dhat::Alloc`) | `factory::allocations()`, or `factory::heap_snapshot()` with `--tool heap` |
| An SDK user who wants measurement | depends on `ryo_profile` and passes an adapter to `Linter::instrumented(languages, pool, cache, instruments, report)`; the fifth argument, the session report (`report::check_session_line()` for the images, `report::node_counters_event()` for the harness), stays (owner decision D6: "6. we want maxium instrumentation so we can default make great decisions") |
| The `*_metered` images | a `ryo_profile` adapter in their `main`, through `Linter::instrumented` |

### 5.4 Key types

```rust
/// A point's stable name (two or more dotted components), mapped from each crate's `<Crate>Point` enum.
pub struct ryo_measure::instruments::types::PointName(&'static str);
/// The rows a point read, so a tool can report rows in per point.
pub struct ryo_measure::instruments::types::RowsIn(u64);
/// The rows a point made, so a tool can report rows out per point.
pub struct ryo_measure::instruments::types::RowsOut(u64);
/// How a point answered, for outcome rates.
pub struct ryo_measure::instruments::types::OutcomeName(&'static str);
/// The Off adapter's `Start`: nothing was measured.
pub struct ryo_measure::instruments::types::Unmeasured;
/// Test-only (fixtures): records every enter, leave and outcome, so a crate's test can prove it reports every point.
pub struct ryo_measure::instruments::fixtures::recording_instruments::service::RecordingInstruments;
/// Test-only: passes when each given point was entered and each point's enters equal its leaves (no nesting check
/// across points, so a multi-worker fixture passes).
pub fn ryo_measure::instruments::fixtures::tool_contract::reports_every_point(&RecordedEvents, &[PointName]);
/// Test-only: the contract every `Instruments` adapter must satisfy.
pub fn ryo_measure::instruments::fixtures::tool_contract::tool_contract<K: Instruments>(K);
```

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-PROF-01 | Every public constructor of a service, adapter or use-case implementation whose interface is CROSSED per file, step, worker or request MUST take `I: Instruments` (generic, or its environment's `Instruments` type), never `dyn`. | `profiling.py static` N49; Tastemaker `service-takes-instruments` |
| REQ-PROF-02 | Every such crate MUST call `enter`/`leave` at its own typed points (each public method, and inside it each phase, stage, kernel or function worth seeing) with the rows read and made. | tests.tsv `<crate>_enters_every_point` (N42), with `RecordingInstruments` and `reports_every_point` |
| REQ-PROF-03 | No point MUST sit inside a per-cell, per-row, per-element or per-token loop; the sheet names each such place on one line. | review; `profiling.py static` (NOT MEASURED AT A POINT) |
| REQ-PROF-04 | No engine crate MUST import `ryo_profile`, read a clock, count allocations, open a tracing span or call a profiler itself. | `profiling.py static` N53; Tastemaker `no-local-timing`, `measure-is-pure` |
| REQ-PROF-05 | Only edges MUST pick tools, and every default composition MUST pass `InstrumentsOff`. | Tastemaker `instruments-composed-at-edge`; gate-nocopy.md G5, G6 |
| REQ-PROF-06 | No cargo feature and no runtime tool list MUST select measurement. | spec.md section 9; gate-nocopy.md G6 |
| REQ-PROF-07 | Every part worth swapping on its own (a kernel collection, a set of checks, a phase, a stage, a pool, a parse or fill strategy) MUST be injected through `new`, unless it is per cell, row, element or token (said on one line). | the brief's SWAPPABLE PARTS; review |
| REQ-PROF-08 | Every crate MUST have a bench through its public `new` (with `InstrumentsOff::new()`) and its `fixtures`, each at N and 4N. | the brief's BENCH and DONE WHEN; Asymptote template |
| REQ-PROF-09 | Every crate MUST be measurable out of process by crate for every observer. | `benchmark-collector profile <target> --by-crate`; `profiling.py outputs` |
| REQ-PROF-10 | Engine points MUST name their emitting crate and no language or rule. A language library uses its own prefix. Point names have two or more dotted components. | leaks.py L1, L2 |

### 6.1 Verification: `checks/profiling.py`

```text
usage: profiling.py static [FOLDER ...]         (default: every crate folder of the contracts that is not DROPPED)
       profiling.py outputs DIR [--crate LIB]   (DIR holds by-crate.json and, for a metered run, meter.txt with METER rows)
       profiling.py plant                       (the self-check: plants each failure class in memory; exit 1 unless each is reported)
```

- Crates: the folders of check-graph.py's tree (`domain/*`, `application/*`, `outbound/*`, `inbound/*`, `edges/*`,
  `languages`) plus `benchmarks`, less a folder whose sheet.md starts `DROPPED` (inbound/describe). Engine crates: every
  one but `domain/measure` (it defines the contract), `edges/sdk`, `edges/cli` (they compose it), `outbound/profile`
  (the real tools)
  and `benchmarks` (the images).
- `static` prints one line per failure, `<FOLDER> <N-line> <what>`, and checks:
  1. (N56) brief.md has a `<n>. PROFILE` item with the labels TAKES INSTRUMENTS, POINTS, NOT MEASURED AT A POINT,
     SWAPPABLE PARTS, OWNS, BENCH and a `DONE WHEN:` line, and each command line under it ends in an expected result
     (`prints`, `exits`, `writes`, `passes`).
  2. (N49) engine crates: every FACTORIES line of api.txt that is `pub fn ..::<X>Service::new(..)` or `pub fn
     ..::<X>Impl::new(..)`
     names `ryo_measure::` (`I: ryo_measure::instruments::interface::Instruments`, a bound in its where clause) or
     `E::Instruments`;
     never `dyn ryo_measure`. Every `<Name>Env` trait of the crate has a `pub type ..Env::Instruments:
     ryo_measure::..Instruments` line.
  3. (N50) engine crates whose POINTS line is not `none`: api.txt has `pub enum ryo_<x>::..::types::<Crate>Point` and
     `impl From<<Crate>Point> for ryo_measure::instruments::types::PointName`; the enum lives in types.rs.
     Point and outcome constants in constants.rs use the const literal constructors.
  4. (N55) every POINTS entry marked `(per step)` has a LANDING GATE line naming it with "+0.2% instructions or less
     against
     build 139 on fastapi and dagster, with InstrumentsOff".
  5. (N42) engine crates whose POINTS line is not `none`: tests.tsv has a row named `<crate>_enters_every_point`.
  6. (N57) every crate that takes the instruments: the sheet's IMPORTS line names `measure`, and the brief's MAY IMPORT
     item
     names `measure`; a language reaches it through `ryo_language`'s re-export, so its IMPORTS line is `language`.
  7. (N53) engine crates: no api.txt item line, moves.tsv destination or note, or brief MAY IMPORT names
     `profile_tools`,
     `idiomatic-sh-profile-tools`, `ryo_profile`, `idiomatic-sh-ryo-profile`, `Kit::all_on`, or a real tool type
     (outbound/profile,
     the tools' home, is not an engine crate for this check, as `benchmarks` was not).
  8. (N58) every crate: no api.txt item line (above `# NO LONGER PUBLIC`, tag dropped) names `ryo_operators::Profile`,
     `profile::interface::Profile`, `LedgerLines`, `LintRound`, `#[metered]`, `#[unmetered`, `ryo_measure::Meter`,
     `Timed<`, or an Env `::Profile` slot.
  9. (N12) lint-path briefs (lint, sdk, cli) carry the `PRICE_BY_CRATE=1` command.
  10. domain/measure: api.txt names no other `ryo_` library and its sheet's IMPORTS line is `none`.
- `outputs` reads `by-crate.json` and prints `MISSING <measure> <lib>` for every per-crate measure (P6, P12-P16,
  P20-P22, P29, P30, P39, P40, and through the crate's own profile P1, P2, P18, P19, P26-P28) whose kind lacks the lib
  or holds no number (P17 may hold `unsupported`); for a metered run (`meter.txt`), `MISSING METER <lib> <tool>` for
  each of the eight tools that has no row for any point of the lib, and `MISSING KEY <point> <tool> <key>` for a clock
  row without `calls cpu_ns self_cpu_ns wall_ns off_cpu_ns p50_ns p90_ns p99_ns max_ns`, an allocations row without
  `allocs alloc_bytes`, a counts row without `calls rows_in rows_out`; `NONZERO P29 <lib>` / `NONZERO P30 <lib>` for a
  domain or application crate with I/O calls. With `--crate` it checks that lib only. Exit 0 when nothing is printed,
  1 otherwise, 2 when the input is missing or unreadable.
- Self-check (`plant`): a `by-crate.json` with one crate removed from one kind prints one MISSING line; a brief without
  its
  PROFILE item prints N55; a service `new` without the instruments prints N48; a `LintRound` line prints N57.

## 7. Behaviour

```gherkin
Feature: Measuring through the injected instruments

  Scenario: The product measures nothing
    Given the SDK's Linter::new composes InstrumentsOff
    When a lint call runs
    Then every enter and leave is an empty inline call
    And the release binary holds no ryo_profile symbol (gate-nocopy.md G5)

  Scenario: Timing a run
    Given the user runs ryo-profile --tool clock
    When the run ends
    Then the clock adapter's METER rows print to stderr with keys calls cpu_ns self_cpu_ns wall_ns off_cpu_ns p50_ns p90_ns p99_ns max_ns
    And ryo-profile reads no clock of its own

  Scenario: A crate reports every point
    Given a crate's service built with RecordingInstruments
    When its test drives every public method
    Then reports_every_point finds an Entered event for every variant of the crate's Point enum

  Scenario: A service constructor without instruments
    Given an api.txt FACTORIES line `pub fn ..Service::new(..)` that names no ryo_measure bound
    When profiling.py static runs
    Then it prints an N49 line for that crate
```

## 8. Performance

### 8.1 Which image each reading comes from

| Reading | Image | Why |
|---|---|---|
| The judged gate cells: CPU, wall, peak, start-up, warm, one-edit (G1-G3 included) | `tm`, `vec`, `vec_ts`, `vec_rust` (`InstrumentsOff`) | unchanged; the product as shipped, no tool paid for |
| `CHECK_SESSION live` counter keys (`calls requests failed_calls programs bindings sources reads parses distinct_pairs skipped evaluated productive empty refused literal_positions certified_pairs requirement_programs requirement_bindings visit_projects`), `UNANSWERED`, `ADMISSION_EPOCH`, `TM_ROUND_COUNTS`, `HARNESS_STARTUP` | any image; the gate reads the plain ones | counts, not tools: summed as build 139 sums them |
|  Build 139's printed clocks: the phase keys `prep read_parse first second project assembly admission bound_proofs` (`ScanClocks`, M18; lint's own phases), the new key `worker_cpu` from off-owner callback CPU (benchmarks decision 8) | `vec_metered`, `vec_ts_metered`, `vec_rust_metered` and `ryo-profile --tool run_counters`, which pass the run-counters adapter (`InstrumentsRunCountersAdapter`); the per-phase comparison against build 139 runs there, never judged | no engine crate reads a clock: the run-counters adapter reads thread CPU at the owners' points and prints the keys under build 139's names; with `InstrumentsOff` (default and gate builds) there is no reading, so the clock keys are zero there |
| METER rows (every tool at every point) | the `*_metered` images; the `ryo-profile` binary; an SDK user's `Linter::instrumented` | a real adapter, chosen by the caller |
| Out-of-process measures by crate (section 2, M2, M3) | any image, under an observer | the observer wraps the process |

### 8.2 Every measurable: inventory

Scope: **crate** = must list every crate; **run** = one figure per workload, produced by the owner named, and
per crate through the crate's bench (M4) where the matrix says so. Today = build 139 (2a207464c) and its evidence tools.

| Id | Group | Measure | Tool | Unit | Today | Scope | Owner |
|---|---|---|---|---|---|---|---|
| P1 | time | Wall time per run, 1 and 10 workers | `wait4`/GNU time (`price.py`, `gate-window.py` cells `wall1`, `wall10`); `profile_tools` `Observer::Native` | s | yes, whole run (judged `wall10`, info `wall1`) | run | benchmarks |
| P2 | time | CPU time per run (user + system) | same (`cpu1`, `cpu10`, judged) | CPU-s | yes, whole run | run | benchmarks |
| P3 | time | Phase clocks: `prep read_parse first second project assembly admission` | `CHECK_SESSION live` (SDK `print_measurement`, `bench-hooks`); read by `full.py`, `profile_evidence.rs`, `measure.py` | CPU-s | yes (seven keys, build 139); drafted kept (benchmarks decision 8, M18) | run | execute, project, lint, sdk |
| P4 | time | Start-up: zero-file request wall, CPU, RSS; `HARNESS_STARTUP process_cpu request provider` | `startup-nine.py`, `gate-window.py` (`startup_wall`, `startup_cpu`, `startup_rss`); the image's stderr | ms, MiB | yes | run | sdk, benchmarks (images), cli |
| P5 | time | Warm rerun and one-edit CPU and wall | `window-warm.py` (`warm_cpu`, `warm_wall`, `edit_cpu`, `edit_wall`); Asymptote `warm-cpu-s`, `edited-cpu-s` | CPU-s, s | yes | run | cache, lint, sdk |
| P6 | time | CPU samples per crate (on-CPU time at native speed) | `perf record -e cpu-clock:u -F 249` (`Observer::Samples`) | samples, % | whole run only; no crate split | crate | benchmarks (M2) |
| P7 | time | Off-CPU time per crate (lock waits, I/O waits, idle) | none; M1 (the clock adapter: wall less thread CPU at a point); `perf sched` where tracepoints are permitted (not here: `perf_event_paranoid=2`, sched tracepoints refused) | ns | no | crate | each crate's points (the clock adapter; M1) |
| P8 | time | Use-case call time per method: calls, thread CPU, wall, self CPU | none (main's `NodeCounters` per operator only, private) | calls, ns | no | crate | each crate's points (the clock adapter; M1) |
| P9 | time | At leave retain exact max_ns and log2 wall-ns bucket counts. For p50/p90/p99 return the lower edge of the first bucket reaching ceil(p*N); zero has its own bucket. Emit no row for an unentered point. | none | ns | no | crate | each crate's points (the clock adapter; M1) |
| P10 | time | ~~Per-step CPU ledger (STEP-COSTS)~~ | removed | - | no (dormant) | - | - |
| P11 | time | Thread utilisation: busy CPU per worker over wall. `scheduler.off_owner_job` measures a callback off its own batch caller; `scheduler.job` counts every callback | `CHECK_SESSION` `admission` (worker CPU less phases); `quiet-nine.py` `cpu_over_wall` | ratio | partial (aggregate only) | run | scheduler |
| P12 | time | Start-up split by crate | none (start-up cells are whole run) | Ir, ns | no | crate | benchmarks (M2 over the zero-file workload) |
| P13 | instructions | Instructions per crate, exclusive | Callgrind (`price-line-run.py ... cg`), `price-root-split.py` `PRICE_BY_CRATE=1` through `crate-map-from-moves.tsv` (G1, +0.2%) | Ir | yes for the code the five workloads run | crate | benchmarks |
| P14 | instructions | Instructions inclusive per crate and per interface method; call counts | `price-callgraph.py` (function-level self, inclusive, edges) | Ir, calls | function level only | crate | benchmarks (M2) |
| P15 | microarch | Simulated cache misses (I1, D1, LL) per crate | Cachegrind `--cache-sim=yes` (today `profile_tools` passes `--cache-sim=no`) | misses | no | crate | benchmarks (M3) |
| P16 | microarch | Simulated branch mispredictions per crate | Cachegrind `--branch-sim=yes` (today `--branch-sim=no`) | mispredicts | no | crate | benchmarks (M3) |
| P17 | microarch | Raw cycles, instructions, cache_misses, branch_misses or unsupported; reader derives IPC only for supported counts and nonzero cycles, otherwise unsupported | `perf stat -e cycles,instructions,...` | cycles, ratio | no; **not supported on this host** (`perf stat`: `<not supported>` for all four) | run, crate | benchmarks (M3, on a PMU host) |
| P18 | memory | Peak RSS per run | `wait4` `ru_maxrss` (`rss1`, `rss10`, `startup_rss`, info) | MiB | yes, whole run | run | benchmarks |
| P19 | memory | Peak requested heap (high water) | jemalloc hook observer `heap.so` (`gate-paths.conf` `HEAP_OBSERVER`, `heap1`, `heap10`, judged) | bytes | yes, whole run | run | benchmarks |
| P20 | memory | Heap at peak per crate (live bytes at the high water, by asking crate) | heaptrack (`Observer::Heap`); `price-heap.c` sites | bytes | whole run; no crate split | crate | benchmarks (M2) |
| P21 | memory | Allocator calls per crate | Callgrind edges into `_rjem_malloc` .. (`price-malloc-calls.py`, G3, +0.5%) | calls | total only | crate | benchmarks (M2) |
| P22 | memory | Allocated bytes per crate (cumulative) | `price-heap.c` (count, bytes per 24-frame stack); heaptrack | bytes | sites only; no crate split | crate | benchmarks (M2) |
| P23 | memory | Allocations independent of N (per-file allocations constant in cells and files) | counting allocator contract tests (lint `tests/allocation.rs`, measure `blocks-per-file-beyond-parser`; execute, project, screen, store per PATTERN 8 layer 4) | blocks | drafted in 12 crates | crate (hot path) | each crate (M6) |
| P24 | memory | Cell crossings: `owned_cell` 0, `fact_cell + fact_at` = cells read | table spike C's `crossings` counters (test-only) | count | drafted in 10 crates | crate (hot data) | table (counters), each crate |
| P25 | memory | Retained answer bytes after the run (row 18) | heap observer at the end (execute brief: dagster no more than 58,324,039 B) | bytes | yes (one figure) | run | execute |
| P26 | memory | Page faults, minor and major | GNU time `%R %F`, `ru_minflt`/`ru_majflt` (neither recorded: `time -f "%e %U %S %M"`; `price.py` keeps utime, stime, maxrss) | faults | no | run | benchmarks (M3) |
| P27 | system | Context switches, voluntary and involuntary | GNU time `%w %c`; `perf stat context-switches` (software event, supported here) | count | no | run | benchmarks (M3) |
| P28 | system | CPU migrations | `perf stat cpu-migrations` (supported here) | count | no | run | benchmarks (M3) |
| P29 | I/O | System calls by kind, and by calling crate | `strace -f -c -e trace=%stat,statx,newfstatat,fstat` over `tm` (corpus brief:49; row 51); `strace -k` **not supported by this host's strace** | calls | stat family, whole run | crate | corpus (gate line); benchmarks (M3 I/O shim) |
| P30 | I/O | File bytes read and written, by crate | none (`/proc/<pid>/io` readable here; not recorded) | bytes | no | crate | benchmarks (M3) |
| P31 | I/O | Kept-store size on disk | `gate-window.py` cell `store`; Asymptote `store-bytes`, `store-files` | bytes, files | yes | run | cache |
| P32 | counters | Session counters: `calls requests failed_calls programs bindings sources reads parses distinct_pairs skipped evaluated productive empty refused bound_proofs literal_positions certified_pairs requirement_programs requirement_bindings visit_projects`, `UNANSWERED`, `ADMISSION_EPOCH`, `TM_ROUND_COUNTS` | `print_measurement` (`session/measure.rs:47-75` at 2a207464c); confirmed in the build-139 `vec` image (`strings`: `CHECK_SESSION live calls=`, `HARNESS_STARTUP process_cpu=`, `ADMISSION_EPOCH`, `TM_ROUND_COUNTS`, `UNANSWERED`) | counts | yes | run | lint, sdk (execute, screen, project feed it) |
| P33 | counters | Node runs and nodes made | tracing `target "ryo::node_counters"`, event `run`, `runs`, `nodes` (`entry.rs:405`); read in process by the harness | counts | yes in `tm` and the harness; **absent from the build-139 `vec` image** (`grep -c node_counters vec` = 0, `tm` = 1) | run | sdk, lint (execute counts) |
| P34 | counters | Rows in and out per point (per operator run, per stage, per fill) | was the ledger's `operator` rows; now the counts adapter at the crates' points (`leave(start, rows_in, rows_out)`), and the provider bench's elements | rows, cells | no (the ledger is dormant) | crate | each crate's points (M1); languages |
| P35 | counters | Outcome rates per method (ok/refused; found/missing in the kept store; the screen's answers; unreadable files) | partial (a point per answer where it matters: M1): `UNANSWERED` reasons, screen counters in `CHECK_SESSION`; no kept-store hit rate | count, ratio | partial | crate | ryo_measure (M1 outcomes) |
| P36 | growth | ns per element at N and 4N, growth percent | provider benches (go registered at the tip; python `fillers` unregistered, no lock: benchmarks G11) | ns, % | go only | crate | each crate (M4) |
| P37 | micro | Micro-bench per metered method | divan: harness `engine evidence execution linter`; core `corpus scheduler` (scheduler does not build at the tip); empty mains in `query_language`, `sdk`; main's operators `kernels graphs`, `facts`, `lint_store` gone at the tip | ns | partial | crate | each crate (M4) |
| P38 | micro | Per-rule compile and case times | `bench-verify/<lang>/<linter>` (Asymptote `compile-ms` 1,742, `max-case-ms` 1,745, `total-ms` 1,744 entries) | ms | yes | run | benchmarks |
| P39 | build | Binary size per crate in each image | none (`cargo-bloat` not installed); `nm -S --size-sort -C` grouped by crate path | bytes | no | crate | benchmarks (M5) |
| P40 | build | Compile time per crate | none (`compile-ms` above is RyoQL compile, not cargo) | s | no | crate | benchmarks (M5) |

**39 measures** (P10 removed by O2; ids are stable). Not listed, on purpose: parity and the three scores (correctness,
not performance; held by the gate's
identity step); output bytes (a correctness check in `window-warm.py`).

### 8.3 Coverage matrix: measure x crate

Codes: `T` today per crate (build 139's code of this crate, through the crate map) and kept by the drafts; `D` per crate
after the rebuild as drafted (a brief or tests.tsv line), not today; `O` this crate produces the run-level figure;
`W` today only inside a whole-run total; `n` not applicable (note); `·k` a gap, closed by mechanism Mk of section 4
(a cell with `·` is not covered until Mk lands). Columns: tab tree sym rel ops rql plan prog (domain) | scr exe proj
(application) | lang store cache corp sched (outbound) | L9 (the nine languages) | lint val (inbound) | sdk cli (edges)
|
bm (tools/benchmarks) | prof (outbound/profile, measured through its own bench). L9 `x/y`: python, typescript, rust
first, then the other six.

| Id | tab | tree | sym | rel | ops | rql | plan | prog | scr | exe | proj | lang | store | cache | corp | sched | L9 | lint | val | sdk | cli | bm | prof |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| P1 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4/·4 | W·4 | ·4 | W·4 | ·4 | ·4 | ·4 |
| P2 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4/·4 | W·4 | ·4 | W·4 | ·4 | ·4 | ·4 |
| P3 | n | n | n | n | n | n | n | n | n | O | O | n | n | n | n | n | n | O | n | O | n | n | O |
| P4 | n | n | n | n | n | n | n | n | n | n | n | n | n | n | n | n | n | n | n | O | D | O | n |
| P5 | n | n | n | n | n | n | n | n | n | n | n | n | n | O | n | n | n | O | n | O | n | O | n |
| P6 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2/·2,4 | W·2 | ·2,4 | W·2 | ·2,4 | ·2,4 | ·2,4 |
| P7 | n | ·1 | n | n | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | n | ·1 | n |
| P8 | n | ·1 | n | n | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | n | ·1 | n |
| P9 | n | ·1 | n | n | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | n | ·1 | n |
| P11 | n | n | n | n | n | n | n | n | n | n | n | n | n | n | n | W·3 | n | O | n | n | n | n | O |
| P12 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | n | W·2 | W·2 | n | n | W·2 | W·2 | W·2 | n | W·2 | W·2 | n | n |
| P13 | T | T | T | T | T | T | T | T | T | T | T | T | T | ·4 | T | T | T/·4 | T | ·4 | T | ·4 | ·4 | ·4 |
| P14 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | ·2,4 | W·2 | W·2 | W·2/·2,4 | W·2 | ·2,4 | W·2 | ·2,4 | ·2,4 | ·2,4 |
| P15 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2,4 | ·3,2 | ·3,2 | ·3,2/·3,2,4 | ·3,2 | ·3,2,4 | ·3,2 | ·3,2,4 | ·3,2,4 | ·3,2,4 |
| P16 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2,4 | ·3,2 | ·3,2 | ·3,2/·3,2,4 | ·3,2 | ·3,2,4 | ·3,2 | ·3,2,4 | ·3,2,4 | ·3,2,4 |
| P17 | ·3e | ·3e | ·3e | ·3e | ·3e | ·3e | ·3e | ·3e | ·3e | ·3e | ·3e | ·3e | ·3e | ·3e | ·3e | ·3e | ·3e | ·3e | ·3e | ·3e | ·3e | ·3e | ·3e |
| P18 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4/·4 | W·4 | ·4 | W·4 | ·4 | ·4 | ·4 |
| P19 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4/·4 | W·4 | ·4 | W·4 | ·4 | ·4 | ·4 |
| P20 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2/·2,4 | W·2 | ·2,4 | W·2 | ·2,4 | ·2,4 | ·2,4 |
| P21 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2/·2,4 | W·2 | ·2,4 | W·2 | ·2,4 | ·2,4 | ·2,4 |
| P22 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2/·2,4 | W·2 | ·2,4 | W·2 | ·2,4 | ·2,4 | ·2,4 |
| P23 | D | D | ·6 | n | D | n | n | n | ·6 | D | D | D | D | D | D | D | D | D | n | n | n | n | n |
| P24 | D | ·6 | n | n | D | n | n | n | D | D | D | D | D | n | n | n | D | D | n | n | n | n | n |
| P25 | n | n | n | n | n | n | n | n | n | D | n | n | n | n | n | n | n | n | n | n | n | n | n |
| P26 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 |
| P27 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 |
| P28 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 |
| P29 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | D·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 |
| P30 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 |
| P31 | n | n | n | n | n | n | n | n | n | n | n | n | n | O | n | n | n | n | n | n | n | O | n |
| P32 | n | n | n | n | n | n | n | n | O | O | O | n | n | n | n | n | n | O | n | O | n | n | n |
| P33 | n | n | n | n | n | n | n | n | n | O | n | n | n | n | n | n | n | O | n | O | n | n | n |
| P34 | n | n | n | n | ·1 | n | n | n | n | ·1 | ·1 | D | n | n | n | n | D | n | n | n | n | n | n |
| P35 | n | n | n | n | ·1 | ·1 | ·1 | ·1 | O·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | O·1 | ·1 | ·1 | n | ·1 | n |
| P36 | ·4 | ·4 | ·4 | ·4 | ·4 | ·4 | ·4 | ·4 | ·4 | ·4 | ·4 | D | ·4 | ·4 | ·4 | ·4 | D | ·4 | ·4 | ·4 | ·4 | ·4 | D |
| P37 | ·4 | ·4 | ·4 | ·4 | D | ·4 | ·4 | ·4 | ·4 | ·4 | ·4 | ·4 | D | D | D | D | D | ·4 | ·4 | ·4 | ·4 | T | D |
| P38 | n | n | n | n | n | W | W | W | n | n | n | n | n | n | n | n | n | n | n | n | n | O | n |
| P39 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 |
| P40 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 |

Notes on the matrix:

- `n` in P7-P9 and P35 for symbols: internal per-token work and static per-cell reads; one intern_all or ordered
  render crossing per step. Measure at the enclosing service and by G1/G3.
- `n` in P7-P9 and P35 for table: table takes no instruments: it has no service, and its contract calls are timed
  at the implementer's points (`StorePoint`, outbound/store).
- `n` in P7-P9 and P35 for relations: every catalog call answers one element, so the crate takes no instruments and
  places no point; its once-per-file work is called and measured at its callers' points (execute, project, language,
  lint).
- `n` in P7-P9 and P35 for cli: no real adapter reaches the command line; its commands are measured at the SDK's
  and the engine crates' points and out of process.
- prof (outbound/profile, `ryo_profile`): `n` in P7-P9, P34 and P35, as it has no point (a point inside a tool would
  measure the measuring); `n` in P4, P5, P12, P23-P25, P31-P33 and P38, as it runs in no gate image and keeps nothing;
  `O` in P3 and P11, as its run-counters adapter produces the clock keys and `admission`; every per-crate measure
  comes from its own bench under every observer (M4), the two dhat tools from `ryo-profile-alloc`'s profile run, and
  the binary size and compile time (P39, P40) from the build profile over `ryo-profile` (M5).
- `n` in P23 for relations, ryoql, plan, programs, validate, sdk, cli, bm: once per request or per worker, not on the
  per-file
  path; their allocations are P21/P22. Symbols and screen run per file (`·6`). `n` in P24: the crate touches no cell
  (programs among them: it touches no cell and drafts no crossing test, programs brief.md item 3).
- P13 `T` comes from the five gate workloads (fastapi, dagster, hono, ripgrep, root) through the crate map. **root runs
  Tastemaker on its pinned Ryo** (benchmarks sheet section 1), so after the rebuild root measures none of the new crates
  until Tastemaker moves; cache (cold runs only), validate, cli, the six languages without a gate image, and the harness
  are
  `·4` (their own bench binary under Callgrind, and for cache a warm workload added to the profile set).
- lint, sdk, cli: their briefs name the G1 cell but carry no `PRICE_BY_CRATE` DONE WHEN command (the other 17 do);
  section 9.4
  adds it.
- P12, P14 `W`: the data exists (Callgrind traces, function level) and needs only the crate roll-up (M2).
- P17 `·3e`: environment-limited. This host's PMU events are unsupported; P15/P16 (simulated, deterministic) are the
  stand-ins here; P17 runs only where `perf stat -e cycles` is supported (O5).
- P29 corpus `D`: its brief's `strace -c` stat-family gate line (row 51); per crate needs the I/O shim (M3).

**Tally.** 39 measures. **Fully covered for every applicable crate today or as drafted: 8** (P3, P4, P5, P25,
P31, P32, P33, P38: all run-level counters and cells build 139 already produces). **Gaps: 31** (every per-crate
attribution, the in-process call measures, the process counters, build measures, and the bench per method). By crate:
no crate is covered on every measure today; after M1-M6 every applicable cell is covered (P17 only on a PMU host).

### 8.4 The mechanisms that close the gaps (each built once, every crate gets it)

| # | Mechanism | Closes | Cost when off | Owner crate | Built from |
|---|---|---|---|---|---|
| M1 | The injected instruments (domain/measure): every service takes `I: Instruments` through `new` and calls `enter`/`leave` at its typed points; the edges compose `InstrumentsOff::new()` (product, gate, every default build) or the real tools of ryo_profile (metered images, tools/profiler, an SDK user's `Linter::instrumented`); edge prints the METER rows from lines() | P7, P8, P9, P34, P35, and P11's per-worker part (points in the scheduler's job sets), P12's in-process part; at a point also P6 (samples markers), P13 (Callgrind collection), P15-P17 (hardware), P19 (heap snapshots), P21/P22 (allocations) | zero: the zero-sized Off returns Unmeasured or unit inline; G1 bounds measured instructions and G5 checks symbols | ryo_measure (contracts and Offs); ryo_profile (outbound/profile: every real tool, `InstrumentsRunCountersAdapter` included); each crate (its points) | the dormant ledger's 46 enter/leave call sites (the first points) and its columns; M18's `cpu-time` clock (a ryo_profile adapter) |
| M2 | Crate attribution of every observer: `benchmark-collector profile <target> --by-crate`; source file of each instruction, sample, heap site, allocator call and I/O call to its package (`cargo metadata` manifest dirs; `crate-map-from-moves.tsv` for build 139); one `by-crate.json` | P6, P12, P14, P15, P16, P20, P21, P22, P29, P30 per crate | zero: out of process | benchmarks (`tools/profile_tools`, `attribute/service.rs`; collector application `profile_by_crate`) | `price-root-split.py` `PRICE_BY_CRATE` (Callgrind by file and line, today), `price-callgraph.py` (edges), `price-malloc-calls.py` (allocator entry points), `price-heap.c` (stacks); the scripts' logic moves into the collector so Ryo, Tastemaker and Asymptote all get it (`benchmark-collector profile` is already their shared command) |
| M3 | Seal the system-allocator worker for external heap measurements. Collect native process and live-thread evidence from the measured worker itself. Four observers added to `profile_tools::Observer` (one enum, `lib.rs:39-47`): `CacheSim` (Cachegrind with `--cache-sim=yes --branch-sim=yes`), `Counters` (`perf stat` software events always; hardware events where supported, recorded `unsupported` otherwise), `Io` (an LD_PRELOAD shim beside `heap.so` over libc's open/read/write/stat family, recording count, bytes and the native return stack, as `price-heap.c` does for malloc), `OffCpu` (`perf sched` where tracepoints are permitted); and the launcher of `Native` reads `/proc/<pid>/{io,status}` at exit (direct child, waitid with WNOWAIT before reap); sample task/*/stat by TID while workers live and GNU time gains `%F %R %w %c` | P15, P16, P17, P26, P27, P28, P29, P30, P11 (per-thread CPU), P7 where permitted | zero: out of process | benchmarks (`tools/profile_tools`) | `Observer::{Native, Samples, Heap, Instructions}` and `price-heap.c`'s hook pattern |
| M4 | Use paired per-size reference comparisons with identical operations and workers at N and 4N. Collect build-only quantities with benchmark-collector build-profile --out DIR and join run/build evidence by library and measure. Every crate's benches as a profile target: `[[bench]]` divan targets per crate, one bench per public use case or service method, through the crate's public `new` (with `InstrumentsOff::new()`) and its `fixtures`, each at N and 4N printing `ns-per-element`, `ns-per-element-4n`, `growth-percent`; `benchmark-collector bench crate:<lib>` and `profile crate:<lib>` (builds with `cargo bench --no-run`, runs the binary under any observer); one Asymptote operation template `performance/{crate}` | P1, P2, P18, P19, P26, P27, P28 per crate; P13-P16, P20-P22 for crates no gate workload runs; P36, P37 | zero: separate binaries | each crate writes its bench file (inputs are crate-specific); the runner, template, lock family and observers are benchmarks' | the fillers bench's three measures (benchmarks G11), the corpus/scheduler/harness divan benches |
| M5 | Build profile: `benchmark-collector build-profile`: `cargo build --release --timings` (per-unit durations from the report's unit data), and `nm -S --size-sort -C` of each image grouped by crate path prefix | P39, P40 | zero: build-time only | benchmarks | none today |
| M6 | Allocation counts come from `dhat` (build 139's), never a hand-written allocator: `unsafe_code` is forbid. Each allocation test's binary declares `#[global_allocator] static ALLOC: dhat::Alloc = dhat::Alloc;` and reads `dhat::HeapStats::get().total_blocks` (`dhat = "=0.3.3"`, a dev-dependency); the allocations adapter in ryo_profile (outbound/profile) reads the image's dhat heap stats | P23 (symbols, screen), P24 (tree), and the allocation keys at every point | zero: installed only by a metered image's or a test's `#[global_allocator]` | each allocation test (its dhat allocator); ryo_profile (the allocations adapter that reads it) | PATTERN.md section 8 layer 4; lint's `tests/allocation.rs` (`blocks-per-file-beyond-parser`) |

Owner rules held: no mechanism adds a feature or a clock to an engine crate (the instruments are injected; M18's keys
keep build
139's names and meaning, read in the measuring images, section 1.7; M46 is dropped, O2); a point has at least two
dotted components. Only a language library uses its language-specific prefix;
engine points use their own crate prefix. No point names a rule; every public item is a newtype or an enum (no
`Option`, no bare primitive; `&'static str` sits inside
`PointName`).

## 9. Dependency injection and measurement

### 9.1 How a crate reports

| Channel | What it measures | What the crate writes | Zero when off because |
|---|---|---|---|
| A. The instruments at the crate's points | per point: calls, thread CPU, wall, self CPU, off-CPU, latency histogram (clock); allocations and bytes (allocations); rows in and out (counts); spans (trace); Callgrind collection, perf markers, heap snapshots, hardware counters (the other four) | one `I: Instruments` in each service's `new`; one `<Crate>Point` enum; `enter`/`leave` at each point | the product and gate compose `InstrumentsOff`: zero-sized service, inline enter returns Unmeasured, inline leave/outcome return unit |
| B. Out of process, by crate | instructions, call counts, samples, simulated cache and branch misses, heap sites, peak contribution, allocator calls and bytes, I/O calls and bytes | nothing | an observer wraps the process; a normal run has none |
| C. The crate's bench | per bench time at N and 4N, growth; and, under every observer, every process measure for the crate alone | `benches/performance.rs` (languages: their `provider` bench) through the public `new` and `fixtures` | a separate binary; never in a product build |
|  D. Build 139's run counters, moved as they are | `CHECK_SESSION live` keys, `HARNESS_STARTUP`, `UNANSWERED`, `ADMISSION_EPOCH`, `TM_ROUND_COUNTS`, `ryo::node_counters`, `ScanClocks` (M18) | what the drafts already carry (benchmarks decision 8, M18) | the counter keys are counts, printed by every image as build 139; the clock keys (`prep read_parse first second project assembly admission bound_proofs`, `worker_cpu`) come only from the run-counters adapter, so they carry a reading only in `ryo-profile` and the metered images and are zero in default and gate builds |

### 9.2 Where the numbers come out

- One run-counters kit per live session, cloned by workers. Charge `lint.lint.versions` even for an early continue;
  `lint.lint.decode` includes the completed-report clone. Only terminal `lint.lint.register` with outcome charged feeds
  project. Classify each callback by its own caller via scheduler.off_owner_job; charge off-owner spread.job and
  decode_chunk only in that callback. Signed admission subtracts six phases from worker_cpu. At each nonempty epoch
  publish the current session cumulative bound_proofs by replacement.
- Group METER by point, emitting library and tool. Map the static library prefix through the crate map (sdk to ryo);
  language.* belongs only to the shared contract.
- Metered images: the `*_metered` image writes its adapter's `lines()` itself, after the session report (F1,
  edges/sdk/spec.md section 9): one row per point and tool, `METER\t<point>\t<crate>\t<tool>\t<key>=<value>..` (the one
  METER row format: outbound/profile's
  `MeterLine`, `checks/profiling.py outputs`); the clock's keys `calls
  cpu_ns self_cpu_ns wall_ns off_cpu_ns p50_ns p90_ns p99_ns max_ns`, the allocations' `allocs alloc_bytes`, the counts'
  `calls rows_in rows_out`, the others' as their adapter documents. The plain image composes InstrumentsOff and prints
  no METER rows, so every gate image's stderr is build 139's. Per point they give runs (every enter), CPU and
  self CPU (`self_cpu_ns` is the old ledger's CPU), rows in and rows out; the old ledger's per-program split, its
  cached-read exclusion and its same-node nesting rule are not kept (domain/measure decision 6).
- Read measured phase values from CHECK_SESSION clocks, counts from CHECK_SESSION live and worker intervals from
  the five process samples.
- The command line: the `ryo` binary prints no timings (no `--timings`). The profiler package's `ryo-profile` and
  `ryo-profile-alloc` print their adapter's `lines()` to stderr after the run, the same METER rows, and for the run
  counters and `on` the `CHECK_SESSION clocks` line (`RunClocksPort::clocks`); they read no clock and keep no view of
  their own: the trace tool of `ryo_profile` writes build 139's Chrome trace to the file the binary names.
- `benchmark-collector profile <target> --by-crate --observers <list>` (target `image:<vec|vec_ts|vec_rust|tm|ryo>
  <workload>`
  or `crate:<lib>`), writing per observer its raw output and one `by-crate.json`:
  `{"target": .., "kinds": {"<kind>": {"<lib>": {"value": <number>, "unit": "<unit>"}}}}`, kinds named by the measure
  ids of section 2 (`P13-instructions`, ...).
- Asymptote: one operation template runs every crate's benches (`benchmark-collector bench crate:{crate}`), keyed
  `{ tool = "performance/{crate}", benchmark = "<bench>", measure = "ns-per-element" | "ns-per-element-4n" |
  "growth-percent" }`,
  the fillers lock shape of benchmarks G11, so one lock family holds every crate.

### 9.3 Enforcement

| Layer | What | New or changed |
|---|---|---|
| Compiler | every service's `new` names `I: Instruments`; the edges' compositions type-check with `InstrumentsOff` and with a real adapter | new |
| api.txt gate (A7) | every service's `new` line shows its `I: Instruments` (or `E::Instruments`); the crate's `<Crate>Point` and its `point` are on the listing | every listing |
| Tastemaker (tm-entries.md section 10) | `service-takes-instruments`, `instruments-composed-at-edge`, `measure-is-pure`, `no-local-timing`; `test-only-features` gains `idiomatic-sh-ryo-measure/fixtures` | five rules |
| Checks | `checks/profiling.py static` over every sheet set; `checks/profiling.py outputs` over the collector's output; `check-graph.py` with `measure` first in the domain order | new script; check-graph data |
| Gate | G5 (gate-nocopy.md): 0 real-tool symbols (`ryo_profile`, `idiomatic_sh_ryo_profile`, `profile_tools`, `InstrumentsRunCountersAdapter`, `RecordingInstruments`) in the default builds `tm`, `vec`, `vec_ts`, `vec_rust` and `ryo`; G6: an install of idiomatic-sh-ryo builds and installs `ryo` only and compiles no profiling tool crate (its normal dependency tree lists no idiomatic-sh-ryo-profile); `ryo-profile` is built from the repository's tools (`tools/profiler`); G1 (+0.2% instructions per crate against build 139) with `InstrumentsOff` | G5, G6 |

### 9.4 The PROFILE item every brief carries

```text
<n>. PROFILE (profiling.md; PATTERN.md section 9; REVIEW-CHECKLIST.md N)
   TAKES INSTRUMENTS: <every service and use case whose `new` takes `I: ryo_measure::Instruments` (or `E::Instruments`)>
   POINTS: <the crate's `<Crate>Point` variants, each `<Variant>` = `<crate>.<point>`, marked (per step) where it is crossed per step>
   NOT MEASURED AT A POINT: <each per-cell, per-row, per-element or per-token place, one per line, with why; measured out of process by crate>
   SWAPPABLE PARTS: <each part injected through `new` so an edge or a test can swap it (<crate>/spec.md section 9)>
   OWNS: <run-level measures by key, unchanged from build 139> | none
   BENCH: benches/performance.rs (divan, harness = false) through the crate's public `new` with `InstrumentsOff::new()` and its   //
          `fixtures`: <bench names>, each at N and 4N printing ns-per-element, ns-per-element-4n, growth-percent
   LANDING GATE: <one line per per-step point: "+0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff">   //
   MAY IMPORT gains: measure (idiomatic-sh-ryo-measure); dev: idiomatic-sh-ryo-measure with features ["fixtures"]
   DONE WHEN:
   cargo bench -p <package> --bench performance -- --sample-count 3   exits 0 and prints the three growth measures for each bench
   benchmark-collector profile crate:<lib> --by-crate --observers all --out /tmp/<lib>-profile   exits 0 and writes /tmp/<lib>-profile/by-crate.json
   python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py static <folder> && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py outputs /tmp/<lib>-profile --crate <lib>   prints nothing
```

Lint-path crates (P13 `T`) also carry, where missing (lint, sdk, cli): `for p in fastapi dagster hono ripgrep; do
PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price-root-split.py
"$(git rev-parse --short=9 HEAD)" || echo "BREACH $p"; done   prints a CRATE <lib> line within +0.2% for each and no
BREACH line`. Every DO NOT gains: "time, count or trace anything outside the injected instruments; import ryo_profile;
build a
tool inside the crate; put a point inside a per-cell, per-row, per-element or per-token loop".

**Values per crate.** Each crate's TAKES INSTRUMENTS, POINTS, NOT MEASURED AT A POINT, SWAPPABLE PARTS, its constructors
after and its landing-gate
lines are locked in `<crate>/spec.md section 9` (beads ryo-fmx3.1.13.23.4.166.1 to .23, written by read-only
researchers from build 139's code, with the dormant ledger's 48 call sites as the first points). Per crate, the specs
keep: OWNS (build 139's run-level keys: execute P3
`read_parse first second`, P25, P32, P33; project P3 `project`, P32 `visit_projects`; lint P3 `prep admission assembly`,
P5, P11 `worker_cpu`, P32, P33; screen P32 keys; cache P5, P31; corpus P29; scheduler P11; sdk P3, P4, P5, P32, P33; cli
P4; ryoql, plan, programs P38), the benches (table `tables/*`, `store_factory/open`; tree write and pre-order read;
symbols
`intern`, `find`, `freeze`, `seeded`; relations, operators `kernels`, `graphs` restored, ryoql, plan, programs, screen,
execute, project, language, store `facts` restored, cache `lint_store` restored, corpus `inventory_and_read`, scheduler
64
jobs, languages `provider` with python `fillers` registered (G11), lint, validate, sdk, cli one per command (O4),
measure
`off_probe`), and the extra tests rows (`tree_reads_cross_no_owned_cell`,
`intern_allocations_independent_of_n`,
`screen_allocations_independent_of_n`; benchmarks `by_crate_lists_every_crate`,
`observer_unsupported_is_recorded_not_numbered`, `metered_images_build`). Every crate's tests.tsv also gains
`<crate>_enters_every_point` (N42).

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| O1 | Profiling as its own crate | `ryo_measure` at the bottom of the graph; measured services use it, languages through the language re-export | Made | table and symbols have no normal measure dependency |
| O2 | build 139's step ledger (M46) | dropped, not moved: its per-operator and per-stage CPU, runs, rows in and rows out come from the instruments at the crates' points | Made | dormant at build 139 (owner: "what is ledger why would you need that"; "who calls it") |
| O3 | Allocation counts | allocation counts come from `dhat` (build 139's), never a hand-written allocator: `unsafe_code` is forbid | Made | the code's way (2a207464c:crates/ryo/Cargo.toml:80-81; core/src/outbound/scheduler/fixtures/fake.rs:53-55) |
| O4 | The command line's bench | restored as the cli's `performance` bench, run by the Asymptote template | Made | every crate has a bench |
| O5 | Hardware counters (P17) | recorded `unsupported` on this host; Cachegrind's simulated misses (P15, P16) stand in; P17 runs only where a PMU host exists | Made | this host's PMU is unsupported; no paid CI |
| O6 | A metered image family | `*_metered` images for the in-process measures, never used for a bar cell; bar images stay `InstrumentsOff` | Made | the gate measures the product as shipped |
| O7 | In-process measures on domain concepts crossed per request (ryoql, plan, programs, operators' prepare and run) | yes, through their points; tree and symbols carry no point inside their per-element and per-token calls | Made | measured where it is not per element |
| O9 | The product's instruments | `InstrumentsOff` in the product and every gate image, run counters included | Settled | owner: "we noop them when we dont want to measure" |
| O10 | Who turns the tools on | the caller: every real tool in `idiomatic-sh-ryo-profile` (`ryo_profile`, `crates/ryo/crates/outbound/idiomatic-sh-ryo-profile`); the SDK never depends on it | Settled | owner: "they can turn it on if they want sure but the default must not be that" |
| O11 | Turning a measurement on | a different adapter passed in, never a flag; the `ryo` binary has no `--timings`; build 139's views map to adapters (`tree` to `--tool clock`, `chrome` to `--tool trace`, `phases` to `--tool run_counters`) | Settled | owner: "i dont want flags. i want different adapters" |

## 11. Open items and not checked

- Each crate's points, swappable parts and constructors: locked per crate in each crate's spec.md section 9 by read-only
  researchers, applied by the per-crate pass; `profiling.py static` reports any crate not yet applied.
- The cost of each real tool at a point was not measured (no timed runs); a thread CPU read is a system call on Linux,
  so a
  per-step point costs more than a per-file one. It changes only the metered images.
- G1 bounds workload instructions and G5 checks plain-image symbols. Exact Off instruction equality is measured
  by the isolated probe in domain/measure/brief.md I11.
- Whether the build-139 images carry line tables good enough for P6/P20-P22 attribution: Callgrind's `fl=` lines work
  today (P13); perf and heaptrack symbolization through the same tables was not tried.
- `ryo::node_counters` is absent from the build-139 `vec` image (present in `tm`); the harness reads it in process, so
  no
  gate cell depends on the image carrying it. Not traced why the image lacks it.
- P11 uses scheduler.off_owner_job for callback CPU off each batch caller and scheduler.job for every callback.
  The collector also reads per-thread CPU at exit (M3).
