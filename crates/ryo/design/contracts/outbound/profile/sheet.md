# outbound/profile

STATUS: drafted 29 Nov 2026 (OPT-IN 29 Nov, PRODUCT-ALLOFF 29 Nov; bead ryo-fmx3.1.13.23.4.166); not agreed by the owner. New
crate: every line of api.txt is new. Package `idiomatic-sh-ryo-profile`, library `ryo_profile`, folder
`crates/ryo/crates/outbound/idiomatic-sh-ryo-profile`, published.

Owner, 29 Nov (verbatim): on O8 (the run-counters clock real in the product and gate images, its adapter in the scheduler):
"wrong"; "we noop them when we dont want to measure ... we're just not paying the price to run the tooling"; then: "they can
turn it on if they want sure but the default must not be that".

## 0. SIMPLER and ADAPTERS 29 Nov: the design now (supersedes sections 1, 4, 5, 5t and 6 where they differ) [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"] [changed: ON-ADAPTER 29 Nov: owner "simplify it"; "No, no exception"]

Owner, 29 Nov (verbatim): "yes you've amde it too comoplex simplify it"; then: "the "feature flags" should be different adapters passed in".

- ON-ADAPTER 29 Nov [changed: ON-ADAPTER 29 Nov: owner "simplify it"; "No, no exception"] (supersedes the LAYOUT bullet's application service and decision 3): no application layer and
  no service with nine type parameters. Every tool at once is the tenth adapter, `on/InstrumentsOnAdapter`
  (`src/outbound/instruments/adapters/on/adapter.rs`), built by `factory::on()`. Each tool's measuring code is written once, in
  the port's crate-private module `tools` (`src/outbound/instruments/tools/<tool>/service.rs`: a `pub(crate) struct <Tool>Readings`,
  the tool's per-thread state, and `pub(crate) fn enter`, `leave`, `lines` over it, `outcome` for counts); each of the nine
  single-tool adapters is a thin wrapper holding its one tool state and calling its tool module, and `InstrumentsOnAdapter`
  holds the nine tool states and calls all nine modules. No adapter holds another (`adapter-owns-no-adapter`); the outside
  crates are named only in the tool modules. Was (LAYOUT 29 Nov): the application service `InstrumentsOnService<Clock, ..,
  RunCounters>` over the nine adapters an edge passed to `new` (decision 3, form A, against PATTERN.md rule 3).

- LAYOUT 29 Nov [changed: LAYOUT 29 Nov: nu-hex 0.4.0, tm-entries.md 10d]: the crate is one outbound port [changed: ON-ADAPTER 29 Nov: owner "simplify it"; "No, no exception": was "one outbound port and one application service"], placed as nu-hex 0.4.0 places
  every outbound crate (the scheduler is the model). The port `instruments` (`src/outbound/instruments/`): `interface.rs`
  `InstrumentsPort: ryo_measure::Instruments` with one method, `lines() -> MeterLines`; `types.rs` `MeterLines`, `MeterLine`
  (moved from ryo_measure); `factory.rs`, one function per adapter, named for its directory; `adapters/<dir>/adapter.rs` +
  `adapter_test.rs` for each of the nine real tools: `clock/InstrumentsClockAdapter`, `allocations/InstrumentsAllocationsAdapter`,
  `counts/InstrumentsCountsAdapter`, `trace/InstrumentsTraceAdapter`, `instructions/InstrumentsInstructionsAdapter`,
  `samples/InstrumentsSamplesAdapter`, `heap_snapshot/InstrumentsHeapSnapshotAdapter`, `hardware/InstrumentsHardwareAdapter`,
  `run_counters/InstrumentsRunCountersAdapter`, and the tenth, `on/InstrumentsOnAdapter` (every tool at once), each
  `pub(crate)`, built by `factory::<dir>()` and held by the edge as `impl InstrumentsPort`; `tools/<tool>/service.rs`, each tool's
  measuring code once (`pub(crate)`), which the adapters wrap; `fixtures/` under `fixtures` (`contract.rs`, `fake.rs`
  `InstrumentsFake`, `fake_test.rs`). [changed: ON-ADAPTER 29 Nov: owner "simplify it"; "No, no exception": was "The application service `instruments_on`
  (`src/application/instruments_on/service.rs`): `InstrumentsOnService`, every tool at once over the nine adapters the edge
  passes to `new`"]. Every adapter implements `Instruments` with
  `Start = Unmeasured` (per-thread state in a cell the instance owns, never a `static` or `thread_local!`:
  `stateless-adapters`) and `InstrumentsPort::lines` (the edge prints it). Was: ten concept directories `src/<dir>/service.rs`
  and `meter/types.rs`, which nu-hex 0.4.0 does not place (an outside client only beneath a port's `adapters/`, a concept only
  under `src/domain/`).
- What is measured is decided by the adapter an edge passes to `new`: no cargo feature anywhere, no runtime tool list
  (`metered()`, `MeteredKit`, `RYO_INSTRUMENTS`, the per-tool factory functions and the nine tool traits they implemented are gone).
- Who passes one: an SDK user (`Linter::instrumented(.., adapter)`); the command line package's second binary `ryo-profile`
  (its `main` passes `factory::on()`, or the one factory `--tool <name>` names) [changed: ON-ADAPTER 29 Nov: owner "simplify it"; "No, no exception"] [changed: LAYOUT 29 Nov: nu-hex 0.4.0, tm-entries.md 10d]; the `*_metered` images' mains. The `ryo`
  binary, the SDK, every engine crate and every gate image never name this crate (G5 per binary; G6: the `ryo` binary links no
  ryo_profile code). idiomatic-sh-ryo-profile is a normal dependency of the command line package, used only by `ryo-profile`.
- `InstrumentsRunCountersAdapter` owns the printing of build 139's clock keys (`prep read_parse first second project assembly admission
  bound_proofs worker_cpu`), read as thread CPU between enter and leave at the owners' points, one `CHECK_SESSION clocks` line.


## 1. Owns

Every real measuring tool: one adapter per `ryo_measure` tool contract (clock, allocations, counts, trace, instructions,
samples, heap, hardware, run counters), and the tenth adapter `InstrumentsOnAdapter` (`factory::on()`), which runs all nine through the same tool modules [changed: LAYOUT 29 Nov: nu-hex 0.4.0, tm-entries.md 10d] [changed: ON-ADAPTER 29 Nov: owner "simplify it"; "No, no exception"]. Nothing else: no [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
use case, no point of its own, no observer runner (build 139's out-of-process runner stays the collector's library in
`tools/profile_tools`, profiling.md O10).

It does not own when the tools run: the product and every gate image compose `ryo_measure::InstrumentsOff` and never link this crate [changed: SIMPLER 29 Nov: owner "simplify it"]
(profiling.md O9). A caller opts in: an SDK user depends on this crate and passes `factory::on()` [changed: ON-ADAPTER 29 Nov: owner "simplify it"; "No, no exception"] to [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
`ryo::linter::Linter::instrumented`; the command line package's second binary `ryo-profile` depends on it for the `ryo-profile` binary; the [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
`*_metered` images use it.

## 2. On main (f4ae3bd802)

None of it. Main's `profile_tools` library is the out-of-process runner (heaptrack, perf, Callgrind) only.

## 3. On the perf branch (2a207464c)

None of it as a crate. Build 139 reads `cpu_time::ThreadTime` itself in the executor (`thread_cpu`, executor
bench_support.rs:3) for `ScanClocks` (M18) and `jobs::run`'s off-thread CPU (M33); `InstrumentsRunCountersAdapter` is that read behind the [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
`RunCounters` contract.

## 4. What changed between them

Nothing: new crate. Its adapters were drafted on 29 Nov in `tools/profile_tools` (benchmarks, bead .23, unpublished) and
`InstrumentsRunCountersAdapter` with its factory in outbound/scheduler (O8); both move here (moves.tsv rows tagged OPT-IN 29 Nov and [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
PRODUCT-ALLOFF 29 Nov). Placed by the tree rules (profiling.md O10): `tools/` is unpublished (PLAN.md Appendix A section 1);
an edge never imports an edge (check-graph.py), so the command line could not depend on it under `edges/`; an outbound crate
imports only domain, every edge may import it, and an outside clock or profiler client is named only in an adapter
(`client-at-adapter`).

## 5. The drafted public interface        (explains every line of api.txt; all new)

- LAYOUT 29 Nov [changed: LAYOUT 29 Nov: nu-hex 0.4.0, tm-entries.md 10d] (supersedes the bullets below where they differ): PORTS: `InstrumentsPort` (supertrait
  `ryo_measure::Instruments`, one method `lines`), `MeterLines` and `MeterLine` (the port's types.rs; derive `Clone`, `Debug`,
  `PartialEq`, `Eq`: plain-port-types). FACTORIES: ten [changed: ON-ADAPTER 29 Nov: owner "simplify it"; "No, no exception": was nine, and `InstrumentsOnService`'s two impls under PORTS]
  `factory::<dir>() -> impl InstrumentsPort` (factory-name; the adapters stay `pub(crate)`, as the scheduler's, so no adapter
  impl is a public line), `factory::on()` among them [changed: ON-ADAPTER 29 Nov: owner "simplify it"; "No, no exception": was `InstrumentsOnService<Clock, .., RunCounters>` with `new` over nine `InstrumentsPort`s]; the port's fake `InstrumentsFake` under `fixtures` (derives `Clone`, `Debug`, `Default`; its two impls).
  The private contract `fixtures::contract::{CASES, check}` (`#[cfg(test)]`, as the scheduler's) runs measure's
  `tool_contract` and parses `lines()` as METER rows; each `adapter_test.rs` and `fake_test.rs` calls `check`.

- PORTS: nine `impl <Tool> for <Adapter>` lines, each with its `Start = Unmeasured`: an adapter keeps its per-point state
  per thread inside itself (a per-thread stack pushed at `enter`, popped at `leave`), so the start value carries nothing and
  no adapter type leaks into the engine crates' signatures.
- FACTORIES: the nine adapter types (`InstrumentsClockAdapter`, `InstrumentsAllocationsAdapter`, `InstrumentsCountsAdapter`, `InstrumentsTraceAdapter`, [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
  `InstrumentsInstructionsAdapter`, `InstrumentsSamplesAdapter`, `InstrumentsHeapSnapshotAdapter`, `InstrumentsHardwareAdapter`, `InstrumentsRunCountersAdapter`), each with private fields [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
  and derived `Clone`, `Debug`; `InstrumentsOnAdapter` (every slot real); `factory::on()` [changed: ON-ADAPTER 29 Nov: owner "simplify it"; "No, no exception"] (reads `RYO_INSTRUMENTS` once: a tool not listed [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]: superseded by section 0: `factory::on()` reads nothing; it runs every tool (api.txt:10)
  returns at `enter` and writes no row; unset means every tool); one factory per adapter (`clock()` .. `hardware()`,
  `thread_cpu()`), so a caller can build any kit with `InstrumentsOff::new().with_<tool>(..)`. [changed: SIMPLER 29 Nov: owner "simplify it"]
- `InstrumentsRunCountersAdapter`: `thread_cpu` reads the calling thread's CPU (`cpu_time::ThreadTime`), as build 139's `thread_cpu`; [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
  `enter`/`leave` keep nothing; `lines` is empty (the clock keys are summed by their owners: execute's `ScanClocks`, project's
  `workers_cpu`, scheduler's `child_cpu`, lint's phases, and printed by `print_measurement`).

### 5t. Tastemaker (tm-entries.md section 10)

**Files (LAYOUT 29 Nov [changed: LAYOUT 29 Nov: nu-hex 0.4.0, tm-entries.md 10d]; PATTERN.md section 2, nu-hex 0.4.0's port and adapter parts [changed: ON-ADAPTER 29 Nov: owner "simplify it"; "No, no exception": was "port, adapter and application-service parts"]).**
```
Cargo.toml          idiomatic-sh-ryo-measure and the outside crates; one feature, fixtures = [] (test support only)
src/lib.rs          pub mod outbound;
src/outbound.rs     pub mod instruments;
src/outbound/instruments.rs          pub mod interface; pub mod types; pub(crate) mod tools; pub(crate) mod adapters; pub mod factory; fixtures under the gate
src/outbound/instruments/interface.rs        InstrumentsPort
src/outbound/instruments/types.rs            MeterLines, MeterLine
src/outbound/instruments/factory.rs          clock() .. run_counters(), on()
src/outbound/instruments/tools.rs            pub(crate) mod clock; .. pub(crate) mod run_counters;
src/outbound/instruments/tools/clock.rs      pub(crate) mod service;   (and so for each tool)
src/outbound/instruments/tools/clock/service.rs      ClockReadings; enter, leave, lines (pub(crate); counts adds outcome)
src/outbound/instruments/adapters.rs         pub(crate) mod clock; .. pub(crate) mod run_counters; pub(crate) mod on;
src/outbound/instruments/adapters/clock.rs   pub(crate) mod adapter; #[cfg(test)] mod adapter_test;   (and so for each tool)
src/outbound/instruments/adapters/clock/adapter.rs           InstrumentsClockAdapter
src/outbound/instruments/adapters/clock/adapter_test.rs
src/outbound/instruments/adapters/allocations/adapter.rs     InstrumentsAllocationsAdapter
src/outbound/instruments/adapters/allocations/adapter_test.rs
src/outbound/instruments/adapters/counts/adapter.rs          InstrumentsCountsAdapter
src/outbound/instruments/adapters/counts/adapter_test.rs
src/outbound/instruments/adapters/trace/adapter.rs           InstrumentsTraceAdapter
src/outbound/instruments/adapters/trace/adapter_test.rs
src/outbound/instruments/adapters/instructions/adapter.rs    InstrumentsInstructionsAdapter
src/outbound/instruments/adapters/instructions/adapter_test.rs
src/outbound/instruments/adapters/samples/adapter.rs         InstrumentsSamplesAdapter
src/outbound/instruments/adapters/samples/adapter_test.rs
src/outbound/instruments/adapters/heap_snapshot/adapter.rs   InstrumentsHeapSnapshotAdapter
src/outbound/instruments/adapters/heap_snapshot/adapter_test.rs
src/outbound/instruments/adapters/hardware/adapter.rs        InstrumentsHardwareAdapter
src/outbound/instruments/adapters/hardware/adapter_test.rs
src/outbound/instruments/adapters/run_counters/adapter.rs    InstrumentsRunCountersAdapter
src/outbound/instruments/adapters/run_counters/adapter_test.rs
src/outbound/instruments/adapters/on/adapter.rs              InstrumentsOnAdapter
src/outbound/instruments/adapters/on/adapter_test.rs
src/outbound/instruments/fixtures.rs         pub mod fake; #[cfg(test)] mod contract; #[cfg(test)] mod fake_test;
src/outbound/instruments/fixtures/contract.rs    CASES, check (#[cfg(test)])
src/outbound/instruments/fixtures/fake.rs        InstrumentsFake
src/outbound/instruments/fixtures/fake_test.rs
```
Was (LAYOUT 29 Nov) [changed: ON-ADAPTER 29 Nov: owner "simplify it"; "No, no exception"]: `src/application.rs`, `src/application/instruments_on.rs`,
`src/application/instruments_on/service.rs` (`InstrumentsOnService`) and `service_test.rs`; no `tools/`, each tool's code in its
adapter.
Was (ADAPTERS 29 Nov): `src/<tool>.rs` + `src/<tool>/service.rs` + `service_test.rs` per adapter, `src/instruments_on/`, and
`src/meter/types.rs`.

**Entries.** `crate-profile`, `nu-hex-profile` (tm-entries.md 10d) [changed: GAPS 29 Nov: gap 3: was `outbound-profile`, never drafted; named as the other nu-hex entries], `internal-package-allowlist` (allowed-packages = ["idiomatic-sh-ryo-measure"]).

`instruments-composed-at-edge`: this crate is the one place a real tool type is defined; no engine crate, the SDK and no
default build of the command line or of an image names it (G5). `no-local-timing`: this crate is outside the rule's scope,
stated in the rule's description: it is the one crate whose purpose is to read clocks, as `no-cell-copies` scopes out the table
and the store; the entry's `include` globs name the engine crates and so leave this crate out (tm-entries.md 10b) [changed: TIMING-SCOPE 29 Nov: owner "No, no exception": was "an outside clock is named only in an adapter here, beneath `src/outbound/instruments/adapters/`, which the entry excludes for this crate only" (LAYOUT 29 Nov)]. `every-tool-has-off (retired SIMPLER 29 Nov: one Off for the one trait)`: holds in `ryo_measure`; each adapter here implements a tool [changed: SIMPLER 29 Nov: owner "simplify it"]
whose Off is there.

## 6. Proof it brings

Each adapter and the fake pass the port's contract `fixtures::contract::check` [changed: LAYOUT 29 Nov: nu-hex 0.4.0, tm-entries.md 10d] (measure's `tool_contract`: enter and leave balanced over nested and threaded
points; and `lines()` parse as METER rows); `InstrumentsRunCountersAdapter`'s reading grows on a spinning thread; `InstrumentsOnService::new(..)` reads only the [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
listed tools (tests.tsv, 11 rows). LAYOUT 29 Nov: `InstrumentsOnService` writes every tool's rows in tool order, proved over nine fakes; the fake passes the contract (tests.tsv, 12 rows). ON-ADAPTER 29 Nov [changed: ON-ADAPTER 29 Nov: owner "simplify it"; "No, no exception"]: `InstrumentsOnAdapter` passes the contract over the real tools and writes each tool's rows in tool order (tests.tsv, 12 rows).

## 7. Perf gains it carries

None. It is never linked into a default build, so it costs the product nothing (G5).

## 8. Benchmarks that cover it

None of its own: it measures; the `*_metered` images and `benchmark-collector profile` exercise it. The cost of each real
tool at a point is not judged (it changes only the measuring images; profiling.md section 9).

PROFILING: composes nothing and takes no kit; it is the kit's real tools. No point (a point inside a tool would measure the
measuring).

## 9. Checks
IMPORTS: measure (the one trait `Instruments` its ten adapters implement, the nine tools' and `InstrumentsOnAdapter`, and `Unmeasured`; was: the nine tool contracts and `Kit`; [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"])
CROSSED: per point (each adapter's `enter`/`leave`, in a measuring composition only)

- **Directions.** outbound imports domain: measure only. Inside the crate [changed: LAYOUT 29 Nov: nu-hex 0.4.0, tm-entries.md 10d]: one layer, outbound; the adapters import the port's `tools` modules, no adapter imports another adapter [changed: ON-ADAPTER 29 Nov: owner "simplify it"; "No, no exception": was "application imports outbound (`InstrumentsOnService` holds nine `InstrumentsPort`s)"]. Outside crates: `cpu-time`, `tracing`, `tikv-jemalloc-ctl`, the
  Callgrind client requests and perf_event_open, each named only in its tool module (`tools/<tool>/service.rs`). Imported by: edges/cli (behind its `profile`
  feature only), the `*_metered` lint images, and any SDK user who opts in. Never by an engine crate or the SDK.

## 10. Decisions for the owner              (each: why; what we get; my pick)

1. The crate's place: **`crates/ryo/crates/outbound/idiomatic-sh-ryo-profile`**, by the tree rules (section 4). Recorded as
   the owner's direction (profiling.md O10: "they can turn it on if they want sure but the default must not be that"); the
   folder is my reading of the tree rules.
2. Tools chosen by the adapter passed in (ten adapters, `InstrumentsOnAdapter` among them [changed: ON-ADAPTER 29 Nov: owner "simplify it"; "No, no exception"]), no feature and no runtime list. **Adapters**.
   Decided by the owner, 29 Nov: "the "feature flags" should be different adapters passed in"; "yes you've amde it too
   comoplex simplify it" (section 0). [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]

3. ~~`InstrumentsOnService` takes its nine tools as nine type parameters (form A), not one environment (form B), against PATTERN.md
   rule 3's "more than three collaborators". **Form A**, because the adapters are `pub(crate)` (the port-module template's
   `pub(crate) mod adapters;`) and each factory answers `impl InstrumentsPort`: no edge can name an environment's associated
   types, while nine parameters are inferred from `new(factory::clock(), ..)`. Form B would make the nine adapters public
   (against the template) or make each edge restate the nine types. LAYOUT 29 Nov [changed: LAYOUT 29 Nov: nu-hex 0.4.0, tm-entries.md 10d].~~
   [superseded: ON-ADAPTER 29 Nov: owner "simplify it"; "No, no exception": no exception to PATTERN.md rule 3 is taken: there is
   no application service and no type with nine parameters; every tool at once is the tenth adapter `InstrumentsOnAdapter`
   (`factory::on()`), which calls the same crate-private `tools::<tool>::service` functions the nine single-tool adapters call
   (section 0). Nothing is left to decide.]

## 11. Not checked

- ON-ADAPTER 29 Nov: `tm check` against the TM gaps tm-entries.md 10d lists for this layout (the port spec places no `tools/`;
  nu-hex's `library-only` condition does not read a root of `pub mod outbound;` alone; `io-at-boundary` excludes `**/adapters/**`
  only, and `tools/samples/service.rs` opens perf's control FIFO); OPEN for the tm-steward.

- The real cost of each tool at a point (no timed runs).
- Whether `tikv-jemalloc-ctl` and the Callgrind client requests publish cleanly for every target the command line ships to;
  the `ryo-profile` binary is off by default, so a default install never builds them. [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
