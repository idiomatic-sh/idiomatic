# Profiling: every crate measured every way, as a first-class part of the architecture

SIMPLER and ADAPTERS 29 Nov (owner, 29 Nov: "yes you've amde it too comoplex simplify it"; then: "the "feature flags" should be different adapters passed in"): the kit of nine slots is gone. `ryo_measure` holds one trait, `Instruments` (`enter`, `leave`, `outcome`), its newtypes and one Off, `InstrumentsOff`, which every default composition passes (the product, every gate image, `Linter::new`, the `ryo` binary). Every real tool is one adapter of the same trait in `ryo_profile` (`InstrumentsClockAdapter`, `InstrumentsAllocationsAdapter`, `InstrumentsCountsAdapter`, `InstrumentsTraceAdapter`, `InstrumentsInstructionsAdapter`, `InstrumentsSamplesAdapter`, `InstrumentsHeapSnapshotAdapter`, `InstrumentsHardwareAdapter`, `InstrumentsRunCountersAdapter`, and `InstrumentsOnAdapter` for every tool): what is measured is decided by the adapter an edge passes to `new`. No cargo feature and no runtime tool list anywhere; the command line package ships two binaries, `ryo` (passes `InstrumentsOff`, links no ryo_profile code) and `ryo-profile` (passes `InstrumentsOnAdapter` or the one adapter `--tool <name>` names); the `*_metered` images pass an adapter in their `main`. Build 139's printed clock keys are `InstrumentsRunCountersAdapter`' readings at the owners' points (no engine crate reads a clock; execute's `ScanClocks`, scheduler's `ChildCpu`, project's `workers_cpu` are removed). G5 is checked per binary (0 tool symbols in `ryo`, `tm`, `vec`, `vec_ts`, `vec_rust`); G6 is "the `ryo` binary links no ryo_profile code"; `every-tool-has-off` is retired (one Off for the one trait). Text below that speaks of slots, a kit or a `profile` feature is the record. [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"] [changed: ON-ADAPTER 29 Nov: owner "simplify it": was `InstrumentsOnService`, an application service over nine adapters]

NO-TIMINGS-FLAG 30 Nov [changed: NO-TIMINGS-FLAG 30 Nov: owner "i dont want flags. i want different adapters"] (owner, 30 Nov: "i dont want flags. i want different adapters", on the default `ryo` binary keeping a `--timings` option, F10's `TimingsView`, that read `std::time::Instant` and installed `tracing` spans): the `ryo` binary has no `--timings`; it passes `InstrumentsOff` and prints no timings. Timing a run is the `ryo-profile` binary alone: it passes the adapter chosen once at its edge (`factory::on()`, or the one `--tool <name>` names) and its output prints that adapter's `lines()` (METER rows, section 1.4), with no clock read of its own. Build 139's views map to adapters (`tree` to `--tool clock`, `chrome` to `--tool trace`, `phases` to `--tool run_counters`); nothing of them is kept in the command line (flags-audit.md F10). `no-local-timing` (tm-entries.md 10b) holds the command line again, both binaries; only `idiomatic-sh-ryo-profile` is outside it.

STATUS: drafted 29 Nov 2026, bead ryo-fmx3.1.13.23.4.166; applied to every crate 29 Nov (beads .1 to .23). Redesigned the same day after the owner's words below (the
morning's design, attributes on traits generating decorators and a `Meter` port chosen only at the edges, is withdrawn;
its lines are replaced, marked `[changed: PROFILING 29 Nov: ..]`). Section 7 is DECIDED. Applied to the shared pages:
PATTERN.md section 9, REVIEW-CHECKLIST.md section N, the crate `domain/measure` (crate 24), tm-entries.md section 10,
gate-nocopy.md G5, `checks/profiling.py`, check-graph.py's domain order. Each crate's own lines (its points, its
swappable parts, its constructors) come from the locked specs in `profiling-beads/` (beads .1 to .23), not from here.

Owner, 29 Nov (verbatim):

- "every single crate needs to have profiling for every type of profiling set on it"
- "enumerate over the different things we can measure and ensure each of them are supported."
- "it must be a first class thing"
- "that must be added to your pass/fail rubric. a line item for each"
- "why isnt all of the profiling stuff DI'd in? why would you ever have an interface for it?"
- on two designs (A: the edge wraps injected parts; B: the tools injected into every crate through `new`, no-ops in the
  product): "B"; "the tools we're injecting in are just part of the logic. we noop them when we dont want to measure"
- "the way that we inject tools, we should have a data structure which holds all of our tools and we inject that. That
  way we are necessarily including all of our tools in every single instance of it."
- "Yes and then this needs to be enforced for Tastemaker"
- on the step ledger: "what is ledger why would you need that" / "who calls it"
- on O8 (the run-counters clock real in the product and gate images, its adapter in the scheduler): "wrong"; the product
  runs with every tool a no-op: "we noop them when we dont want to measure ... we're just not paying the price to run the
  tooling" [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8]
- on turning the tools on: "they can turn it on if they want sure but the default must not be that" [changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that"]

Governing rules: dependency injection through `new` (PATTERN.md rule 3), move don't redesign (build 139's measurement
mechanisms move as they are, M18 `ScanClocks`; the dormant M46 ledger is dropped, O2), no language or benchmark-rule
concept in a Ryo crate (L1, L2), no `Option` and no bare primitive in a public signature (B1, B2), no `dyn` and no per-cell
crossing on a hot path (PATTERN.md sections 5 and 6), cost zero when off, no check exemption of any kind.

Sources read: `benchmarks/sheet.md` (whole), `PATTERN.md`, `REVIEW-CHECKLIST.md`, `mechanisms.md` M18 and M46,
`gate-nocopy.md`, `DECISIONS.md` (operators 9, benchmarks 1-9), every sheet's section 8 and IMPORTS/CROSSED lines, every
brief's measurement lines, every `tests.tsv` (allocation, crossing and bench rows counted), every `api.txt`'s USE CASES and
PORTS traits; product code at 2a207464c and f4ae3bd802 through git (`profile_tools/src/lib.rs`, `session/measure.rs`,
`session/entry.rs`, `bench_support.rs`, `values/src/profile.rs`, `lint_image/Cargo.toml`, `asymptote.toml`, the 61 lock
files); the evidence scripts (`price-line-run.py`, `price-root-split.py` `PRICE_BY_CRATE`, `price-malloc-calls.py`,
`price-heap.c`, `price-callgraph.py`, `gate-window.py`, `gate_rule.py`, `gate-compare.py`, `window-warm.py`,
`quiet-nine.py`, `price.py`, `gate-paths.conf`, `checks/crate-map-from-moves.tsv`). Probed on this host (no timing):
`perf stat` hardware events, sched tracepoints, `strace -k`, `/proc/self/io`; `strings` over the build-139 images in
`/workspaces/ryo-reference-images/2a207464c/`.

---

## 1. The design: one injected kit of tools, a no-op in the product  [changed: PROFILING 29 Nov: the owner's "B" and the kit, replacing the attribute and decorator design]

SIMPLER and ADAPTERS 29 Nov (owner, 29 Nov: "yes you've amde it too comoplex simplify it"; then: "the "feature flags" should be different adapters passed in"): the kit of nine slots is gone. `ryo_measure` holds one trait, `Instruments` (`enter`, `leave`, `outcome`), its newtypes and one Off, `InstrumentsOff`, which every default composition passes (the product, every gate image, `Linter::new`, the `ryo` binary). Every real tool is one adapter of the same trait in `ryo_profile` (`InstrumentsClockAdapter`, `InstrumentsAllocationsAdapter`, `InstrumentsCountsAdapter`, `InstrumentsTraceAdapter`, `InstrumentsInstructionsAdapter`, `InstrumentsSamplesAdapter`, `InstrumentsHeapSnapshotAdapter`, `InstrumentsHardwareAdapter`, `InstrumentsRunCountersAdapter`, and `InstrumentsOnAdapter` for every tool): what is measured is decided by the adapter an edge passes to `new`. No cargo feature and no runtime tool list anywhere; the command line package ships two binaries, `ryo` (passes `InstrumentsOff`, links no ryo_profile code) and `ryo-profile` (passes `InstrumentsOnAdapter` or the one adapter `--tool <name>` names); the `*_metered` images pass an adapter in their `main`. Build 139's printed clock keys are `InstrumentsRunCountersAdapter`' readings at the owners' points (no engine crate reads a clock; execute's `ScanClocks`, scheduler's `ChildCpu`, project's `workers_cpu` are removed). G5 is checked per binary (0 tool symbols in `ryo`, `tm`, `vec`, `vec_ts`, `vec_rust`); G6 is "the `ryo` binary links no ryo_profile code"; `every-tool-has-off` is retired (one Off for the one trait). Text below that speaks of slots, a kit or a `profile` feature is the record. [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"] [changed: ON-ADAPTER 29 Nov: owner "simplify it": was `InstrumentsOnService`, an application service over nine adapters]

### 1.1 The rule (PATTERN.md section 9, "Every service is measurable, and every part worth swapping is injected")

1. **One crate holds the contracts.** `ryo_measure` (`crates/ryo/crates/domain/idiomatic-sh-ryo-measure`, crate 24) is
   first in the domain order: it imports no Ryo crate and no outside crate, and every crate may import it. It holds the
   kit contract `Instruments`, one contract per tool, each tool's zero-sized `<Tool>Off`, the `Kit` value and `InstrumentsOff`. [changed: SIMPLER 29 Nov: owner "simplify it"]
2. **One kit, every tool.** `Instruments` has one slot (an associated type and a getter) per tool: `Clock` (thread CPU,
   wall, self CPU, off-CPU, latency histogram), `Allocations` (calls, bytes), `Counts` (calls, rows in and out), `Trace`
   (spans for tracing viewers), `Instructions` (Callgrind collection around a point), `Samples` (perf markers), `Heap` (a
   heap snapshot at a point), `Hardware` (cache and branch counters where the host supports them), `RunCounters` (build
   139's printed run counters: the thread CPU clock behind `ScanClocks`, `spread`'s `child_cpu` and the `CHECK_SESSION live`
   phase keys; Off in the product and every gate image, real only in a measuring composition, section 1.7) [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8]; and `enter(point)`, `leave(start, rows_in, rows_out)` and `outcome(point, outcome)`,
   which drive every slot at once. A new tool is a new slot, so every service has it. [changed: PROFILING 29 Nov: nine
   slots, RunCounters added (O8); names `PointName`, `RowsIn`, `RowsOut`, `OutcomeName` as profiling-beads/22-measure.md]
3. **Every service takes the kit through `new`.** Every public constructor of a service, adapter or use-case implementation
   whose interface is CROSSED per file, step, worker or request (from its CROSSED line; `Stores::new`, the adapters' factories
   and every `<Name>UseCaseImpl::new` included; a unit service crossed per element takes none, by this rule's own scope)
   [changed: PROFILING 29 Nov: settlement 3] takes `I: Instruments` (generic, form A, or one more associated type of its environment, form B; never `dyn`),
   keeps it, and calls `enter`/`leave` at its own typed points: each public method, and inside it each phase, stage,
   kernel or function worth seeing, with the rows it read and made. Points are one `<Crate>Point` enum in the crate's
   `types.rs`, each mapping to a stable `PointName` name (`operators.kernel.select`). No point inside a per-cell, per-row,
   per-element or per-token loop; the sheet says so in one line per such place.
4. **Only edges choose tools, and the default is every tool Off.** The product and every gate image compose `InstrumentsOff` [changed: SIMPLER 29 Nov: owner "simplify it"]
   (`InstrumentsOff::new()`: every slot Off, RunCounters included, each `#[inline]` and empty; no real tool in the binary): the [changed: SIMPLER 29 Nov: owner "simplify it"]
   SDK's `Linter::new`, the command line's default build, the `tm`, `vec`, `vec_ts` and `vec_rust` images. [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8] The real
   tools, every one (the eight of the kit and RunCounters' `InstrumentsRunCountersAdapter`), live in one published crate, [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
   `idiomatic-sh-ryo-profile` (library `ryo_profile`, `crates/ryo/crates/outbound/idiomatic-sh-ryo-profile`, contracts
   folder `outbound/profile`), which depends only on `ryo_measure` and outside crates. Turning them on is the caller's
   choice, never the default (O10): an SDK user depends on `ryo_profile` and passes its kit to the public
   `Linter::instrumented(languages, pool, cache, kit)` (the SDK never depends on `ryo_profile` and has no feature); the
   command line has one cargo feature, `profile`, off by default, which adds the optional dependency and a the `ryo-profile` binary flag; [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
   the `*_metered` images (O6) pass `ryo_profile::outbound::instruments::factory::on()` through `Linter::instrumented`. [changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"] [changed: ON-ADAPTER 29 Nov: owner "simplify it": was `InstrumentsOnService`, an application service over nine adapters]
   No engine crate imports `ryo_profile` or calls a clock, an allocator counter, a tracing span or a profiler itself. No
   feature flag in an engine crate, no attribute, no wrapper.
5. **Every part worth swapping on its own is injected through `new`** (a kernel collection, a set of checks, a phase, a
   stage, a pool, a parse or a fill strategy), generic, so an edge or a test can swap it; it stays private only when it is
   per cell, per row, per element or per token, said on one line. [changed: PROFILING 29 Nov: settlement 2: table, tree,
   symbols and relations have no service crossed per file of their own; each sheet says so in one line, and their once-per-file
   work is called (and measured) by services that hold the kit] [changed: RECHECK-SHARED 29 Nov: tree's `LocateService<I>::new(I)` takes the kit:
   `Locate` is crossed per file; `FileTree` and `FileTreeWriter` stay kit-free values] Measuring no longer depends on it (the points are inside
   the crate), but the levers do (levers.md). Each crate's list is in `profiling-beads/<bead>-<crate>.md`.
6. **Every crate is measured out of process by crate.** Below and between the points, every observer's output
   (instructions, samples, heap sites, allocator calls, simulated cache and branch misses, I/O calls) is attributed to
   crates by one rule: the source file of the code (debug line tables) belongs to the package whose manifest directory
   holds it (`cargo metadata`); for build 139's images, through `checks/crate-map-from-moves.tsv`. One command does it for
   every observer: `benchmark-collector profile <target> --by-crate`, writing `by-crate.json`.
7. **Every crate has a bench**, driving the crate through its own public `new` (with `InstrumentsOff::new()`, or the real kit [changed: SIMPLER 29 Nov: owner "simplify it"]
   under the collector) and its `fixtures`, each at N and 4N; Asymptote runs them all from one template, and
   `benchmark-collector profile crate:<lib>` runs any crate's bench binary under every observer.
8. **Proof per crate.** REVIEW-CHECKLIST section N holds each crate to every measure and every tool, one line each;
   `checks/profiling.py` checks the pages (`static`) and the collector's output (`outputs`); Tastemaker enforces the
   shape (tm-entries.md section 10).

### 1.2 The crate `ryo_measure`  [changed: PROFILING 29 Nov: aligned with profiling-beads/22-measure.md and the coordinator's settlements]

Its listing is `domain/measure/api.txt` (the sheet set beside it). In short:

```
# USE CASES
pub trait Instruments: Clone + Send + Sync   10 associated types (9 tools, Start), 9 getters, enter, leave, outcome, lines
pub struct PointName(pub &'static str)  RowsIn(pub u64)  RowsOut(pub u64)  OutcomeName(pub &'static str)  MeterLines  MeterLine  Unmeasured
pub type InstrumentsOff = Kit<ClockOff, .., HardwareOff, RunCountersOff>   // [changed: SIMPLER 29 Nov: owner "simplify it"]
# PORTS: one contract per tool, each `Start`, `enter(point)`, `leave(start, rows_in, rows_out)`, `lines()`
pub trait Clock, Allocations, Counts (+ outcome), Trace, Instructions, Samples, Heap, Hardware, RunCounters (+ thread_cpu)
# FACTORIES
ClockOff .. RunCountersOff (each `new`, zero-sized)   Kit<C, A, N, T, I, S, H, W, R>   InstrumentsOff::new()   Kit::with_<tool>(self, X)   // [changed: SIMPLER 29 Nov: owner "simplify it"]
ryo_measure::allocations::counting_allocator::value::CountingAllocator<A> (std only; in the crate proper)   [RECHECK-SHARED 29 Nov: O3]
# fixtures (test-only): RecordingInstruments (events, enters), RecordingInstruments, contract::{reports_every_point, tool_contract}   // [changed: SIMPLER 29 Nov: owner "simplify it"]
```

The real tools are adapters of these contracts in `ryo_profile` (outbound/profile; the adapters of bead .23): a clock over
`cpu-time`, an allocations reader, a `tracing` forwarder, Callgrind client requests, perf markers, a heap snapshot, hardware
counters, and RunCounters' `InstrumentsRunCountersAdapter` (moved out of the scheduler, which holds no real tool). No default build composes [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
any of them. [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8] [changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that"]

### 1.3 How a crate reports, by construction

| Channel | What it measures | What the crate writes | Zero when off because |
|---|---|---|---|
| A. The kit at the crate's points | per point: calls, thread CPU, wall, self CPU, off-CPU, latency histogram (clock); allocations and bytes (allocations); rows in and out (counts); spans (trace); Callgrind collection, perf markers, heap snapshots, hardware counters (the other four) | one `I: Instruments` in each service's `new`; one `<Crate>Point` enum; `enter`/`leave` at each point | the product and gate compose `InstrumentsOff`: zero-sized slots, empty `#[inline]` methods, gone after monomorphisation (G1, G5) | [changed: SIMPLER 29 Nov: owner "simplify it"]
| B. Out of process, by crate | instructions, call counts, samples, simulated cache and branch misses, heap sites, peak contribution, allocator calls and bytes, I/O calls and bytes | nothing | an observer wraps the process; a normal run has none |
| C. The crate's bench | per bench time at N and 4N, growth; and, under every observer, every process measure for the crate alone | `benches/performance.rs` (languages: their `provider` bench) through the public `new` and `fixtures` | a separate binary; never in a product build |
| D. Build 139's run counters, moved as they are | `CHECK_SESSION live` keys, `HARNESS_STARTUP`, `UNANSWERED`, `ADMISSION_EPOCH`, `TM_ROUND_COUNTS`, `ryo::node_counters`, `ScanClocks` (M18) | what the drafts already carry (benchmarks decision 8, M18) | the counter keys are counts, printed by every image as build 139; the clock keys (`prep read_parse first second project assembly admission bound_proofs`, `worker_cpu`) read the kit's RunCounters slot, so they carry a reading only in a measuring composition and print `0` with `InstrumentsOff` (section 1.7) [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8] | [changed: SIMPLER 29 Nov: owner "simplify it"]

### 1.4 Where the numbers come out

- Metered images: the `*_metered` image that composed the real kit writes the kit's `lines()` itself, after the SDK's
  `print_measurement` (lint's no-argument re-export, which prints the build-139 lines unchanged and holds no kit; settlement 6)
  [changed: RECHECK-SHARED 29 Nov: was "`print_measurement` (SDK, `bench-hooks`) prints, after the build-139 lines unchanged, the kit's `lines()`"]:
  one row per point and tool, `METER\t<point>\t<crate>\t<tool>\t<key>=<value>..` (the one METER row format: domain/measure's
  `MeterLine`, profiling-beads/22-measure.md, `checks/profiling.py outputs`); the clock's keys `calls
  cpu_ns self_cpu_ns wall_ns off_cpu_ns p50_ns p90_ns p99_ns max_ns`, the allocations' `allocs alloc_bytes`, the counts'
  `calls rows_in rows_out`, the others' as their adapter documents. With `InstrumentsOff`, `lines()` is empty and nothing is [changed: SIMPLER 29 Nov: owner "simplify it"]
  printed, so every gate image's stderr is build 139's. The counts' `calls rows_in rows_out` and the clock's `cpu_ns`
  are the old ledger's runs, input rows, output rows and CPU, so old STEP-COSTS reports compare.
- The command line: the `ryo` binary prints no timings (no `--timings`); `ryo-profile` prints its adapter's `lines()` to stderr after the
  run, the same METER rows, and nothing else: it reads no clock and keeps no view of its own (no tree, trace file or phase table
  printer in the command line) [changed: NO-TIMINGS-FLAG 30 Nov: owner "i dont want flags. i want different adapters"].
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
| Compiler | every service's `new` names `I: Instruments`; the edges' compositions type-check with `InstrumentsOff` and with the real kit | new | [changed: SIMPLER 29 Nov: owner "simplify it"]
| api.txt gate (A7) | every service's `new` line shows its `I: Instruments` (or `E::Instruments`); the crate's `<Crate>Point` and its `point` are on the listing | every listing |
| Tastemaker (tm-entries.md section 10) | `service-takes-instruments`, `instruments-composed-at-edge`, `measure-is-pure`, `every-tool-has-off (retired SIMPLER 29 Nov: one Off for the one trait)`, `no-local-timing`; `test-only-features` gains `idiomatic-sh-ryo-measure/fixtures` | five rules | [changed: SIMPLER 29 Nov: owner "simplify it"]
| Checks | `checks/profiling.py static` over every sheet set; `checks/profiling.py outputs` over the collector's output; `check-graph.py` with `measure` first in the domain order | new script; check-graph data |
| Gate | G5 (gate-nocopy.md): 0 real-tool symbols (`ryo_profile`, `idiomatic_sh_ryo_profile`, `profile_tools`, `InstrumentsRunCountersAdapter`, `RecordingInstruments`) in the default builds `tm`, `vec`, `vec_ts`, `vec_rust` and `ryo`; G6: an install with cargo's defaults leaves the command line package's second binary `ryo-profile` off; G1 (+0.2% instructions per crate against build 139) with `InstrumentsOff` [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8] [changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that"] | G5, G6 | [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]

### 1.6 What this changes in other sheets

Shared, done 29 Nov: the crate `domain/measure`; PATTERN.md section 9; REVIEW-CHECKLIST.md section N; tm-entries.md
section 10; gate-nocopy.md G5 and gate-outcome.md's rule; check-graph.py (measure first in the domain order),
stub-workspace.py, coverage.py and decisions.py (the new folder); O2 everywhere (below).
O2, done 29 Nov: operators' `Profile`, `ProfileService` and `Ledger*` types under NO LONGER PUBLIC; `LoadEnv::Profile`,
`ScanEnv::Profile`, `CrossFileEnv::Profile`, `LintEnv::Profile`, `ProjectPopulationUseCaseImpl`'s `P`, `LintPorts.profile`,
`CrossFileAnswers.ledger`, `LintRound` and `Linter::ledger` gone (lint answers its reports again); operators' moves row for
`values/src/profile.rs` left behind; the compositions (SDK stub, composition probe) without `ProfileService`; mechanisms.md
M46 SUPERSEDED; PICKS pick 7 annotated (PENDING.md); every sheet, summary, brief and tests line that described the ledger
tagged `[superseded: PROFILING 29 Nov: O2: ..]`.
Per crate, done 29 Nov from the locked specs in `profiling-beads/` (beads .1 to .23) with the coordinator's ten
settlements: each constructor the spec names takes `I: Instruments` (api.txt, tagged); each crate's `<Crate>Point` with
`From<..> for PointName`; each swappable part injected (operators' kernels and stops, plan's passes and partition, screen's
price, clauses and witness run, execute's screening pass, project's cross-file spread, language's numbered walk and linked
project); each brief's PROFILE item (section 6.1); each tests.tsv's `<crate>_enters_every_point`; each summary's "How it is
measured"; each sheet's PROFILING section (its no-point lines); the SDK's `Linter::instrumented`; the cli's restored bench;
the store's `crossings` feature dropped; the compositions (SDK stub, composition probe) on `InstrumentsOff` [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8]. Table, [changed: SIMPLER 29 Nov: owner "simplify it"]
symbols and relations take no kit (each sheet's one line, settlement 2). [changed: RECHECK-SHARED 29 Nov: was "Table, tree, symbols and relations";
tree's `LocateService<I>::new(I)` takes the kit (`Locate` is crossed per file) with its `TreePoint`; the callers place points at
the once-per-file calls of the four (execute, project, language, lint; profiling-beads/2-tree.md, 3-symbols.md, 4-relations.md)]

---

### 1.7 Which image each reading comes from  [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8] [changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that"]

| Reading | Image | Why |
|---|---|---|
| The judged gate cells: CPU, wall, peak, start-up, warm, one-edit (G1-G3 included) | `tm`, `vec`, `vec_ts`, `vec_rust` (`InstrumentsOff`) | unchanged; the product as shipped, no tool paid for | [changed: SIMPLER 29 Nov: owner "simplify it"]
| `CHECK_SESSION live` counter keys (`calls requests failed_calls programs bindings sources reads parses distinct_pairs skipped evaluated productive empty refused literal_positions certified_pairs requirement_programs requirement_bindings visit_projects`), `UNANSWERED`, `ADMISSION_EPOCH`, `TM_ROUND_COUNTS`, `HARNESS_STARTUP` | any image; the gate reads the plain ones | counts, not tools: summed as build 139 sums them |
| Build 139's printed clocks: the phase keys `prep read_parse first second project assembly admission bound_proofs` (`ScanClocks`, M18; lint's own phases), `spread`'s `child_cpu`, `worker_cpu` (benchmarks decision 8) | `vec_metered`, `vec_ts_metered`, `vec_rust_metered` with `RYO_INSTRUMENTS=run_counters` (only the RunCounters slot reads; the other slots return at `enter`); the per-phase comparison against build 139 runs there, never judged | they read the kit's RunCounters slot; with `InstrumentsOff` its `thread_cpu()` answers `ThreadCpu(0.0)`, so every clock key prints `0` (the line keeps build 139's shape and every key, so `full.py`, `profile_evidence.rs` and `measure.py` parse it); build 139 printed them in every image. No dedicated image: `RYO_INSTRUMENTS=run_counters` already composes only RunCounters' reads | [changed: SIMPLER 29 Nov: owner "simplify it"]
| METER rows (every tool at every point) | the `*_metered` images; the command line's `profile` build with the `ryo-profile` binary; an SDK user's `Linter::instrumented` | the real kit, chosen by the caller | [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
| Out-of-process measures by crate (section 2, M2, M3) | any image, under an observer | the observer wraps the process |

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
| P7 | time | Off-CPU time per crate (lock waits, I/O waits, idle) | none; M1 (the clock slot: wall less thread CPU at a point); `perf sched` where tracepoints are permitted (not here: `perf_event_paranoid=2`, sched tracepoints refused) | ns | no | crate | each crate's points (the kit's clock; M1) [changed: PROFILING 29 Nov: kit design] |
| P8 | time | Use-case call time per method: calls, thread CPU, wall, self CPU | none (main's `NodeCounters` per operator only, private) | calls, ns | no | crate | each crate's points (the kit's clock; M1) [changed: PROFILING 29 Nov: kit design] |
| P9 | time | Latency distribution per method: p50, p90, p99, max | none | ns | no | crate | each crate's points (the kit's clock; M1) [changed: PROFILING 29 Nov: kit design] |
| P10 | time | ~~Per-step CPU ledger (STEP-COSTS)~~ | removed [changed: PROFILING 29 Nov: O2: the ledger (`ryo_values::profile`, `values/src/profile.rs:83-135`) is dormant at build 139 (`configure` called nowhere since d93a15aab4, 26 Nov; every `enter` returns at profile.rs:84) and is dropped; its per-operator and per-stage CPU, runs, input and output rows are P8 and P34 at the crates' points (the kit's clock and counts), same columns] | - | no (dormant) | - | - |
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
| P34 | counters | Rows in and out per point (per operator run, per stage, per fill) | was the ledger's `operator` rows; now the kit's counts slot at the crates' points (`leave(start, rows_in, rows_out)`), and the provider bench's elements [changed: PROFILING 29 Nov: O2] | rows, cells | no (the ledger is dormant) | crate | each crate's points (M1); languages |
| P35 | counters | Outcome rates per method (ok/refused; found/missing in the kept store; the screen's answers; unreadable files) | partial (a point per answer where it matters: M1): `UNANSWERED` reasons, screen counters in `CHECK_SESSION`; no kept-store hit rate | count, ratio | partial | crate | ryo_measure (M1 outcomes) |
| P36 | growth | ns per element at N and 4N, growth percent | provider benches (go registered at the tip; python `fillers` unregistered, no lock: benchmarks G11) | ns, % | go only | crate | each crate (M4) |
| P37 | micro | Micro-bench per metered method | divan: harness `engine evidence execution linter`; core `corpus scheduler` (scheduler does not build at the tip); empty mains in `query_language`, `sdk`; main's operators `kernels graphs`, `facts`, `lint_store` gone at the tip | ns | partial | crate | each crate (M4) |
| P38 | micro | Per-rule compile and case times | `bench-verify/<lang>/<linter>` (Asymptote `compile-ms` 1,742, `max-case-ms` 1,745, `total-ms` 1,744 entries) | ms | yes | run | benchmarks |
| P39 | build | Binary size per crate in each image | none (`cargo-bloat` not installed); `nm -S --size-sort -C` grouped by crate path | bytes | no | crate | benchmarks (M5) |
| P40 | build | Compile time per crate | none (`compile-ms` above is RyoQL compile, not cargo) | s | no | crate | benchmarks (M5) |

**39 measures** (P10 removed by O2; the ids are kept so older pages still point right) [changed: PROFILING 29 Nov: was 40]. Not listed, on purpose: parity and the three scores (correctness, not performance; held by the gate's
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
| P7 | n | ·1 | n | n | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | n | ·1 |
| P8 | n | ·1 | n | n | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | n | ·1 |
| P9 | n | ·1 | n | n | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | n | ·1 |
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
| P24 | D | ·6 | n | n | D | n | n | n | D | D | D | D | D | n | n | n | D | D | n | n | n | n |
| P25 | n | n | n | n | n | n | n | n | n | D | n | n | n | n | n | n | n | n | n | n | n | n |
| P26 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 |
| P27 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 |
| P28 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 | ·3,4 |
| P29 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | D·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 |
| P30 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 | ·3,2 |
| P31 | n | n | n | n | n | n | n | n | n | n | n | n | n | O | n | n | n | n | n | n | n | O |
| P32 | n | n | n | n | n | n | n | n | O | O | O | n | n | n | n | n | n | O | n | O | n | n |
| P33 | n | n | n | n | n | n | n | n | n | O | n | n | n | n | n | n | n | O | n | O | n | n |
| P34 | n | n | n | n | ·1 | n | n | n | n | ·1 | ·1 | D | n | n | n | n | D | n | n | n | n | n |
| P35 | n | n | n | n | ·1 | ·1 | ·1 | ·1 | O·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | ·1 | O·1 | ·1 | ·1 | n | ·1 |
| P36 | ·4 | ·4 | ·4 | ·4 | ·4 | ·4 | ·4 | ·4 | ·4 | ·4 | ·4 | D | ·4 | ·4 | ·4 | ·4 | D | ·4 | ·4 | ·4 | ·4 | ·4 |
| P37 | ·4 | ·4 | ·4 | ·4 | D | ·4 | ·4 | ·4 | ·4 | ·4 | ·4 | ·4 | D | D | D | D | D | ·4 | ·4 | ·4 | ·4 | T |
| P38 | n | n | n | n | n | W | W | W | n | n | n | n | n | n | n | n | n | n | n | n | n | O |
| P39 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 |
| P40 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 | ·5 |

Notes on the matrix:

- `n` in P7-P9 and P35 for symbols: every interface is crossed per token (`Intern`, `Lookup`; its CROSSED line is "per cell"),
  so no point goes inside it (rule 3 of section 1.1) [changed: PROFILING 29 Nov: was "rule 2 forbids a span"]; its time is
  P6 and P13 by crate, at native speed. Off-CPU (P7) is zero for it by PATTERN.md (no I/O, no lock in a domain crate).
  [changed: RECHECK-SHARED 29 Nov: was "for tree and symbols": tree's `Locate` is crossed per file (`next_file`, the line-start fill), so
  `LocateService<I>::new(I)` takes the kit and its `TreePoint`s close P7-P9 for tree (`·1`); `TreeRead` and `TreeWrite` stay
  per element and carry no point; P35 stays `n` for tree (no answer worth counting)]
- `n` in P7-P9 and P35 for table: table takes no kit (settlement 2): it has no service, and its contract calls are timed
  at the implementer's points (`StorePoint`, outbound/store). [changed: RECHECK-SHARED 29 Nov: was `·1`; recheck/domain-table.md]
- `n` in P7-P9 and P35 for relations: every catalog call answers one element (settlement 2), so the crate takes no kit and
  places no point; its once-per-file work is called and measured at its callers' points (execute, project, language,
  lint). [changed: RECHECK-SHARED 29 Nov: was `·1`; recheck/domain-relations.md]
- `n` in P7-P9 and P35 for cli: settlement 6: no real kit reaches the command line; its commands are measured at the SDK's
  and the engine crates' points and out of process. [changed: RECHECK-SHARED 29 Nov: was `·1`; recheck/edges-cli.md]
- `n` in P23 for relations, ryoql, plan, programs, validate, sdk, cli, bm: once per request or per worker, not on the per-file
  path; their allocations are P21/P22. Symbols and screen run per file (`·6`). `n` in P24: the crate touches no cell
  (programs among them: it touches no cell and drafts no crossing test, programs brief.md item 3). [changed: RECHECK-SHARED 29 Nov: P24 `prog` was `D`]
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

**Tally.** 39 measures [changed: PROFILING 29 Nov: O2: P10 removed; P34 moves to the points, a gap until each crate's points land]. **Fully covered for every applicable crate today or as drafted: 8** (P3, P4, P5, P25,
P31, P32, P33, P38: all run-level counters and cells build 139 already produces). **Gaps: 31** (every per-crate
attribution, the in-process call measures, the process counters, build measures, and the bench per method). By crate:
no crate is covered on every measure today; after M1-M6 every applicable cell is covered (P17 only on a PMU host).

## 4. The mechanisms that close the gaps (each built once, every crate gets it)

| # | Mechanism | Closes | Cost when off | Owner crate | Built from |
|---|---|---|---|---|---|
| M1 | The injected kit (domain/measure): every service takes `I: Instruments` through `new` and calls `enter`/`leave` at its typed points; the edges compose `InstrumentsOff::new()` (product, gate, every default build) or the real tools of ryo_profile (metered images, the command line's `profile` build, an SDK user's `Linter::instrumented`) [changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that"]; METER rows through `print_measurement` [changed: PROFILING 29 Nov: the kit, was the `Meter` contract with `#[metered]` decorators] | P7, P8, P9, P34, P35, and P11's per-worker part (points in the scheduler's job sets), P12's in-process part; at a point also P6 (samples markers), P13 (Callgrind collection), P15-P17 (hardware), P19 (heap snapshots), P21/P22 (allocations) | zero: `InstrumentsOff`'s slots are zero-sized with empty `#[inline]` methods; G1 and G5 (gate-nocopy.md) prove it on every gate image | ryo_measure (contracts and Offs); ryo_profile (outbound/profile: every real tool, `InstrumentsRunCountersAdapter` included) [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8]; each crate (its points) | the dormant ledger's 48 call sites (the first points) and its columns; M18's `cpu-time` clock (now a profile_tools adapter) | [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
| M2 | Crate attribution of every observer: `benchmark-collector profile <target> --by-crate`; source file of each instruction, sample, heap site, allocator call and I/O call to its package (`cargo metadata` manifest dirs; `crate-map-from-moves.tsv` for build 139); one `by-crate.json` | P6, P12, P14, P15, P16, P20, P21, P22, P29, P30 per crate | zero: out of process | benchmarks (`tools/profile_tools`, `attribute/service.rs`; collector application `profile_by_crate`) | `price-root-split.py` `PRICE_BY_CRATE` (Callgrind by file and line, today), `price-callgraph.py` (edges), `price-malloc-calls.py` (allocator entry points), `price-heap.c` (stacks); the scripts' logic moves into the collector so Ryo, Tastemaker and Asymptote all get it (`benchmark-collector profile` is already their shared command) |
| M3 | Four observers added to `profile_tools::Observer` (one enum, `lib.rs:39-47`): `CacheSim` (Cachegrind with `--cache-sim=yes --branch-sim=yes`), `Counters` (`perf stat` software events always; hardware events where supported, recorded `unsupported` otherwise), `Io` (an LD_PRELOAD shim beside `heap.so` over libc's open/read/write/stat family, recording count, bytes and the native return stack, as `price-heap.c` does for malloc), `OffCpu` (`perf sched` where tracepoints are permitted); and the launcher of `Native` reads `/proc/<pid>/{io,status}` and every `/proc/<pid>/task/*/stat` at exit (`waitid` with `WNOWAIT`, then reap) and GNU time gains `%F %R %w %c` | P15, P16, P17, P26, P27, P28, P29, P30, P11 (per-thread CPU), P7 where permitted | zero: out of process | benchmarks (`tools/profile_tools`) | `Observer::{Native, Samples, Heap, Instructions}` and `price-heap.c`'s hook pattern |
| M4 | Every crate's benches as a profile target: `[[bench]]` divan targets per crate, one bench per public use case or service method, through the crate's public `new` (with `InstrumentsOff::new()`) and its `fixtures` [changed: PROFILING 29 Nov: was "per metered method"], each at N and 4N printing `ns-per-element`, `ns-per-element-4n`, `growth-percent`; `benchmark-collector bench crate:<lib>` and `profile crate:<lib>` (builds with `cargo bench --no-run`, runs the binary under any observer); one Asymptote operation template `performance/{crate}` | P1, P2, P18, P19, P26, P27, P28 per crate; P13-P16, P20-P22 for crates no gate workload runs; P36, P37 | zero: separate binaries | each crate writes its bench file (inputs are crate-specific); the runner, template, lock family and observers are benchmarks' | the fillers bench's three measures (benchmarks G11), the corpus/scheduler/harness divan benches | [changed: SIMPLER 29 Nov: owner "simplify it"]
| M5 | Build profile: `benchmark-collector build-profile`: `cargo build --release --timings` (per-unit durations from the report's unit data), and `nm -S --size-sort -C` of each image grouped by crate path prefix | P39, P40 | zero: build-time only | benchmarks | none today |
| M6 | One counting allocator: `ryo_measure::allocations::counting_allocator::value::CountingAllocator` (in ryo_measure proper, std only, not under `fixtures`), the one definition both the engine crates' allocation tests (a dev-dependency) and the `*_metered` images (their `#[global_allocator]`) install; the allocations slot's real adapter in ryo_profile (outbound/profile) reads its counts [changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that"] in the metered images [changed: PROFILING 29 Nov: settlement 4] [changed: RECHECK-SHARED 29 Nov: was `ryo_measure::fixtures::allocation::service::CountingAllocator` (test-only)] | P23 (symbols, screen), P24 (tree), and the allocation keys at every point | zero: installed only by a metered image's or a test's `#[global_allocator]` | ryo_measure (the allocator); ryo_profile (the allocations adapter that reads it) [changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that"] [changed: RECHECK-SHARED 29 Nov: was "tools/profile_tools"] | PATTERN.md section 8 layer 4; lint's `tests/allocation.rs` (`blocks-per-file-beyond-parser`) |

Owner rules held: no mechanism adds a feature or a clock to an engine crate (the kit is injected; M18's keys keep build
139's names and meaning, read in the measuring images, section 1.7 [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8]; M46 is dropped, O2); no point name or report names a language or a rule (point names are
`<crate>.<concept>.<point>`; a language crate's own points are inside `languages/`, which L1 allows; no rule id is ever a
point); every public item is a newtype or an enum (no `Option`, no bare primitive; `&'static str` sits inside
`PointName`). [changed: PROFILING 29 Nov: kit design]

## 5. REVIEW-CHECKLIST section N  [changed: PROFILING 29 Nov: merged into REVIEW-CHECKLIST.md section N (59 lines: 39 measures, 9 tools, 11 contract lines), renumbered after O2 and the kit; the table there is the one]

The draft that stood here (49 lines, written for the decorator design) is replaced by REVIEW-CHECKLIST.md section N.
It holds one line per measure of section 2 (P10 gone), one line per tool of the kit, and the contract lines.

## 6. Per-crate lines  [changed: PROFILING 29 Nov: the kit design; the values per crate come from profiling-beads/]

### 6.1 Every brief.md gains this item (template; the next number after its last item)

```
<n>. PROFILE (profiling.md; PATTERN.md section 9; REVIEW-CHECKLIST.md N)
   TAKES INSTRUMENTS: <every service and use case whose `new` takes `I: ryo_measure::Instruments` (or `E::Instruments`)>
   POINTS: <the crate's `<Crate>Point` variants, each `<Variant>` = `<crate>.<concept>.<point>`, marked (per step) where it is crossed per step>
   NOT MEASURED AT A POINT: <each per-cell, per-row, per-element or per-token place, one per line, with why; measured out of process by crate>
   SWAPPABLE PARTS: <each part injected through `new` so an edge or a test can swap it (profiling-beads/<bead>-<crate>.md)>
   OWNS: <run-level measures by key, unchanged from build 139> | none
   BENCH: benches/performance.rs (divan, harness = false) through the crate's public `new` with `InstrumentsOff::new()` and its   // [changed: SIMPLER 29 Nov: owner "simplify it"]
          `fixtures`: <bench names>, each at N and 4N printing ns-per-element, ns-per-element-4n, growth-percent
   LANDING GATE: <one line per per-step point: "+0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff">   // [changed: SIMPLER 29 Nov: owner "simplify it"]
   MAY IMPORT gains: measure (idiomatic-sh-ryo-measure); dev: idiomatic-sh-ryo-measure with features ["fixtures"]
   DONE WHEN:
   cargo bench -p <package> --bench performance -- --sample-count 3   exits 0 and prints the three growth measures for each bench
   benchmark-collector profile crate:<lib> --by-crate --observers all --out /tmp/<lib>-profile   exits 0 and writes /tmp/<lib>-profile/by-crate.json
   python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py static <folder> && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py outputs /tmp/<lib>-profile --crate <lib>   prints nothing
```

Lint-path crates (P13 `T`) also carry, where missing (lint, sdk, cli): `for p in fastapi dagster hono ripgrep; do
PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price-root-split.py
"$(git rev-parse --short=9 HEAD)" || echo "BREACH $p"; done   prints a CRATE <lib> line within +0.2% for each and no
BREACH line`. Every DO NOT gains: "time, count or trace anything outside the injected kit; import ryo_profile [changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that"]; build a
kit or a tool inside the crate; put a point inside a per-cell, per-row, per-element or per-token loop".

### 6.2 Values per crate

Each crate's TAKES INSTRUMENTS, POINTS, NOT MEASURED AT A POINT, SWAPPABLE PARTS, its constructors after and its landing-gate
lines are locked in `profiling-beads/<bead>-<crate>.md` (beads ryo-fmx3.1.13.23.4.166.1 to .23, written by read-only
researchers from build 139's code, with the dormant ledger's 48 call sites as the first points). This page no longer
carries a per-crate table: the morning's table was written for the decorator design (METERED/UNMETERED traits) and is
withdrawn. What stays from it, per crate, for the specs to keep: OWNS (build 139's run-level keys: execute P3
`read_parse first second`, P25, P32, P33; project P3 `project`, P32 `visit_projects`; lint P3 `prep admission assembly`,
P5, P11 `worker_cpu`, P32, P33; screen P32 keys; cache P5, P31; corpus P29; scheduler P11; sdk P3, P4, P5, P32, P33; cli
P4; ryoql, plan, programs P38), the benches (table `tables/*`, `store_factory/open`; tree write and pre-order read; symbols
`intern`, `find`, `freeze`, `seeded`; relations, operators `kernels`, `graphs` restored, ryoql, plan, programs, screen,
execute, project, language, store `facts` restored, cache `lint_store` restored, corpus `inventory_and_read`, scheduler 64
jobs, languages `provider` with python `fillers` registered (G11), lint, validate, sdk, cli one per command (O4), measure
`all_off/enter_leave`), and the extra tests rows (`tree_reads_cross_no_owned_cell`, `intern_allocations_independent_of_n`,
`screen_allocations_independent_of_n`; benchmarks `by_crate_lists_every_crate`,
`observer_unsupported_is_recorded_not_numbered`, `metered_images_build`). Every crate's tests.tsv also gains
`<crate>_enters_every_point` (N42).

## 7. Decisions for the owner  [changed: PROFILING 29 Nov: DECIDED]

DECIDED 29 Nov. O1 and O2 to O7 had no answer from the owner after the question; they are applied as my picks, 29 Nov.
O2 was revised after the owner asked "what is ledger why would you need that" and "who calls it": build 139's ledger is
dormant (below), so it is dropped, not moved. The design of section 1 is the owner's own: "B", then the one kit
("we should have a data structure which holds all of our tools and we inject that"), then "Yes and then this needs to be
enforced for Tastemaker". O8 was decided by the coordinator (RunCounters real in the gate kit) and is superseded by the
owner's "wrong" (O9); O10 is the owner's. [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8]

| # | Decision | Pick |
|---|---|---|
| O1 | Profiling as its own crate `ryo_measure` at the bottom of the graph, every crate importing it | **Yes** (applied 29 Nov as my pick after the owner's silence). [changed: PROFILING 29 Nov: kit design: it holds the kit contract, each tool's contract and its Off, `Kit`, `AllOff`; no derive package, no attribute; the real tools are ryo_profile adapters (O10); the edges choose `Kit::all_off()` or the real tools] |
| O2 | ~~Move the step ledger (`ryo_operators::profile`, M46, accepted in operators by PICKS pick 7) into `ryo_measure`; `RowCount` in its calls becomes `LedgerRows`~~ | [changed: PROFILING 29 Nov: O2 REVISED: there is no step ledger. Facts checked at build 139 (2a207464c): `ryo_values::profile` (values/src/profile.rs) has 48 enter/leave call sites in the executor and one flush in the SDK, but `configure` (which opens its file) is called nowhere since commit d93a15aab4 (26 Nov), so every `enter` returns at profile.rs:84. It is dormant. **Dropped as its own concept**: per-operator and per-stage CPU, runs, rows in and rows out come from the kit at the crates' points (the clock's and the counts' METER rows, metered images only), the same columns, so old reports compare. Removed: operators' `Profile`, `ProfileService` and `Ledger*` types, the Env `Profile` slots, `LintRound` and `Linter::ledger`; PICKS pick 7 annotated; M46 SUPERSEDED. The gate is unaffected: no gate image has run the ledger since 26 Nov] |
| O3 | One counting allocator (one definition; used by the metered images and the benches) | **Yes** (applied as my pick). [changed: PROFILING 29 Nov: settlement 4: `ryo_measure::fixtures::allocation::service::CountingAllocator` under the test-only `fixtures` feature (std only; the crate's one `unsafe impl GlobalAlloc`, the language's requirement); engine crates' allocation tests take it as a dev-dependency; the allocations slot's real adapter in tools/profile_tools reads the counts in the metered images] [changed: RECHECK-SHARED 29 Nov: ONE definition, in ryo_measure proper (`allocations::counting_allocator::value::CountingAllocator`), std only, not under `fixtures`: the metered images and the engine crates' tests both install it, so `test-only-features` needs no entry for it; `measure-is-pure` reads "depends on no crate; holds contracts, Off types and the std-only counting allocator"] |
| O4 | The command line's bench: the owner removed the never-run `commands` bench (cli spec 0.13.0, "owner, option 1"); the new rule needs one bench per crate | **Restore it as the cli's `performance` bench**, run by the Asymptote template, so it is never "never-run" again (applied as my pick) |
| O5 | Hardware counters (P17): this host's PMU is unsupported | **Record `unsupported` here; use Cachegrind's simulated misses (P15, P16); run P17 only where a PMU host exists.** No paid CI (applied as my pick) |
| O6 | A fourth image family (`*_metered`) for the in-process measures, never used for a bar cell | **Yes**: the bar images stay byte-for-byte `InstrumentsOff` (applied as my pick) | [changed: SIMPLER 29 Nov: owner "simplify it"]
| O7 | In-process measures on domain concepts crossed per request (ryoql, plan, programs, relations' catalog, operators' prepare and run) | **Yes, through the kit's points** (applied as my pick); tree and symbols carry no point inside their per-element and per-token calls [changed: PROFILING 29 Nov: was "through the same decorator"]. [changed: RECHECK-SHARED 29 Nov: relations: none, settlement 2: every catalog call answers one element, so relations takes no kit and its catalog is timed at its callers' points; tree's `Locate` (per file) takes the kit] |
| O8 | **SUPERSEDED 29 Nov by the owner: "wrong"** (O9). Now: the product and every gate image compose `InstrumentsOff`, RunCounters Off; `GateKit` is withdrawn; `InstrumentsRunCountersAdapter` moved to `ryo_profile`. [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8] Was: DECIDED 29 Nov by the coordinator ("move, don't redesign: build 139 pays this cost already"): build 139's printed run counters (`ScanClocks`, `spread`'s `child_cpu`, the `CHECK_SESSION live` clocks, `prep`/`admission`/`assembly`, `worker_cpu`) become ONE kit tool, `RunCounters` (the ninth slot, with its Off); the product and gate images compose `ryo_scheduler::GateKit` (`InstrumentsRunCountersAdapter::new()`), so `CHECK_SESSION` prints as build 139 and benchmarks decision 8 holds; `no-local-timing` has no exception: the clocks are read only through the kit. Was OPEN: Build 139's printed clocks read `cpu-time` in every image: M18 `ScanClocks` (execute; `CHECK_SESSION live` keys `read_parse first second`) and M33 `spread`'s `child_cpu` (scheduler; printed as `worker_cpu`). Under `no-local-timing` they must read an injected clock; under `InstrumentsOff` that clock is Off, and those keys, which `full.py` and the gate's phase checks read, would print zeros | **My pick: those two clocks are build 139's product counters, not profiling: keep them as they are and give `no-local-timing` a narrower scope by its rule text (it names the kit's tools: tracing spans, allocator counters, profiler clients; not the `cpu-time` phase clock).** Owner to decide; no exemption is written meanwhile, and the two crates' beads (.10 execute, .16 scheduler) stop on it | [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
| O9 | The product's kit | **The owner's, 29 Nov: "wrong" (on O8); "we noop them when we dont want to measure ... we're just not paying the price to run the tooling".** The product and every gate image compose `InstrumentsOff` (every slot Off, RunCounters included); no real tool in any product or gate composition; build 139's printed clocks read only in the measuring images (section 1.7); the judged gate cells are unchanged. [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8] | [changed: SIMPLER 29 Nov: owner "simplify it"]
| O10 | Who turns the tools on | **The owner's, 29 Nov: "they can turn it on if they want sure but the default must not be that".** Every real tool in one published crate, `idiomatic-sh-ryo-profile` (`ryo_profile`), at `crates/ryo/crates/outbound/idiomatic-sh-ryo-profile`, depending only on `ryo_measure` and outside crates. Placed by the tree rules: `tools/` is unpublished (PLAN.md Appendix A section 1), an edge never imports an edge (check-graph.py: edges import domain, outbound, application, inbound, languages), so the command line could not depend on it under `edges/`; an outbound crate imports only domain, every edge may import it, and an outside clock or profiler client is named only in an adapter (`client-at-adapter`). The SDK's `Linter::new` composes `InstrumentsOff`; the public `Linter::instrumented(languages, pool, cache, kit)` is how an SDK user opts in (depending on `ryo_profile` themselves; the SDK never depends on it and has no feature). The command line: one cargo feature `profile`, off by default (`default = []`), adding the optional dependency and a the `ryo-profile` binary flag that composes `ryo_profile::outbound::instruments::factory::on()` and prints its METER rows; the default `ryo` holds no profiling code. Engine crates have no features. G5 and `instruments-composed-at-edge` judge the default builds; G6 proves an install with cargo's defaults leaves `profile` off. The out-of-process observer runner of build 139 (`tools/profile_tools`: `Observer`, `observe`, `report`, by-crate attribution) is the collector's library, not a kit tool, and stays in `tools/` unpublished (its public `Option` fields would need a redesign to publish; move, don't redesign). [changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that"] | [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"] [changed: ON-ADAPTER 29 Nov: owner "simplify it": was `InstrumentsOnService`, an application service over nine adapters]

The one-edit bar is not changed by any line here. (levers.md section 6 proposes a new one-edit target; that line is marked
"owner to decide; bar unchanged".)

## 8. Script spec: `checks/profiling.py`  [changed: PROFILING 29 Nov: the kit design]

```
usage: profiling.py static [FOLDER ...]         (default: every crate folder of the contracts that is not DROPPED)
       profiling.py outputs DIR [--crate LIB]   (DIR holds by-crate.json and, for a metered run, meter.txt with METER rows)
       profiling.py plant                       (the self-check: plants each failure class in memory; exit 1 unless each is reported)
```

- Crates: the folders of check-graph.py's tree (`domain/*`, `application/*`, `outbound/*`, `inbound/*`, `edges/*`,
  `languages`) plus `benchmarks`, less a folder whose sheet.md starts `DROPPED` (inbound/describe). Engine crates: every
  one but `domain/measure` (it defines the kit), `edges/sdk`, `edges/cli` (they compose it), `outbound/profile` (the real tools)
  and `benchmarks` (the images) [changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that"].
- `static` prints one line per failure, `<FOLDER> <N-line> <what>`, and checks:
  1. (N56) brief.md has a `<n>. PROFILE` item with the labels TAKES INSTRUMENTS, POINTS, NOT MEASURED AT A POINT,
     SWAPPABLE PARTS, OWNS, BENCH and a `DONE WHEN:` line, and each command line under it ends in an expected result
     (`prints`, `exits`, `writes`, `passes`).
  2. (N49) engine crates: every FACTORIES line of api.txt that is `pub fn ..::<X>Service::new(..)` or `pub fn ..::<X>Impl::new(..)`
     names `ryo_measure::` (`I: ryo_measure::instruments::interface::Instruments`, a bound in its where clause) or `E::Instruments`;
     never `dyn ryo_measure`. Every `<Name>Env` trait of the crate has a `pub type ..Env::Instruments: ryo_measure::..Instruments` line.
  3. (N50) engine crates whose POINTS line is not `none`: api.txt has `pub enum ryo_<x>::..::types::<Crate>Point` and
     `pub fn ..<Crate>Point::point(self) -> ryo_measure::instruments::types::PointName`; no api.txt line but a `types::`
     one constructs `PointName(`.
  4. (N55) every POINTS entry marked `(per step)` has a LANDING GATE line naming it with "+0.2% instructions or less against
     build 139 on fastapi and dagster, with InstrumentsOff". [changed: SIMPLER 29 Nov: owner "simplify it"]
  5. (N42) engine crates whose POINTS line is not `none`: tests.tsv has a row named `<crate>_enters_every_point`.
  6. (N57) every crate that takes the kit: the sheet's IMPORTS line names `measure`, and the brief's MAY IMPORT item
     names `measure`; a language reaches it through `ryo_language`'s re-export, so its IMPORTS line is `language`. [changed: RECHECK-SHARED 29 Nov: was "every crate but measure and benchmarks"; the rule the script applies, as REVIEW-CHECKLIST N57]
  7. (N53) engine crates: no api.txt item line, moves.tsv destination or note, or brief MAY IMPORT names `profile_tools`,
     `idiomatic-sh-profile-tools`, `ryo_profile`, `idiomatic-sh-ryo-profile`, `Kit::all_on`, or a real tool type (outbound/profile,
     the tools' home, is not an engine crate for this check, as `benchmarks` was not) [changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that"].
  8. (N58) every crate: no api.txt item line (above `# NO LONGER PUBLIC`, tag dropped) names `ryo_operators::Profile`,
     `profile::interface::Profile`, `LedgerLines`, `LintRound`, `#[metered]`, `#[unmetered`, `ryo_measure::Meter`,
     `Timed<`, or an Env `::Profile` slot.
  9. (N12) lint-path briefs (lint, sdk, cli) carry the `PRICE_BY_CRATE=1` command.
  10. domain/measure: api.txt names no other `ryo_` library, its sheet's IMPORTS line is `none`, and for every tool trait
      `ryo_measure::<tool>::interface::<Tool>` there is a `<Tool>Off` and an `Instruments::<Tool>` slot (`every-tool-has-off (retired SIMPLER 29 Nov: one Off for the one trait)`). [changed: SIMPLER 29 Nov: owner "simplify it"]
- `outputs` reads `by-crate.json` and prints `MISSING <measure> <lib>` for every per-crate measure (P6, P12-P16, P20-P22,
  P29, P30, P39, P40, and through the crate's own profile P1, P2, P18, P19, P26-P28) whose kind lacks the lib or holds no
  number (P17 may hold `unsupported`); for a metered run (`meter.txt`), `MISSING METER <lib> <tool>` for each of the eight
  tools that has no row for any point of the lib, and `MISSING KEY <point> <tool> <key>` for a clock row without `calls
  cpu_ns self_cpu_ns wall_ns off_cpu_ns p50_ns p90_ns p99_ns max_ns`, an allocations row without `allocs alloc_bytes`, a
  counts row without `calls rows_in rows_out`; `NONZERO P29 <lib>` / `NONZERO P30 <lib>` for a domain or application crate
  with I/O calls. With `--crate` it checks that lib only. Exit 0 when nothing is printed, 1 otherwise, 2 when the input is
  missing or unreadable.
- Self-check (`plant`): a `by-crate.json` with one crate removed from one kind prints one MISSING line; a brief without its
  PROFILE item prints N55; a service `new` without the kit prints N48; a `LintRound` line prints N57.

## 9. Not checked  [changed: PROFILING 29 Nov: the kit design]

- Each crate's points, swappable parts and constructors: locked per crate in profiling-beads/ by read-only researchers,
  applied by the per-crate pass, not here; until then `profiling.py static` reports every engine crate.
- The cost of each real tool at a point was not measured (no timed runs); a thread CPU read is a system call on Linux, so a
  per-step point costs more than a per-file one. It changes only the metered images.
- That `InstrumentsOff` vanishes after monomorphisation in every crate's hot path: G1 and G5 (gate-nocopy.md) prove it at the gate. [changed: SIMPLER 29 Nov: owner "simplify it"]
- Whether the build-139 images carry line tables good enough for P6/P20-P22 attribution: Callgrind's `fl=` lines work
  today (P13); perf and heaptrack symbolization through the same tables was not tried.
- `ryo::node_counters` is absent from the build-139 `vec` image (present in `tm`); the harness reads it in process, so no
  gate cell depends on the image carrying it. Not traced why the image lacks it.
- P11's per-worker split assumes a point per job set in the scheduler; per-job busy time comes from the per-thread CPU at
  exit (M3), not from points.
- ~~O8 is decided (RunCounters in the gate kit); whether `InstrumentsRunCountersAdapter`'s read costs exactly what build 139's `thread_cpu` costs is G1's to show.~~ [superseded: PRODUCT-ALLOFF 29 Nov: O9: the gate images compose `InstrumentsOff`, so no clock read is paid there; the measuring images' phase readings carry `ryo_profile::outbound::instruments::factory::on()`'s per-point check of the other slots and the counting allocator, so the per-phase comparison against build 139 is a diagnosis, never a judged cell] [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"] [changed: ON-ADAPTER 29 Nov: owner "simplify it": was `InstrumentsOnService`, an application service over nine adapters]
