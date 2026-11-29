# outbound/profile

STATUS: drafted 29 Nov 2026 (OPT-IN 29 Nov, PRODUCT-ALLOFF 29 Nov; bead ryo-fmx3.1.13.23.4.166); not agreed by the owner. New
crate: every line of api.txt is new. Package `idiomatic-sh-ryo-profile`, library `ryo_profile`, folder
`crates/ryo/crates/outbound/idiomatic-sh-ryo-profile`, published.

Owner, 29 Nov (verbatim): on O8 (the run-counters clock real in the product and gate images, its adapter in the scheduler):
"wrong"; "we noop them when we dont want to measure ... we're just not paying the price to run the tooling"; then: "they can
turn it on if they want sure but the default must not be that".

## 0. SIMPLER and ADAPTERS 29 Nov: the design now (supersedes sections 1, 4, 5, 5t and 6 where they differ) [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]

Owner, 29 Nov (verbatim): "yes you've amde it too comoplex simplify it"; then: "the "feature flags" should be different adapters passed in".

- The crate holds ten adapters of the one trait `ryo_measure::Instruments`, one directory each (`src/<dir>.rs` + `src/<dir>/service.rs`
  + `service_test.rs`): `clock/ClockInstruments`, `allocations/AllocationInstruments`, `counts/CountInstruments`,
  `trace/TraceInstruments`, `instructions/InstructionInstruments`, `samples/SampleInstruments`, `heap_snapshot/HeapInstruments`,
  `hardware/HardwareInstruments`, `run_counters/RunCounterInstruments`, and `instruments_on/InstrumentsOn` (every tool at once);
  plus `meter/types.rs` (`MeterLines`, `MeterLine`, moved from ryo_measure). Each: `new()`, `impl Instruments` with
  `Start = Unmeasured` (per-thread state inside), `lines()` (inherent; the edge prints it).
- What is measured is decided by the adapter an edge passes to `new`: no cargo feature anywhere, no runtime tool list
  (`metered()`, `MeteredKit`, `RYO_INSTRUMENTS`, the per-tool factory functions and the nine tool traits they implemented are gone).
- Who passes one: an SDK user (`Linter::instrumented(.., adapter)`); the command line package's second binary `ryo-profile`
  (its `main` passes `InstrumentsOn::new()`, or the one adapter `--tool <name>` names); the `*_metered` images' mains. The `ryo`
  binary, the SDK, every engine crate and every gate image never name this crate (G5 per binary; G6: the `ryo` binary links no
  ryo_profile code). idiomatic-sh-ryo-profile is a normal dependency of the command line package, used only by `ryo-profile`.
- `RunCounterInstruments` owns the printing of build 139's clock keys (`prep read_parse first second project assembly admission
  bound_proofs worker_cpu`), read as thread CPU between enter and leave at the owners' points, one `CHECK_SESSION clocks` line.


## 1. Owns

Every real measuring tool: one adapter per `ryo_measure` tool contract (clock, allocations, counts, trace, instructions,
samples, heap, hardware, run counters), and `InstrumentsOn` with its factory `InstrumentsOn::new()`, which composes them. Nothing else: no [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
use case, no point of its own, no observer runner (build 139's out-of-process runner stays the collector's library in
`tools/profile_tools`, profiling.md O10).

It does not own when the tools run: the product and every gate image compose `ryo_measure::InstrumentsOff` and never link this crate [changed: SIMPLER 29 Nov: owner "simplify it"]
(profiling.md O9). A caller opts in: an SDK user depends on this crate and passes `InstrumentsOn::new()` to [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
`ryo::linter::Linter::instrumented`; the command line package's second binary `ryo-profile` depends on it for the `ryo-profile` binary; the [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
`*_metered` images use it.

## 2. On main (f4ae3bd802)

None of it. Main's `profile_tools` library is the out-of-process runner (heaptrack, perf, Callgrind) only.

## 3. On the perf branch (2a207464c)

None of it as a crate. Build 139 reads `cpu_time::ThreadTime` itself in the executor (`thread_cpu`, executor
bench_support.rs:3) for `ScanClocks` (M18) and `jobs::run`'s off-thread CPU (M33); `RunCounterInstruments` is that read behind the [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
`RunCounters` contract.

## 4. What changed between them

Nothing: new crate. Its adapters were drafted on 29 Nov in `tools/profile_tools` (benchmarks, bead .23, unpublished) and
`RunCounterInstruments` with its factory in outbound/scheduler (O8); both move here (moves.tsv rows tagged OPT-IN 29 Nov and [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
PRODUCT-ALLOFF 29 Nov). Placed by the tree rules (profiling.md O10): `tools/` is unpublished (PLAN.md Appendix A section 1);
an edge never imports an edge (check-graph.py), so the command line could not depend on it under `edges/`; an outbound crate
imports only domain, every edge may import it, and an outside clock or profiler client is named only in an adapter
(`client-at-adapter`).

## 5. The drafted public interface        (explains every line of api.txt; all new)

- PORTS: nine `impl <Tool> for <Adapter>` lines, each with its `Start = Unmeasured`: an adapter keeps its per-point state
  per thread inside itself (a per-thread stack pushed at `enter`, popped at `leave`), so the start value carries nothing and
  no adapter type leaks into the engine crates' signatures.
- FACTORIES: the nine adapter types (`ClockInstruments`, `AllocationInstruments`, `CountInstruments`, `TraceInstruments`, [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
  `InstructionInstruments`, `SampleInstruments`, `HeapInstruments`, `HardwareInstruments`, `RunCounterInstruments`), each with private fields [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
  and derived `Clone`, `Debug`; `InstrumentsOn` (every slot real); `InstrumentsOn::new()` (reads `RYO_INSTRUMENTS` once: a tool not listed [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]: superseded by section 0: `InstrumentsOn::new()` reads nothing; it runs every tool (api.txt:10)
  returns at `enter` and writes no row; unset means every tool); one factory per adapter (`clock()` .. `hardware()`,
  `thread_cpu()`), so a caller can build any kit with `InstrumentsOff::new().with_<tool>(..)`. [changed: SIMPLER 29 Nov: owner "simplify it"]
- `RunCounterInstruments`: `thread_cpu` reads the calling thread's CPU (`cpu_time::ThreadTime`), as build 139's `thread_cpu`; [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
  `enter`/`leave` keep nothing; `lines` is empty (the clock keys are summed by their owners: execute's `ScanClocks`, project's
  `workers_cpu`, scheduler's `child_cpu`, lint's phases, and printed by `print_measurement`).

### 5t. Tastemaker (tm-entries.md section 10)

**Files (OPT-IN 29 Nov; the locked layout of bead .23, PATTERN.md sections 2 and 3).**
- `Cargo.toml` (idiomatic-sh-ryo-measure and the outside crates; no features), `src/lib.rs` (mod lines and the flat `pub use`).
- `src/clock.rs`, `src/clock/service.rs` (`ClockInstruments`), `src/clock/service_test.rs`. [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
- `src/allocations.rs`, `src/allocations/service.rs` (`AllocationInstruments`), `src/allocations/service_test.rs`. [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
- `src/counts.rs`, `src/counts/service.rs` (`CountInstruments`), `src/counts/service_test.rs`. [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
- `src/trace.rs`, `src/trace/service.rs` (`TraceInstruments`), `src/trace/service_test.rs`. [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
- `src/instructions.rs`, `src/instructions/service.rs` (`InstructionInstruments`), `src/instructions/service_test.rs`. [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
- `src/samples.rs`, `src/samples/service.rs` (`SampleInstruments`), `src/samples/service_test.rs`. [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
- `src/heap_snapshot.rs`, `src/heap_snapshot/service.rs` (`HeapInstruments`), `src/heap_snapshot/service_test.rs`. [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
- `src/hardware.rs`, `src/hardware/service.rs` (`HardwareInstruments`), `src/hardware/service_test.rs`. [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
- `src/run_counters.rs`, `src/run_counters/service.rs` (`RunCounterInstruments`), `src/run_counters/service_test.rs`. [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
- `src/instruments.rs`, `src/instruments/types.rs` (`InstrumentsOn`), `src/instruments/service.rs`, `src/instruments/service_test.rs`. [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]

**Entries.** `crate-profile`, `nu-hex-profile` (tm-entries.md 10d) [changed: GAPS 29 Nov: gap 3: was `outbound-profile`, never drafted; named as the other nu-hex entries], `internal-package-allowlist` (allowed-packages = ["idiomatic-sh-ryo-measure"]).

`instruments-composed-at-edge`: this crate is the one place a real tool type is defined; no engine crate, the SDK and no
default build of the command line or of an image names it (G5). `no-local-timing`: unchanged; an outside clock is named only
in an adapter here (`client-at-adapter`). `every-tool-has-off (retired SIMPLER 29 Nov: one Off for the one trait)`: holds in `ryo_measure`; each adapter here implements a tool [changed: SIMPLER 29 Nov: owner "simplify it"]
whose Off is there.

## 6. Proof it brings

Each adapter passes `ryo_measure::fixtures::contract::tool_contract` (enter and leave balanced over nested and threaded
points, `lines()` parse as METER rows); `RunCounterInstruments`'s reading grows on a spinning thread; `InstrumentsOn::new()` reads only the [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
listed tools (tests.tsv, 11 rows).

## 7. Perf gains it carries

None. It is never linked into a default build, so it costs the product nothing (G5).

## 8. Benchmarks that cover it

None of its own: it measures; the `*_metered` images and `benchmark-collector profile` exercise it. The cost of each real
tool at a point is not judged (it changes only the measuring images; profiling.md section 9).

PROFILING: composes nothing and takes no kit; it is the kit's real tools. No point (a point inside a tool would measure the
measuring).

## 9. Checks
IMPORTS: measure (the one trait `Instruments` its ten adapters implement, and `Unmeasured`; was: the nine tool contracts and `Kit`; [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"])
CROSSED: per point (each adapter's `enter`/`leave`, in a measuring composition only)

- **Directions.** outbound imports domain: measure only. Outside crates: `cpu-time`, `tracing`, `tikv-jemalloc-ctl`, the
  Callgrind client requests and perf_event_open, each named only in its adapter. Imported by: edges/cli (behind its `profile`
  feature only), the `*_metered` lint images, and any SDK user who opts in. Never by an engine crate or the SDK.

## 10. Decisions for the owner              (each: why; what we get; my pick)

1. The crate's place: **`crates/ryo/crates/outbound/idiomatic-sh-ryo-profile`**, by the tree rules (section 4). Recorded as
   the owner's direction (profiling.md O10: "they can turn it on if they want sure but the default must not be that"); the
   folder is my reading of the tree rules.
2. Tools chosen by the adapter passed in (ten adapters, `InstrumentsOn` among them), no feature and no runtime list. **Adapters**.
   Decided by the owner, 29 Nov: "the "feature flags" should be different adapters passed in"; "yes you've amde it too
   comoplex simplify it" (section 0). [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]

## 11. Not checked

- The real cost of each tool at a point (no timed runs).
- Whether `tikv-jemalloc-ctl` and the Callgrind client requests publish cleanly for every target the command line ships to;
  the `ryo-profile` binary is off by default, so a default install never builds them. [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
