# Profiling: every crate measured every way, as a first-class part of the architecture

STATUS: drafted 29 Nov 2026, bead ryo-fmx3.1.13.23.4.166; not reviewed, not agreed. Read-only over the sheets (another
editor is revising them); this file is the only one written.

Owner, 29 Nov (verbatim):
- "every single crate needs to have profiling for every type of profiling set on it"
- "enumerate over the different things we can measure and ensure each of them are supported."
- "it must be a first class thing"
- "that must be added to your pass/fail rubric. a line item for each"

Governing rules: shared-capability-once (a capability is built once so every crate gets it with zero bespoke code), move
don't redesign (build 139's measurement mechanisms move as they are: M18 `ScanClocks`, M46 the step ledger), no language
or benchmark-rule concept in a Ryo crate (L1, L2), no `Option` and no bare primitive in a public signature (B1, B2), no
`dyn` and no per-cell crossing on a hot path (PATTERN.md sections 5 and 6), cost zero when off.

Sources read: `benchmarks/sheet.md` (whole), `PATTERN.md`, `REVIEW-CHECKLIST.md`, `mechanisms.md` M18 and M46,
`gate-nocopy.md`, `DECISIONS.md` (operators 9, benchmarks 1-9), every sheet's section 8 and IMPORTS/CROSSED lines, every
brief's measurement lines, every `tests.tsv` (allocation, crossing and bench rows counted), every `api.txt`'s USE CASES and
PORTS traits; product code at 2a207464c and f4ae3bd802 through git (`profile_tools/src/lib.rs`, `session/measure.rs`,
`session/entry.rs`, `bench_support.rs`, `lint_image/Cargo.toml`, `asymptote.toml`, the 61 lock files); the evidence
scripts (`price-line-run.py`, `price-root-split.py` `PRICE_BY_CRATE`, `price-malloc-calls.py`, `price-heap.c`,
`price-callgraph.py`, `gate-window.py`, `gate_rule.py`, `gate-compare.py`, `window-warm.py`, `quiet-nine.py`, `price.py`,
`gate-paths.conf`, `checks/crate-map-from-moves.tsv`). Probed on this host (no timing): `perf stat` hardware events,
sched tracepoints, `strace -k`, `/proc/self/io`; `strings` over the build-139 images in
`/workspaces/ryo-reference-images/2a207464c/`.

---

## 1. The design: measurement is a concept with its own contract, injected like the store

### 1.1 The rule (proposed PATTERN.md section 9, "Every interface is measurable")

1. Measurement is one concept with one crate, `ryo_measure` (`crates/ryo/crates/domain/idiomatic-sh-ryo-measure`), at
   the bottom of the graph: it imports no Ryo crate, and every crate may import it.
2. **Every interface is metered or says why not.** Every `pub trait` in an `interface.rs` carries exactly one of two
   attributes: `#[ryo_measure::metered]` when it is crossed per set, file, step, worker or request, or
   `#[ryo_measure::unmetered(<Reason>)]` with `Reason` one of `PerCell`, `PerElement`, `PerRow`, `PerToken`, `Lent`
   (lent within one call, never composed), `Measure` (the measuring interfaces themselves: `Meter`, `Profile`,
   `Outcome`). The reason is the trait's CROSSED line.
3. `#[metered]` generates, in the trait's own crate, one decorator impl:
   `impl<T: X, M: ryo_measure::Meter> X for ryo_measure::Metered<T, M>`. Each method opens one span named by the trait's
   path and the method (`module_path!()`, so the crate is in the name), with the implementer's
   `core::any::type_name::<T>()` (so `ryo_store` and each language show up as implementers), and records the call's
   outcome (`Ok`/`Err` of a `Result`; the variant of an answer enum that derives `ryo_measure::Outcome`). An associated
   type bounded by a metered trait and named in `#[metered(wrap(Store))]` is wrapped too, so a factory's products are
   metered (the worker's store from `StoreFactory`).
4. **Only edges choose the meter.** Every collaborator is already injected (PATTERN.md rule 3); the edges (SDK, command
   line, the harness) compose each one as `Wrap<T>`, where `type Wrap<T> = <ActiveMeter as Meter>::Wrap<T>`.
   `ActiveMeter` is `MeterOff` in every product and every gate image (`MeterOff::Wrap<T> = T`: the composition is
   exactly today's types, nothing wrapped, nothing added) and `MeterClock` only in the metered images (feature
   `metered` on the SDK and the command line, enabled only by the `lint_images` package's `metered` feature, which
   builds `vec_metered`, `vec_ts_metered`, `vec_rust_metered`). No engine crate has a feature; no engine method body calls
   a meter. The edges' entry functions (`Linter::new`, `Linter::lint`, `query::run`, `query::validate`, each command's
   run) open one root span each through the meter they composed.
5. **Every crate is measured out of process by crate.** Every observer's output (instructions, samples, heap sites,
   allocator calls, simulated cache and branch misses, I/O calls) is attributed to crates by one rule: the source file of
   the code (debug line tables) belongs to the package whose manifest directory holds it (`cargo metadata`); for build
   139's images, through `checks/crate-map-from-moves.tsv`. One command does it for every observer:
   `benchmark-collector profile <target> --by-crate`, writing `by-crate.json`.
6. **Every crate has a bench.** Each crate registers `[[bench]]` targets (divan, `harness = false`) that drive every
   metered method through the crate's own `fixtures`, each at N and 4N; Asymptote runs them all from one template, and
   `benchmark-collector profile crate:<lib>` runs any crate's bench binary under every observer, so every process-level
   measure exists per crate too.
7. **Proof per crate.** Section 5 (checklist N) holds each crate to every measure, one line each, and
   `checks/profiling.py` proves each crate appears in every per-crate measure's output.

### 1.2 The crate `ryo_measure` (draft listing)

Package `idiomatic-sh-ryo-measure`, library `ryo_measure`, spec `idiomatic.arch/domain@0.1.0`; its proc-macro sibling
`idiomatic-sh-ryo-measure-derive` (`crates/ryo/crates/domain/idiomatic-sh-ryo-measure/derive`, the serde/serde_derive
pattern) is re-exported, so a crate depends on one package. External: `cpu-time` (already execute's, build 139's
`thread_cpu`), `syn`/`quote`/`proc-macro2` in the derive only.

```
# USE CASES
pub trait ryo_measure::meter::interface::Meter: Send + Sync + Clone              the one meter contract
pub type ryo_measure::meter::interface::Meter::Start                              what enter hands leave (a ZST for MeterOff)
pub type ryo_measure::meter::interface::Meter::Wrap<T>                            T for MeterOff; Metered<T, Self> for MeterClock
pub fn ryo_measure::meter::interface::Meter::enter(&self, ryo_measure::meter::types::MeterPoint) -> Self::Start
pub fn ryo_measure::meter::interface::Meter::leave(&self, Self::Start, ryo_measure::meter::types::MeterOutcome)
pub fn ryo_measure::meter::interface::Meter::wrap<T>(&self, T) -> Self::Wrap<T>
pub fn ryo_measure::meter::interface::Meter::flush(&self) -> ryo_measure::meter::types::MeterLines
pub struct ryo_measure::meter::types::MeterPoint { pub path: ryo_measure::meter::types::MeterPath, pub implementer: ryo_measure::meter::types::ImplementerName }
pub struct ryo_measure::meter::types::MeterPath(pub &'static str)               "ryo_execute::inbound::use_cases::scan::interface::ScanUseCase::scan"
pub struct ryo_measure::meter::types::ImplementerName(pub &'static str)         type_name of the wrapped implementation
pub enum ryo_measure::meter::types::MeterOutcome { Done, Failed, Answered(ryo_measure::outcome::types::OutcomeName) }
pub struct ryo_measure::meter::types::MeterLines(pub Vec<ryo_measure::meter::types::MeterLine>)
pub struct ryo_measure::meter::types::MeterLine(pub Box<str>)                   one `METER\t..` row (section 1.4)
pub struct ryo_measure::meter::types::Unmetered                                   MeterOff's Start (zero-sized)
pub struct ryo_measure::meter::types::MeterStart { .. }                           MeterClock's Start (point, thread CPU, wall, allocations at enter)
pub trait ryo_measure::outcome::interface::Outcome                                an answer enum names its variant
pub fn ryo_measure::outcome::interface::Outcome::outcome(&self) -> ryo_measure::outcome::types::OutcomeName
pub struct ryo_measure::outcome::types::OutcomeName(pub &'static str)
pub struct ryo_measure::metered::value::Metered<T, M>                             the decorator (private fields inner, meter)
pub fn ryo_measure::metered::value::Metered::new(T, M) -> Self
pub macro ryo_measure::metered, ryo_measure::unmetered, derive ryo_measure::Outcome   (re-exported from the derive package)
# the step ledger, moved from operators (decision O2, section 7): build 139's `ryo_values::profile`, unchanged in
# behaviour and bytes; `ryo_table::RowCount` in its three calls becomes `LedgerRows` because this crate imports nothing
pub trait ryo_measure::profile::interface::Profile  (open, query, scope, enter, rows_in, leave, flush: operators/api.txt:371-378 as drafted)
pub struct ryo_measure::profile::types::LedgerRows(pub u64)                       [new: was ryo_table::RowCount]
  ... LedgerQuery, LedgerText, LedgerPhase, LedgerNode, LedgerKind, LedgerScope, LedgerStart, LedgerEntry::{Timing, Off},
      LedgerRun::{Ran, Cached}, LedgerLines, LedgerLine, ProfileError::AlreadyOpen   as operators/api.txt:379-398, path changed
# FACTORIES
pub fn ryo_measure::meter::service::MeterOff::new() -> Self                       the product's and every gate image's meter
pub fn ryo_measure::meter::service::MeterClock::new() -> Self                     the metered images' meter
pub fn ryo_measure::profile::service::ProfileService::new() -> Self               moved from operators
pub struct ryo_measure::allocation::service::CountingAllocator<A>                 GlobalAlloc over A; thread-local calls and bytes (moved: decision O3)
pub fn ryo_measure::allocation::service::CountingAllocator::new(A) -> Self
# fixtures (feature "fixtures", test-only-features)
pub struct ryo_measure::fixtures::RecordingMeter                                  records every enter/leave in order
pub fn ryo_measure::fixtures::contract::reports_every_method(&RecordingMeter, &[MeterPath])   every listed method entered once or more, every enter left
```

`table` implements `From<ryo_table::RowCount> for ryo_measure::LedgerRows` (table imports measure, never the reverse).
Second backend (PATTERN.md test 4, named, not built): a `TracingMeter` forwarding spans to `tracing`, so standard viewers
(tracing-chrome, tracing-flame) read the same points.

### 1.3 How a crate reports, by construction

| Channel | What it measures | What the crate writes | Zero when off because |
|---|---|---|---|
| A. Metered decorator (M1) | per method of every metered interface: calls, thread CPU, wall, self CPU (nested spans subtracted), off-CPU (wall less CPU), allocations and bytes (when the image installs `CountingAllocator`), a log2 latency histogram (p50, p90, p99, max), outcome counts | one attribute per trait; one `Outcome` derive per answer enum it returns | product and gate edges compose `MeterOff`, whose `Wrap<T> = T`: the decorator is never instantiated, so it is never monomorphized; the binary is the unwrapped composition |
| B. Out of process, by crate (M2, M3) | instructions, call counts, samples, simulated cache and branch misses, heap sites, peak contribution, allocator calls and bytes, I/O calls and bytes | nothing | an observer wraps the process; a normal run has none |
| C. The crate's bench (M4) | per method time at N and 4N, growth; and, run under every observer, every process measure (wall, CPU, RSS, faults, switches, migrations, I/O) for the crate alone | `benches/performance.rs` (languages: their `provider` bench) over its fixtures | a separate binary; never in a product build |
| D. Build 139's run counters, moved as they are | `CHECK_SESSION live` keys, `HARNESS_STARTUP`, `UNANSWERED`, `ADMISSION_EPOCH`, `TM_ROUND_COUNTS`, `ryo::node_counters`, the step ledger, `ScanClocks` (M18, every build, as build 139) | what the drafts already carry (benchmarks decision 8, M18, M46) | as build 139: the gate compares against it, so moving them changes nothing |

The hot path: `Metered<T, M>` is a generic struct (form A of PATTERN.md section 7), never `dyn`; it wraps `Arc<dyn Port>`
at the edge by coercion, as the port already is. No per-cell, per-element, per-row or per-token interface is metered
(rule 2), so a metered image adds spans only at the crossings PATTERN.md section 5.2 already counts. `MeterClock`
accumulates per thread into a fixed table keyed by the `&'static` path's address (one allocation per point per thread, at
the first call), no lock per span; threads register once with the meter's registry; `flush` merges. Its own cost is
reported: the `ryo_measure` bench measures one span, and the METER lines carry the span count, so self time can be
corrected.

### 1.4 Where the numbers come out

- Metered images: `print_measurement` (SDK, `bench-hooks`) prints, after the build-139 lines unchanged, one line per
  point: `METER\t<path>\t<implementer>\tcalls=\tcpu_ns=\tself_cpu_ns=\twall_ns=\toff_cpu_ns=\tallocs=\talloc_bytes=\tp50_ns=\tp90_ns=\tp99_ns=\tmax_ns=\toutcomes=<name>:<n>,..`.
  With `MeterOff`, `flush` is empty and nothing is printed, so every gate image's stderr is build 139's.
- `benchmark-collector profile <target> --by-crate --observers <list>` (target `image:<vec|vec_ts|vec_rust|tm|ryo> <workload>`
  or `crate:<lib>`), writing per observer its raw output and one `by-crate.json`:
  `{"target": .., "kinds": {"<kind>": {"<lib>": {"value": <number>, "unit": "<unit>"}}}}`, kinds named by the measure
  ids of section 2 (`P13-instructions`, ...).
- Asymptote: one operation template runs every crate's benches (`benchmark-collector bench crate:{crate}`), keyed
  `{ tool = "performance/{crate}", benchmark = "<bench>", measure = "ns-per-element" | "ns-per-element-4n" | "growth-percent" }`,
  the fillers lock shape of benchmarks G11, so one lock family holds every crate.

### 1.5 Enforcement

| Layer | What | New or changed |
|---|---|---|
| Compiler | `#[metered]` refuses a trait it cannot decorate; the edges' `Wrap<T>` alias type-checks the composition both ways (`cargo check -p idiomatic-sh-ryo-sdk` with and without `metered`) | new |
| api.txt gate (A7) | each metered trait's generated impl line is in the crate's listing | every listing gains one line per metered trait |
| Tastemaker | `interface-measured`: every `pub trait` in `interface.rs` has exactly one of `#[ryo_measure::metered]`, `#[ryo_measure::unmetered(..)]`. `meter-at-edge`: `MeterClock`, `MeterOff`, `Metered::new`, `Meter::{enter, leave, wrap, flush}` only in `crates/edges/*`, `tools/*`, `ryo_measure`. `no-meter-per-cell`: no `#[metered]` on a trait whose methods are listed per-cell readers (`TableRead`, `ColumnRead`, `TreeRead`, `Intern`, `Lookup`, `Compare`, `Cells`, `RowWriter`). `test-only-features` gains `RecordingMeter`. `idiomatic.arch/crate` requires `benches/` with at least one `[[bench]]` | four rules (one extended) |
| Checks | `checks/profiling.py static` (section 6) over every sheet; `checks/profiling.py outputs` over the collector's output; `check-graph.py` with `measure` in every IMPORTS line | new script; check-graph data |
| Gate | G4 extended: 0 symbols matching `Metered|MeterClock|RecordingMeter|CountingAllocator` in `tm`, `vec`, `vec_ts`, `vec_rust` and the release `ryo`; G1 (+0.2% instructions per crate against build 139) holds on the gate images | G4 extended |

### 1.6 What this changes in other sheets (for the editor; not done here)

Every sheet: IMPORTS gains `measure`; api.txt gains one generated impl line per metered trait; brief gains section 9
(section 6 here); tests.tsv gains one row per metered trait. operators: `profile/` leaves for `ryo_measure` (decision
O2); programs, execute, project: `LoadEnv::Profile`, `ScanEnv::Profile`, `CrossFileEnv::Profile` bound by
`ryo_measure::Profile`. table/lint: `CountingAllocator` moves to `ryo_measure` (decision O3). outbound/language:
`LanguageConnection::metered(self, &M) -> LanguageConnection` wraps the connection's engines (`WalkEngine`,
`FactSource`, `ProjectEngine`) so all nine languages are metered with no line in a language crate. SDK and command line:
feature `metered`, the `Wrap<T>` alias in every composition, root spans in the entry functions. benchmarks: the collector's
`--by-crate`, four observers (M3), the `crate:` target, the Asymptote template, the metered image set. `dataflow.dot`:
the `ryo_measure` node, a `calls` edge from each edge to `Meter`, `implements` edges for `MeterOff`/`MeterClock`.

---

## 2. Every measurable: inventory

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
| P7 | time | Off-CPU time per crate (lock waits, I/O waits, idle) | none; M1 (span wall less thread CPU); `perf sched` where tracepoints are permitted (not here: `perf_event_paranoid=2`, sched tracepoints refused) | ns | no | crate | ryo_measure (M1) |
| P8 | time | Use-case call time per method: calls, thread CPU, wall, self CPU | none (main's `NodeCounters` per operator only, private) | calls, ns | no | crate | ryo_measure (M1) |
| P9 | time | Latency distribution per method: p50, p90, p99, max | none | ns | no | crate | ryo_measure (M1) |
| P10 | time | Per-step CPU ledger (STEP-COSTS: per operator and stage, runs, input and output rows) | `ryo_values::profile` (`configure`/`enter`/`leave`, `values/src/profile.rs:83-135`); drafted `ryo_operators::Profile` (M46), lines returned through `LintRound.ledger`, written by the SDK | CPU-s, rows | yes | run | operators (moves to ryo_measure, O2) |
| P11 | time | Thread utilisation: busy CPU per worker over wall | `CHECK_SESSION` `admission` (worker CPU less phases); `quiet-nine.py` `cpu_over_wall` | ratio | partial (aggregate only) | run | scheduler |
| P12 | time | Start-up split by crate | none (start-up cells are whole run) | Ir, ns | no | crate | benchmarks (M2 over the zero-file workload) |
| P13 | instructions | Instructions per crate, exclusive | Callgrind (`price-line-run.py ... cg`), `price-root-split.py` `PRICE_BY_CRATE=1` through `crate-map-from-moves.tsv` (G1, +0.2%) | Ir | yes for the code the five workloads run | crate | benchmarks |
| P14 | instructions | Instructions inclusive per crate and per interface method; call counts | `price-callgraph.py` (function-level self, inclusive, edges) | Ir, calls | function level only | crate | benchmarks (M2) |
| P15 | microarch | Simulated cache misses (I1, D1, LL) per crate | Cachegrind `--cache-sim=yes` (today `profile_tools` passes `--cache-sim=no`) | misses | no | crate | benchmarks (M3) |
| P16 | microarch | Simulated branch mispredictions per crate | Cachegrind `--branch-sim=yes` (today `--branch-sim=no`) | mispredicts | no | crate | benchmarks (M3) |
| P17 | microarch | Hardware cycles, IPC, cache and branch misses (PMU) | `perf stat -e cycles,instructions,...` | cycles, ratio | no; **not supported on this host** (`perf stat`: `<not supported>` for all four) | run, crate | benchmarks (M3, on a PMU host) |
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
| P34 | counters | Rows and cells per step and per fill | the ledger's `operator` rows (runs, input, output); the provider bench's elements | rows, cells | yes (ledger) | run | operators; languages |
| P35 | counters | Outcome rates per method (ok/refused; found/missing in the kept store; the screen's answers; unreadable files) | partial: `UNANSWERED` reasons, screen counters in `CHECK_SESSION`; no kept-store hit rate | count, ratio | partial | crate | ryo_measure (M1 outcomes) |
| P36 | growth | ns per element at N and 4N, growth percent | provider benches (go registered at the tip; python `fillers` unregistered, no lock: benchmarks G11) | ns, % | go only | crate | each crate (M4) |
| P37 | micro | Micro-bench per metered method | divan: harness `engine evidence execution linter`; core `corpus scheduler` (scheduler does not build at the tip); empty mains in `query_language`, `sdk`; main's operators `kernels graphs`, `facts`, `lint_store` gone at the tip | ns | partial | crate | each crate (M4) |
| P38 | micro | Per-rule compile and case times | `bench-verify/<lang>/<linter>` (Asymptote `compile-ms` 1,742, `max-case-ms` 1,745, `total-ms` 1,744 entries) | ms | yes | run | benchmarks |
| P39 | build | Binary size per crate in each image | none (`cargo-bloat` not installed); `nm -S --size-sort -C` grouped by crate path | bytes | no | crate | benchmarks (M5) |
| P40 | build | Compile time per crate | none (`compile-ms` above is RyoQL compile, not cargo) | s | no | crate | benchmarks (M5) |

**40 measures.** Not listed, on purpose: parity and the three scores (correctness, not performance; held by the gate's
identity step); output bytes (a correctness check in `window-warm.py`).

## 3. Coverage matrix: measure x crate

Codes: `T` today per crate (build 139's code of this crate, through the crate map) and kept by the drafts; `D` per crate
after the rebuild as drafted (a brief or tests.tsv line), not today; `O` this crate produces the run-level figure;
`W` today only inside a whole-run total; `n` not applicable (note); `·k` a gap, closed by mechanism Mk of section 4
(a cell with `·` is not covered until Mk lands). Columns: tab tree sym rel ops rql plan prog (domain) | scr exe proj
(application) | lang store cache corp sched (outbound) | L9 (the nine languages) | lint val (inbound) | sdk cli (edges) |
bm (tools/benchmarks). L9 `x/y`: python, typescript, rust first, then the other six.

| Id | tab | tree | sym | rel | ops | rql | plan | prog | scr | exe | proj | lang | store | cache | corp | sched | L9 | lint | val | sdk | cli | bm |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| P1 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4/·4 | W·4 | ·4 | W·4 | ·4 | ·4 |
| P2 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4/·4 | W·4 | ·4 | W·4 | ·4 | ·4 |
| P3 | n | n | n | n | n | n | n | n | n | O | O | n | n | n | n | n | n | O | n | O | n | n |
| P4 | n | n | n | n | n | n | n | n | n | n | n | n | n | n | n | n | n | n | n | O | D | O |
| P5 | n | n | n | n | n | n | n | n | n | n | n | n | n | O | n | n | n | O | n | O | n | O |
| P6 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2/·2,4 | W·2 | ·2,4 | W·2 | ·2,4 | ·2,4 |
| P7 | ·1 | n | n | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 |
| P8 | ·1 | n | n | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 |
| P9 | ·1 | n | n | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 |
| P10 | n | n | n | n | O | n | n | O | n | O | O | n | n | n | n | n | n | O | n | O | n | n |
| P11 | n | n | n | n | n | n | n | n | n | n | n | n | n | n | n | W·3 | n | O | n | n | n | n |
| P12 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | n | W·2 | W·2 | n | n | W·2 | W·2 | W·2 | n | W·2 | W·2 | n |
| P13 | T | T | T | T | T | T | T | T | T | T | T | T | T | ·4 | T | T | T/·4 | T | ·4 | T | ·4 | ·4 |
| P14 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | ·2,4 | W·2 | W·2 | W·2/·2,4 | W·2 | ·2,4 | W·2 | ·2,4 | ·2,4 |
| P15 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2,4 | ·3,2 | ·3,2 | ·3,2/·3,2,4 | ·3,2 | ·3,2,4 | ·3,2 | ·3,2,4 | ·3,2,4 |
| P16 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2,4 | ·3,2 | ·3,2 | ·3,2/·3,2,4 | ·3,2 | ·3,2,4 | ·3,2 | ·3,2,4 | ·3,2,4 |
| P17 | ·3e | ·3e | ·3e | ·3e | ·3e | ·3e | ·3e | ·3e | ·3e | ·3e | ·3e | ·3e | ·3e | ·3e | ·3e | ·3e | ·3e | ·3e | ·3e | ·3e | ·3e | ·3e |
| P18 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4/·4 | W·4 | ·4 | W·4 | ·4 | ·4 |
| P19 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4 | W·4/·4 | W·4 | ·4 | W·4 | ·4 | ·4 |
| P20 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2/·2,4 | W·2 | ·2,4 | W·2 | ·2,4 | ·2,4 |
| P21 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2/·2,4 | W·2 | ·2,4 | W·2 | ·2,4 | ·2,4 |
| P22 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2 | W·2/·2,4 | W·2 | ·2,4 | W·2 | ·2,4 | ·2,4 |
| P23 | D | D | ·6 | n | D | n | n | n | ·6 | D | D | D | D | D | D | D | D | D | n | n | n | n |
| P24 | D | ·6 | n | n | D | n | n | D | D | D | D | D | D | n | n | n | D | D | n | n | n | n |
| P25 | n | n | n | n | n | n | n | n | n | D | n | n | n | n | n | n | n | n | n | n | n | n |
| P26 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 |
| P27 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 |
| P28 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 |
| P29 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | D·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 |
| P30 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 |
| P31 | n | n | n | n | n | n | n | n | n | n | n | n | n | O | n | n | n | n | n | n | n | O |
| P32 | n | n | n | n | n | n | n | n | O | O | O | n | n | n | n | n | n | O | n | O | n | n |
| P33 | n | n | n | n | n | n | n | n | n | O | n | n | n | n | n | n | n | O | n | O | n | n |
| P34 | n | n | n | n | O | n | n | n | n | O | O | D | n | n | n | n | D | n | n | n | n | n |
| P35 | ·1 | n | n | ·1 | ·1 | ·1 | ·1 | ·1 | O·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | O·1 | ·1 | ·1 | ·1 | ·1 |
| P36 | ·4 | ·4 | ·4 | ·4 | ·4 | ·4 | ·4 | ·4 | ·4 | ·4 | ·4 | D | ·4 | ·4 | ·4 | ·4 | D | ·4 | ·4 | ·4 | ·4 | ·4 |
| P37 | ·4 | ·4 | ·4 | ·4 | D | ·4 | ·4 | ·4 | ·4 | ·4 | ·4 | ·4 | D | D | D | D | D | ·4 | ·4 | ·4 | ·4 | T |
| P38 | n | n | n | n | n | W | W | W | n | n | n | n | n | n | n | n | n | n | n | n | n | O |
| P39 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 |
| P40 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 |

Notes on the matrix:
- `n` in P7-P9 and P35 for tree and symbols: every interface of both is crossed per element or per token (`TreeRead`,
  `TreeWrite`, `Locate`; `Intern`, `Lookup`; their CROSSED line is "per cell"), so rule 2 forbids a span; their time is
  P6 and P13 by crate, at native speed. Off-CPU (P7) is zero for them by PATTERN.md (no I/O, no lock in a domain crate).
- `n` in P23 for relations, ryoql, plan, programs, validate, sdk, cli, bm: once per request or per worker, not on the per-file
  path; their allocations are P21/P22. Symbols and screen run per file (`·6`). `n` in P24: the crate touches no cell.
- P13 `T` comes from the five gate workloads (fastapi, dagster, hono, ripgrep, root) through the crate map. **root runs
  Tastemaker on its pinned Ryo** (benchmarks sheet section 1), so after the rebuild root measures none of the new crates
  until Tastemaker moves; cache (cold runs only), validate, cli, the six languages without a gate image, and the harness are
  `·4` (their own bench binary under Callgrind, and for cache a warm workload added to the profile set).
- lint, sdk, cli: their briefs name the G1 cell but carry no `PRICE_BY_CRATE` DONE WHEN command (the other 17 do); section 6
  adds it.
- P12, P14 `W`: the data exists (Callgrind traces, function level) and needs only the crate roll-up (M2).
- P17 `·3e`: environment-limited. This host's PMU events are unsupported; P15/P16 (simulated, deterministic) are the
  stand-ins here; P17 runs only where `perf stat -e cycles` is supported (decision O5).
- P29 corpus `D`: its brief's `strace -c` stat-family gate line (row 51); per crate needs the I/O shim (M3).

**Tally.** 40 measures. **Fully covered for every applicable crate today or as drafted: 10** (P3, P4, P5, P10, P25,
P31, P32, P33, P34, P38: all run-level counters and cells build 139 already produces). **Gaps: 30** (every per-crate
attribution, the in-process call measures, the process counters, build measures, and the bench per method). By crate:
no crate is covered on every measure today; after M1-M6 every applicable cell is covered (P17 only on a PMU host).

## 4. The mechanisms that close the gaps (each built once, every crate gets it)

| # | Mechanism | Closes | Cost when off | Owner crate | Built from |
|---|---|---|---|---|---|
| M1 | `ryo_measure`: the `Meter` contract, `#[metered]` decorator, `Outcome` derive, `MeterOff`/`MeterClock`, `RecordingMeter`; edges compose `Wrap<T>`; METER lines through `print_measurement` | P7, P8, P9, P35, and P11's per-worker part (span on `SchedulerPort`'s job set with per-thread registry), P12's in-process part | zero: `MeterOff::Wrap<T> = T`, no feature in any engine crate, decorator never monomorphized; G1 and the extended G4 prove it on every gate image | ryo_measure (new); edges compose | M18's `cpu-time` clock, M46's thread-local ledger pattern (accumulate per thread, flush lines, the edge writes) |
| M2 | Crate attribution of every observer: `benchmark-collector profile <target> --by-crate`; source file of each instruction, sample, heap site, allocator call and I/O call to its package (`cargo metadata` manifest dirs; `crate-map-from-moves.tsv` for build 139); one `by-crate.json` | P6, P12, P14, P15, P16, P20, P21, P22, P29, P30 per crate | zero: out of process | benchmarks (`tools/profile_tools`, `attribute/service.rs`; collector application `profile_by_crate`) | `price-root-split.py` `PRICE_BY_CRATE` (Callgrind by file and line, today), `price-callgraph.py` (edges), `price-malloc-calls.py` (allocator entry points), `price-heap.c` (stacks); the scripts' logic moves into the collector so Ryo, Tastemaker and Asymptote all get it (`benchmark-collector profile` is already their shared command) |
| M3 | Four observers added to `profile_tools::Observer` (one enum, `lib.rs:39-47`): `CacheSim` (Cachegrind with `--cache-sim=yes --branch-sim=yes`), `Counters` (`perf stat` software events always; hardware events where supported, recorded `unsupported` otherwise), `Io` (an LD_PRELOAD shim beside `heap.so` over libc's open/read/write/stat family, recording count, bytes and the native return stack, as `price-heap.c` does for malloc), `OffCpu` (`perf sched` where tracepoints are permitted); and the launcher of `Native` reads `/proc/<pid>/{io,status}` and every `/proc/<pid>/task/*/stat` at exit (`waitid` with `WNOWAIT`, then reap) and GNU time gains `%F %R %w %c` | P15, P16, P17, P26, P27, P28, P29, P30, P11 (per-thread CPU), P7 where permitted | zero: out of process | benchmarks (`tools/profile_tools`) | `Observer::{Native, Samples, Heap, Instructions}` and `price-heap.c`'s hook pattern |
| M4 | Every crate's benches as a profile target: `[[bench]]` divan targets per crate, one bench per metered method over the crate's `fixtures`, each at N and 4N printing `ns-per-element`, `ns-per-element-4n`, `growth-percent`; `benchmark-collector bench crate:<lib>` and `profile crate:<lib>` (builds with `cargo bench --no-run`, runs the binary under any observer); one Asymptote operation template `performance/{crate}` | P1, P2, P18, P19, P26, P27, P28 per crate; P13-P16, P20-P22 for crates no gate workload runs; P36, P37 | zero: separate binaries | each crate writes its bench file (inputs are crate-specific); the runner, template, lock family and observers are benchmarks' | the fillers bench's three measures (benchmarks G11), the corpus/scheduler/harness divan benches |
| M5 | Build profile: `benchmark-collector build-profile`: `cargo build --release --timings` (per-unit durations from the report's unit data), and `nm -S --size-sort -C` of each image grouped by crate path prefix | P39, P40 | zero: build-time only | benchmarks | none today |
| M6 | One counting allocator for every contract test and the metered images: `ryo_measure::CountingAllocator<A>` (moved from the test fixtures that hold it today, G4's `CountingAllocator`); table's `Crossings` stay table's (they count table reads) | P23 (symbols, screen), P24 (tree), and P8's allocation columns | zero: test-only, or installed only by the metered images' `#[global_allocator]` | ryo_measure | PATTERN.md section 8 layer 4; lint's `tests/allocation.rs` (`blocks-per-file-beyond-parser`) |

Owner rules held: no mechanism adds a feature, a branch or a clock to an engine crate (M18 and M46 stay as build 139 has
them); no point name or report names a language or a rule (point names are module paths; a language crate's own paths
are inside `languages/`, which L1 allows; no rule id is ever a point); every public item above is a newtype or an enum (no
`Option`, no bare primitive; `&'static str` sits inside a newtype, as `LedgerPhase` does).

## 5. Draft REVIEW-CHECKLIST section N (one line per measure, then the contract)

```
## N. Profiling (owner, 29 Nov: "every single crate needs to have profiling for every type of profiling set on it"; "it must be a first class thing"; "that must be added to your pass/fail rubric. a line item for each")
```

"The crate's profile" below is `benchmark-collector profile crate:<lib> --by-crate --observers all` (its bench binary);
"the run profile" is the same command over the gate workloads (`image:vec fastapi`, `image:vec dagster`,
`image:vec_ts hono`, `image:vec_rust ripgrep`, and the zero-file request of each). A line marked "where applicable"
passes with `n` when section 3's matrix gives `n` for the crate and its note's reason holds.

| # | Check | How |
|---|---|---|
| N1 | Wall time: the crate's profile reports `P1-wall` for the crate's lib; for a crate on the lint path, the gate cells `wall1`, `wall10` hold at build 139 or better beyond NF | Script: `profiling.py outputs` + `gate-compare.py` |
| N2 | CPU time: the crate's profile reports `P2-cpu`; lint-path crates: `cpu1`, `cpu10` hold beyond NF | Script: `profiling.py outputs` + `gate-compare.py` |
| N3 | Phase clocks: where the crate produces one of `prep read_parse first second project assembly admission`, it is printed under its build-139 name and meaning (benchmarks decision 8, M18) | Read: brief OWNS line against `CHECK_SESSION` (full.py's seven-stage assertion runs) |
| N4 | Start-up: where the crate owns start-up (sdk, cli, the images), `startup_wall`, `startup_cpu`, `startup_rss` hold beyond NF and `HARNESS_STARTUP` keeps its three keys | Script: `gate-compare.py` |
| N5 | Warm and one edit: where the crate owns them (cache, lint, sdk, images), `warm_cpu warm_wall edit_cpu edit_wall` hold beyond NF | Script: `gate-compare.py` |
| N6 | CPU samples: the crate's lib appears in `P6-samples` of the run profile (lint-path crates) or of the crate's profile (others), with a non-zero count | Script: `profiling.py outputs` |
| N7 | Off-CPU: every metered method of the crate has `off_cpu_ns` in the METER lines of the metered run (where applicable) | Script: `profiling.py outputs` |
| N8 | Use-case call time: every metered method of the crate has a METER line with `calls cpu_ns self_cpu_ns wall_ns` in the metered run or the crate's metered bench | Script: `profiling.py outputs` |
| N9 | Latency distribution: the same METER lines carry `p50_ns p90_ns p99_ns max_ns` | Script: `profiling.py outputs` |
| N10 | Step ledger: where the crate times steps or stages (operators, programs, execute, project) it does so through `ryo_measure::Profile` injected through its `new`/Env, and the ledger's lines are byte-identical to build 139's for the same run | Read + Script: ledger diff on fastapi |
| N11 | Thread utilisation: where the crate runs workers (scheduler), the run profile reports per-thread CPU and `P11-utilisation` | Script: `profiling.py outputs` |
| N12 | Start-up by crate: the crate's lib appears in `P12-startup-ir` of the zero-file run profile (where applicable) | Script: `profiling.py outputs` |
| N13 | Instructions: the crate's lib appears in `P13-instructions` (run profile, else crate's profile); on the gate workloads its exclusive Ir is within +0.2% of build 139's mapped functions (G1), and its brief's DONE WHEN carries the `PRICE_BY_CRATE=1` command | Script: `price-root-split.py` + `profiling.py static` |
| N14 | Inclusive instructions and calls: the crate's lib and each of its metered methods appear in `P14-inclusive` with call counts | Script: `profiling.py outputs` |
| N15 | Simulated cache misses: the crate's lib appears in `P15-cache-misses` (I1, D1, LL) | Script: `profiling.py outputs` |
| N16 | Simulated branch mispredictions: the crate's lib appears in `P16-branch-misses` | Script: `profiling.py outputs` |
| N17 | Hardware counters: on a host where `perf stat -e cycles` is supported, the crate's profile reports cycles and IPC; elsewhere the profile records `unsupported` for P17 and never a number | Script: `profiling.py outputs` |
| N18 | Peak RSS: the crate's profile reports `P18-peak-rss`; lint-path crates: `rss1`, `rss10` reported (info) | Script: `profiling.py outputs` |
| N19 | Peak heap: the crate's profile reports `P19-peak-heap`; lint-path crates: `heap1`, `heap10` hold beyond NF (G2) | Script: `profiling.py outputs` + `gate-compare.py` |
| N20 | Heap at peak by crate: the crate's lib appears in `P20-heap-at-peak` | Script: `profiling.py outputs` |
| N21 | Allocator calls by crate: the crate's lib appears in `P21-alloc-calls`; on the gate workloads the total holds within +0.5% (G3) | Script: `profiling.py outputs` + `price-malloc-calls.py` |
| N22 | Allocated bytes by crate: the crate's lib appears in `P22-alloc-bytes` | Script: `profiling.py outputs` |
| N23 | Allocations independent of N: where the crate is on the per-file path, tests.tsv names an allocation test over `ryo_measure::CountingAllocator` that holds the per-file count constant at N and 4N | Read: tests.tsv |
| N24 | Cell crossings: where the crate touches cells, tests.tsv names a crossing test proving `owned_cell` 0 and reads in place | Read: tests.tsv |
| N25 | Retained bytes: where the crate keeps answers past the run (execute, store), the retained-bytes figure (row 18) is a DONE WHEN line with its bar | Read: brief |
| N26 | Page faults: the crate's profile reports minor and major faults | Script: `profiling.py outputs` |
| N27 | Context switches: the crate's profile reports voluntary and involuntary switches | Script: `profiling.py outputs` |
| N28 | CPU migrations: the crate's profile reports migrations | Script: `profiling.py outputs` |
| N29 | System calls by crate: the crate's lib appears in `P29-syscalls` with its count by kind; a domain or application crate's count is 0 (no I/O) | Script: `profiling.py outputs` |
| N30 | File bytes by crate: the crate's lib appears in `P30-io-bytes`; 0 for a crate that does no I/O | Script: `profiling.py outputs` |
| N31 | Kept-store size: where the crate keeps records (cache), the `store` cell holds beyond NF and Asymptote `store-bytes`, `store-files` are seeded | Script: `gate-compare.py` |
| N32 | Session counters: every `CHECK_SESSION live`, `UNANSWERED`, `ADMISSION_EPOCH`, `TM_ROUND_COUNTS` key the crate feeds is still printed with build 139's name and meaning (G2) | Read + process-contract smoke test (benchmarks sheet section 6 (1)) |
| N33 | Node counters: where the crate counts node runs (execute, lint, sdk), `ryo::node_counters` `run` with `runs`, `nodes` is emitted | Read |
| N34 | Rows and cells: where the crate makes rows per step or per fill (operators, execute, project, language, languages), the ledger or the provider bench reports them | Read |
| N35 | Outcomes: every metered method returning a `Result` records Done/Failed, and every answer enum a metered method returns derives `ryo_measure::Outcome`, so its variant counts appear in METER `outcomes=` | Script: `profiling.py static` + `outputs` |
| N36 | Growth: each of the crate's benches runs at N and 4N and prints `ns-per-element`, `ns-per-element-4n`, `growth-percent`, held by `performance/<crate>` lock entries | Script: `profiling.py static` + Asymptote |
| N37 | Micro-bench: the crate registers `[[bench]]` targets whose benches cover every metered method (bench name = the method's path tail), inputs only from the crate's `fixtures` | Script: `profiling.py static` |
| N38 | Per-rule compile and case times: where the crate compiles rules (ryoql, plan, programs), `bench-verify` `compile-ms`, `max-case-ms`, `total-ms` still run | Read: benchmarks sheet |
| N39 | Binary size: the crate's lib appears in `P39-binary-bytes` of the build profile of every image that links it | Script: `profiling.py outputs` |
| N40 | Compile time: the crate appears in `P40-compile-s` of the build profile | Script: `profiling.py outputs` |
| N41 | The crate reports through the contract: it depends on `ryo_measure`; every `pub trait` in an `interface.rs` carries exactly one of `#[ryo_measure::metered]`, `#[ryo_measure::unmetered(<Reason>)]`, and the brief's METERED and UNMETERED lines name exactly those traits | Tastemaker `interface-measured` + Script: `profiling.py static` |
| N42 | Each metered trait's generated `impl<T: X, M: ryo_measure::Meter> X for ryo_measure::Metered<T, M>` is on the crate's listing (api.txt) and in the built listing | Script: `listing-diff.py` |
| N43 | Nothing per cell is metered: no `#[metered]` on a trait crossed per cell, element, row or token, and the decorator adds no `dyn` | Tastemaker `no-meter-per-cell` + Read |
| N44 | Only edges choose and call the meter: no `MeterClock`, `MeterOff`, `Metered::new` or `Meter::{enter, leave, wrap, flush}` outside `crates/edges/*`, `tools/*` and `ryo_measure`; no engine crate has a feature for measurement | Tastemaker `meter-at-edge` + Script: `profiling.py static` |
| N45 | Zero cost when off: the four gate images and the release `ryo` hold 0 symbols matching `Metered|MeterClock|RecordingMeter|CountingAllocator`, their stderr has no METER line, and G1 holds | Script: extended G4 (`nm`) + `price-root-split.py` |
| N46 | Fixtures: tests.tsv has, per metered trait, `metered_<trait_snake>_reports_every_method` (the crate's fixture wrapped in `Metered<_, RecordingMeter>`, the trait's contract cases run, `ryo_measure::fixtures::contract::reports_every_method` passes) | Script: `profiling.py static` |
| N47 | The work order states it: brief.md has section `9. PROFILE` with METERED, UNMETERED, OWNS, BENCH, MAY IMPORT (`measure`) and its three DONE WHEN commands, each with its expected result | Script: `profiling.py static` + `check-workorders.py` |
| N48 | The crate appears in every per-crate measure's output: `profiling.py outputs` over the run profile and the crate's profile prints no `MISSING <measure> <lib>` line | Script: `profiling.py outputs` |
| N49 | IMPORTS: the sheet's IMPORTS line and the brief's MAY IMPORT name `measure`, and `dataflow.dot` has the crate's `calls` or `implements` edges to `ryo_measure` where its edges compose or implement a meter | Script: `check-graph.py` + `dataflow.py` |

(The heading line in the fence above and this table are the section to merge; the two paragraphs between them are its
preamble.)

## 6. Per-crate lines

### 6.1 Every brief.md gains this section (template; per-crate values in 6.2)

```
9. PROFILE (profiling.md; REVIEW-CHECKLIST.md N)
   METERED: <traits>   each `#[ryo_measure::metered]` (with `wrap(<Assoc>)` where 6.2 says), its generated impl line on api.txt
   UNMETERED: <trait> (<Reason>), ...   each `#[ryo_measure::unmetered(<Reason>)]`
   OUTCOME: <answer enums>   each `#[derive(ryo_measure::Outcome)]`
   OWNS: <run-level measures, by key>   unchanged from build 139
   BENCH: <bench target> (divan, harness = false), one bench per METERED method named <trait_snake>/<method>, inputs from
          features ["fixtures"] only, each at N and 4N printing ns-per-element, ns-per-element-4n, growth-percent
   MAY IMPORT gains: measure (idiomatic-sh-ryo-measure); dev: idiomatic-sh-ryo-measure with features ["fixtures"]
   DONE WHEN:
   cargo bench -p <package> --benches -- --sample-count 3   exits 0 and prints one line per METERED method, each with the three growth measures
   benchmark-collector profile crate:<lib> --by-crate --observers all --out /tmp/<lib>-profile   exits 0 and writes /tmp/<lib>-profile/by-crate.json
   python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py static <sheet> && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py outputs /tmp/<lib>-profile --crate <lib>   prints nothing
```
Lint-path crates (P13 `T`) also carry, where missing (lint, sdk): `for p in fastapi dagster hono ripgrep; do
PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price-root-split.py
"$(git rev-parse --short=9 HEAD)" || echo "BREACH $p"; done   prints a CRATE <lib> line within +0.2% for each and no
BREACH line`. And every DO NOT gains: "call a meter in a method body; add a feature for measurement; meter a per-cell
interface".

### 6.2 Values per crate

Test rows (tests.tsv) use the existing "new" form: `-	-	metered_<trait_snake>_reports_every_method	<crate dir>/src/<the
trait's concept path>/interface_test.rs	new	the crate's fixture of <Trait> wrapped in Metered<_, RecordingMeter>; the
trait's contract cases run; reports_every_method passes for every method (REVIEW-CHECKLIST N46)`. One row per METERED
trait below; the extra rows are listed by name.

| Crate | METERED | UNMETERED (reason) | OUTCOME | OWNS | BENCH | Extra tests.tsv rows |
|---|---|---|---|---|---|---|
| domain/table | `Tables` (per step), `StoreFactory` (`wrap(Store)`, per worker) | `TableRead`, `ColumnRead` (PerCell), `TableWrite`, `TableFill` (Lent) | none | the `Crossings` counters (test-only) | `performance`: `tables/write`, `tables/read`, `tables/pack`, `store_factory/open` over the reference store fixture | none (3 allocation, 3 crossing rows drafted) |
| domain/tree | none | `TreeRead`, `TreeWrite`, `Locate` (PerElement) | none | none | `performance`: the one-pass write and the pre-order read of a fixture tree at N and 4N elements (concept calls, no span) | `tree_reads_cross_no_owned_cell` (crossings over `TreeRead`, N24) |
| domain/symbols | none | `Intern`, `Lookup` (PerToken) | none | none | `performance`: `intern`, `find`, `freeze`, `seeded` over N and 4N words | `intern_allocations_independent_of_n` (CountingAllocator, N23) |
| domain/relations | `Catalog`, `Description`, `Terms` | `Cells`, `RowWriter`, `Rows` (PerRow); `RelationsItem`, `Term` (PerElement) | none | none | `performance`: one bench per method of the three | none |
| domain/operators | `Prepare`, `Run`, `OperatorCatalog`, `PlanInputs`, `Resources` | `Compare` (PerCell); `Profile` leaves for ryo_measure (O2), where it is `unmetered(Measure)` | the run's answer enums as listed | P10, P34 (the ledger, through `ryo_measure::Profile`) | `performance` (drafted): main's `kernels`, `graphs` restored, plus `prepare/*`, `run/*` | none |
| domain/ryoql | `Parse`, `Check`, `Syntax` | none | refusal answers | P38 (shared with plan, programs) | `performance`: the empty main replaced by parse, check, syntax over the Ruff pack's 413 rules (sheet 8's proposal) | none |
| domain/plan | `Lower` | none | none | P38 | `performance`: `lower/*` over the same pack | none |
| domain/programs | `Load`, `Bind` | none | `RuleRefusal` | P10 (`LoadEnv::Profile`), P38 | `performance`: `load/*`, `bind/*` | none |
| application/screen | `PrepareScreensUseCase`, `ScreenUseCase` | `ScreenFile` (Lent) | the screen's answer (no, maybe, only-from, yes) | P32 (`bound_proofs`, `certified_pairs`, `literal_positions`, `requirement_programs`, `requirement_bindings`) | `performance`: `prepare_screens/*`, `screen/*` | `screen_allocations_independent_of_n` (N23) |
| application/execute | `ScanUseCase`, `ScanWorkers`, `ProjectTables`, `CrossFileSink`, `HostTables` | none | `FileRefusal` | P3 (`read_parse`, `first`, `second`: `ScanClocks`, M18), P10, P25, P32, P33 (counts) | `performance`: `scan_workers/open`, `scan_use_case/scan` over the fake language | none (2 allocation, 4 crossing rows drafted) |
| application/project | `ProjectPopulationUseCase`, `ReceiveUseCase`, `CrossFileUseCase` | none | `FileRefusal::{InputWithheld, OverBudget}` path | P3 (`project`), P10, P32 (`visit_projects`) | `performance`: one per method | none |
| outbound/language | `LanguagePort`, `WalkUseCase`, `ProjectUseCase`, `Connection`, `WalkEngine`, `FactSource`, `ProjectEngine`, `FileProject`, `Fillers`, `FileVisit` | `NumberedReader`, `IdentifierTest`, the 14 `domain::*` collection interfaces (PerElement); `FillItem`, `KeyedFillItem`, `ManifestItem`, `Manifest`, `ExpectedRow` (PerRow) | walk and fill refusals | P34 (fill elements, with languages); `LanguageConnection::metered` | `performance`: walk and fill of the fixture language | `language_connection_metered_wraps_every_engine` |
| outbound/store | through `ryo_table::{Tables, StoreFactory}` (implementer `ryo_store::..` in the METER lines) | none of its own | none | none | `performance` (drafted): main's `facts` restored over `Stores` | none |
| outbound/cache | `CachePort` | none | the read answer (found, missing) | P5, P31 | `performance` (drafted): `lint_store` restored over `file`, `memory`, `discard` | `cache_read_outcomes_counted` (found/missing in METER outcomes, P35) |
| outbound/corpus | `CorpusUseCase` | none | the read answer (read, unreadable) | P29 (stat family, row 51) | `performance` (drafted): `inventory_and_read` | none |
| outbound/scheduler | `SpreadUseCase`, `WorkersToStartUseCase`, `SchedulerPort` | none | none | P11 | `performance` (drafted): 64 jobs on each adapter | none |
| languages (nine) | none of their own: metered through outbound/language's `LanguageConnection::metered` (implementer `ryo_<lang>::..`) | none | none | P34, P36 | `provider` (drafted, all nine): walk, fill per relation, project, at N and 4N; python `fillers` registered (G11) | none (18 allocation, 9 crossing rows drafted) |
| inbound/lint | `LintUseCase`, `RowsUseCase`, `MemoryPort`, `RefusalPort`, `LoadPort`, `CorpusPort`, `PathGlobsPort` | none | `LintError` | P3 (`prep`, `admission`, `assembly`), P5, P10 (`LintRound.ledger`), P11 (`worker_cpu`), P32, P33 | `performance`: `lint/lint`, `rows/rows` over the fake language | none (3 allocation rows drafted); brief gains the `PRICE_BY_CRATE` command |
| inbound/validate | `ValidateUseCase`, `CheckPort`, `JudgePort` | none | `ValidateError` | none | `performance`: `validate/validate` over the 45 frozen queries | none |
| edges/sdk | entries: `Linter::new`, `Linter::lint`, `query::run`, `query::validate` (root spans) | none | none | P3, P4, P5, P10 (writes the ledger), P32, P33; METER lines in `print_measurement`; feature `metered`; the `Wrap<T>` alias | `performance`: the empty main replaced by `linter/new`, `linter/lint` over a two-file corpus | `print_measurement_prints_no_meter_line_with_meter_off`; `metered_composition_type_checks` (`cargo check --features metered`) |
| edges/cli | entries: each command's run (root spans) | none | none | P4 (`ryo` start-up) | `performance`: one bench per command (decision O4) | `metered_composition_type_checks` |
| benchmarks (tools) | every `pub trait` of `tools/benchmark`'s USE CASES and PORTS (through the SDK's re-export `ryo::measure`) | none | none | P1, P2, P4, P5, P13-P31 runners, P38; `--by-crate`, M3 observers, `crate:` target, Asymptote template, metered images | the four drafted divan benches (`engine`, `evidence`, `execution`, `linter`) | `by_crate_lists_every_crate` (collector over a fixture trace with two crates' files), `observer_unsupported_is_recorded_not_numbered` (P17), `metered_images_build` |
| ryo_measure (new) | none | `Meter`, `Profile`, `Outcome` (Measure) | none | P8 overhead | `performance`: one `MeterClock` span, one `MeterOff` span (must equal an empty bench) | `meter_off_is_zero_sized`, `metered_decorates_assoc_types_and_generics`, `recording_meter_contract`, the moved ledger tests (operators') |

## 7. Decisions for the owner (each with my pick)

| # | Decision | Pick |
|---|---|---|
| O1 | Profiling as its own crate `ryo_measure` (plus its derive package) at the bottom of the graph, every crate importing it, edges choosing `MeterOff`/`MeterClock` | **Yes.** It is the first-class contract the owner asked for, injected the way the store is, with zero code in a product build |
| O2 | Move the step ledger (`ryo_operators::profile`, M46, accepted in operators by PICKS pick 7) into `ryo_measure`; `RowCount` in its calls becomes `LedgerRows` | **Yes**: one concept, one crate; lines and behaviour unchanged |
| O3 | Move the counting allocator from the crates' test fixtures to `ryo_measure::CountingAllocator` (one definition; also used by the metered images) | **Yes** |
| O4 | The command line's bench: the owner removed the never-run `commands` bench (cli spec 0.13.0, "owner, option 1"); the new rule needs one bench per crate | **Restore it as the cli's `performance` bench**, run by the Asymptote template, so it is never "never-run" again |
| O5 | Hardware counters (P17): this host's PMU is unsupported | **Record `unsupported` here; use Cachegrind's simulated misses (P15, P16); run P17 only where a PMU host exists.** No paid CI |
| O6 | A fourth image family (`*_metered`) for the in-process measures, never used for a bar cell | **Yes**: the bar images stay byte-for-byte unmetered |
| O7 | In-process spans on domain concepts crossed per request (ryoql, plan, programs, relations' catalog, operators' prepare and run) | **Yes, through the same decorator**; tree and symbols stay out-of-process only (per element / per token) |

## 8. Script spec: `checks/profiling.py`

```
usage: profiling.py static [SHEET ...]          (default: every sheet of INDEX.md that is not DROPPED, plus ryo_measure)
       profiling.py outputs DIR [--crate LIB]   (DIR holds by-crate.json and, for a metered run, stderr with METER lines)
```
- Crates: read from section 3's matrix header and the crate map's `tree` rows (`checks/crate-map-from-moves.tsv`),
  less `ryo_describe` (dropped 29 Nov; the map still lists it: rerun `crate-map-from-moves.py`), less the three linter
  bench packages, plus `ryo_measure`; the nine languages expand from the L9 column; tools/benchmarks is `benchmark`,
  `benchmark_contracts`, `profile_tools`.
- The matrix: parsed from section 3 of this file (the table whose header row starts `| Id | tab |`); `n` cells are
  exempt, `O` cells are checked for their owner only, every other cell must be met.
- `static` prints one line per failure, `<SHEET> <N-line> <what>`, and checks: (1) brief.md has `9. PROFILE` with the
  five label lines and the three DONE WHEN commands, each followed by an expected result (N47); (2) every METERED and
  UNMETERED trait is a `pub trait` of api.txt's USE CASES or PORTS, the two lists together are all of them, each
  UNMETERED reason is one of the six (N41); (3) api.txt has the generated impl line for each METERED trait (N42); (4)
  tests.tsv has `metered_<trait_snake>_reports_every_method` per METERED trait and the extra rows of 6.2 (N46, N23,
  N24); (5) BENCH names a bench per METERED method (N37) and the three growth measures (N36); (6) IMPORTS and MAY
  IMPORT name `measure` (N49); (7) no `MeterClock|MeterOff|Metered::new|\.enter\(|\.wrap\(` in a moves.tsv destination
  outside `crates/edges/`, `tools/`, `ryo_measure` (N44); (8) lint-path briefs carry the `PRICE_BY_CRATE` command (N13).
- `outputs` reads `by-crate.json` and prints `MISSING <measure> <lib>` for every per-crate measure (P6, P7, P8, P9,
  P12-P16, P20-P22, P29, P30, P39, P40, and through the crate's own profile P1, P2, P18, P19, P26-P28) whose kind lacks the
  lib or holds no number (P17 may hold `unsupported`); for a metered run, `MISSING METER <lib> <path>` for every METERED
  method without a METER line carrying all twelve fields (N7-N9, N35); `NONZERO P29 <lib>` / `NONZERO P30 <lib>` for a
  domain or application crate with I/O calls (N29, N30). With `--crate` it checks that lib only. Exit 0 when nothing is
  printed, 1 otherwise, 2 when the input is missing or unreadable.
- Self-check (planted failures, as the gate's plants): a `by-crate.json` with one crate removed from one kind prints one
  MISSING line; a brief without `9. PROFILE` prints N47; an api.txt without one impl line prints N42.

## 9. Not checked

- The METERED/UNMETERED split of relations (`Description`, `Terms`), operators (`Resources`, `OperatorCatalog`) and
  language (`Fillers`, `FileVisit`, `Connection`, `FileProject`) is read from trait names and the crate CROSSED lines,
  not from each trait's why-this-shape line; the reviewer confirms each (N41, N43).
- Whether every cross-crate collaborator is in fact injected (so the decorator sees it): PATTERN.md rule 3 and C1 say so;
  not re-checked call by call. A collaborator called directly would be measured only out of process.
- The cost of one `MeterClock` span was not measured (no timed runs); `CLOCK_THREAD_CPUTIME_ID` is a system call on Linux,
  so a per-step span costs more than a per-file one. It changes only the metered images.
- Whether the build-139 images carry line tables good enough for P6/P20-P22 attribution: Callgrind's `fl=` lines work
  today (P13); perf and heaptrack symbolization through the same tables was not tried.
- `ryo::node_counters` is absent from the build-139 `vec` image (present in `tm`); the harness reads it in process, so no
  gate cell depends on the image carrying it. Not traced why the image lacks it.
- P11's per-worker split through `SchedulerPort`'s span assumes one span per job set; per-job busy time comes from the
  per-thread CPU at exit (M3), not from spans.
