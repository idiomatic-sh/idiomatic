# domain/measure

STATUS: drafted; not agreed by the owner. New crate: every line of api.txt is new. Package `idiomatic-sh-ryo-measure`,
library `ryo_measure`, folder
`crates/ryo/crates/domain/idiomatic-sh-ryo-measure`.

Owner: "every single crate needs to have profiling for every type of profiling set on it"; "it must be
a first class thing"; "why isnt all of the profiling stuff DI'd in? why would you ever have an interface for it?"; on
two
designs (A: the edge wraps injected parts; B: the tools injected into every crate through `new`, no-ops in the product):
"B"; "the tools we're injecting in are just part of the logic. we noop them when we dont want to measure"; "the way that
we inject tools, we should have a data structure which holds all of our tools and we inject that. That way we are
necessarily including all of our tools in every single instance of it."; "Yes and then this needs to be enforced for
Tastemaker".

## 0. The design

Owner: "yes you've amde it too comoplex simplify it"; "the "feature flags" should be different adapters passed in".

- `ryo_measure` holds only: the trait `Instruments: Clone + Send + Sync + 'static` with `type Start`,
  `enter(PointName) -> Self::Start`, `leave(Self::Start, RowsIn, RowsOut)`, `outcome(PointName, OutcomeName)`; the
  newtypes `PointName`, `RowsIn`, `RowsOut`, `OutcomeName` and the Off start `Unmeasured`; `InstrumentsOff` (zero-sized;
  inline enter returns Unmeasured and inline leave/outcome return unit; the product default); under `fixtures`, inside
  the `instruments` concept, the
  test double `RecordingInstruments` and the contract checks `reports_every_point`, `tool_contract`. It holds no
  allocator, because allocation tests count with `dhat`, as build 139.
- Not public (api.txt `# NO LONGER PUBLIC`): the nine per-tool traits (`Clock` .. `Hardware`, `RunCounters`) and
  their Offs, `Kit<C, A, N, T, I, S, H, W, R>`, `KitStart`, `AllOff`, the `with_<tool>` builders, the per-tool getters
  on `Instruments`, `lines` with `MeterLines`/`MeterLine` (in `ryo_profile::outbound::instruments::types`), `ThreadCpu`,
  `RecordingCounts`, `RecordingKit`, `TickingRunCounters`. No second test double: no engine crate reads a clock, so
  nothing ticks.
The public factories in `ryo_profile::outbound::instruments::factory` build the real tools. In `tools/profiler`,
`ryo-profile` can pass `factory::on(trace_file)` for clock, counts, trace, hardware and run counters. Instructions
and samples use their individual factories with external observers. Hardware reads the PMU or reports unsupported.
The sibling binary `ryo-profile-alloc` selects `factory::allocations()` or `factory::heap_snapshot()`.
The edge prints the rows returned by `lines()` and the separate clock record returned by `clocks()` on a run-clock
adapter. The live session report belongs to lint. See outbound/profile/spec.md section 10 for the package and tools.

The edge prints the separate `CHECK_SESSION clocks` record from `clocks()`: prep, read_parse, first, second, project,
assembly, admission, bound_proofs and the additional worker_cpu. Build 139 used worker_cpu in admission without
printing it. Lint owns the independent live report.

- Tastemaker: `service-takes-instruments`, `instruments-composed-at-edge`, `no-local-timing`, `measure-is-pure` keep
  their meaning with these names; `every-tool-has-off` is retired (one Off for the one trait); `domain-measure` has
  `contracts = []`. G5 is checked per binary; G6 is "the `ryo` binary links no ryo_profile code".

## 1. Owns

The contract of measuring at points: the trait `Instruments` that every measuring service is handed through its `new`,
its point, row and outcome values, the one Off `InstrumentsOff`, and under `fixtures` the test double
`RecordingInstruments` and the contract checks. It does not own the real tools (adapters of the same trait in
`ryo_profile`, outbound/profile, composed only by a caller who opts in), allocation counts (`dhat`, in each allocation
test), where the points are (each crate's own `<Crate>Point`), which adapter an image composes (the edges), or anything
measured out of process (the benchmarks' collector, by crate).

## 2. On main (f4ae3bd802)

No crate. Main counted per operator with `NodeCounters` keyed by `OperatorName`, switched on at run time by a
listening subscriber (`if counters::service::listened() == CountersListened::Listening { made.buffers.count_nodes(); }`,
f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/file_pass/service.rs:234-236) and read through
`FileBuffers::take_counters` (operators sheet section 8; mechanisms.md M46).

## 3. On the perf branch (2a207464c)

No crate. Its clocks, switches and counters, each private to the code that keeps it:

- the step ledger `ryo_values::profile`: `configure` opens a file; `enter`/`leave` take a `ThreadTime` per step only
  once
  it is open, keyed by the operator's or stage's text name, with rows in and out.
  `pub fn configure(path: &Path) -> std::io::Result<()> {`  @2a207464c:crates/ryo/crates/values/src/profile.rs:19
  `pub fn enter(node: usize, input: usize)`  @2a207464c:crates/ryo/crates/values/src/profile.rs:83
  `if OUTPUT.get().is_none() {`  @2a207464c:crates/ryo/crates/values/src/profile.rs:84
  `pub fn rows_in(rows: usize) {`  @2a207464c:crates/ryo/crates/values/src/profile.rs:102
  `pub fn leave(start: ThreadTime, kind: &str,`  @2a207464c:crates/ryo/crates/values/src/profile.rs:113
  `configure` has no caller at build 139, so every `enter` returns
  at line 84: the ledger is dormant, and no gate image runs it. It is keyed per program and phase (`scope(id, phase)`,
  profile.rs:56; the key `(query, phase, kind)`, :120), counts a run only when fresh (`metrics[0] += u64::from(ran)`,
  :122), keeps self CPU (`took.saturating_sub(frame.children)`, :125) and ignores a nested enter of the same node
  (:88). Its 46 `operators::enter`/`leave` call lines (executor `check_session/hosted.rs` 2, `check_session/project.rs`
  10, `check_session/replay/batch.rs` 12, `replay/closed_workers.rs` 4, `finish.rs` 6, `finish/session.rs` 10,
  `finish/session/demand.rs` 2; besides 4 `scope`, 1 `query`, 1 `rows_in`) are where build 139 put points.
- the thread CPU clock of the run's phases (`ScanClocks`, M18) and of the benches, over `cpu-time`:
  `pub fn thread_cpu() -> f64 {`  @2a207464c:crates/ryo/crates/executor/src/bench_support.rs:3
  `cpu-time = "=1.0.0"`  @2a207464c:crates/ryo/Cargo.toml:55
- the per-step thread clock, read only under the `VEC_STEP_TIME` environment switch
  (2a207464c:crates/ryo/crates/executor/src/finish.rs:33-39), and the sdk's `bench-hooks` cargo feature that collects
  the `CHECK_SESSION` measures (2a207464c:crates/ryo/crates/sdk/Cargo.toml:50).
- allocation counts: `dhat::Alloc` as a test's `#[global_allocator]`, read through `dhat::HeapStats::get().total_blocks`
  (2a207464c:crates/ryo/crates/core/src/outbound/scheduler/fixtures/fake.rs:53-55; `dhat = "=0.3.3"`,
  crates/ryo/Cargo.toml:40); the workspace forbids `unsafe_code` (crates/ryo/Cargo.toml:80-81).

## 4. What changed between them

Main's per-operator counters, switched on by a listening subscriber, became the tip's file ledger behind
`configure`; the images stopped calling `configure`. Neither is a contract; neither reaches every crate.

## 5. The drafted public interface        (explains every line of api.txt; all new)

```rust
// USE CASES: what every measuring service takes through `new` (generic `I: Instruments`, never `dyn`)
/// The measuring contract: every measuring service holds one, the edge picks the adapter.
pub trait Instruments: Clone + Send + Sync + 'static {
    /// What `enter` hands `leave`: a real tool's reading, or the Off's zero-sized `Unmeasured`.
    type Start;
    /// Starts measuring a point; called each time a service reaches it.
    fn enter(&self, point: PointName) -> Self::Start;
    /// Pair each enter with exactly one leave on its originating thread, innermost first, including refusals and early returns.
    fn leave(&self, start: Self::Start, rows_in: RowsIn, rows_out: RowsOut);
    /// Counts one answer at a point.
    fn outcome(&self, point: PointName, outcome: OutcomeName);
}
/// `<crate>.<point>`, dotted, first segment the crate; made only by the crate's own `<Crate>Point` (`From`).
pub struct PointName(&'static str);
/// Rows a point consumed.
pub struct RowsIn(u64);
/// Rows a point made.
pub struct RowsOut(u64);
/// A counted answer; named as `pub(crate) const` items of the concept's `constants.rs`, never a literal at a call site.
pub struct OutcomeName(&'static str);
/// The Off's start.
pub struct Unmeasured;
// PORTS: none; `ryo_profile`'s adapters implement `Instruments`
// FACTORIES
/// The zero-sized service, exported as InstrumentsOff in this module and at root.
pub struct InstrumentsService;
// fixtures (feature "fixtures", test-only), in `instruments::fixtures`: RecordingInstruments::{new, default, events,
// enters}, RecordedEvents, RecordedEvent, EnterCount, tool_contract::{reports_every_point, tool_contract}
```

How a crate uses it (the pattern every crate follows; its own points come from each crate's spec.md section 9):

```rust
/// The crate's own points, in its types.rs; one variant per point.
pub enum OperatorsPoint {
    /// Identifies the measured kernel so each kernel has its own counter.
    Kernel(OperatorName),
    /// Measures the complete run containing the kernels.
    Run,
}
impl From<OperatorsPoint> for PointName {
    /// Selects a point constant declared with PointName::literal in constants.rs.
    fn from(p: OperatorsPoint) -> Self { /* .. */ }
}
/// A measuring service: the adapter injected like any port.
pub struct RunService<K, T, I> {
    /// Executes the kernels chosen for this run.
    kernels: K,
    /// Supplies the run termination policy.
    stops: T,
    /// Measures the work through the adapter chosen by the edge.
    instruments: I,
}
impl<K: Kernels, T, I: Instruments> RunService<K, T, I> {
    /// Builds the service from its collaborators and the adapter the edge picked.
    pub fn new(kernels: K, stops: T, instruments: I) -> Self { /* .. */ }
}
// inside `run`, at a point (never inside a per-cell, per-row, per-element or per-token loop):
let start = self.instruments.enter(OperatorsPoint::Run.into());
/* the step runs */
self.instruments.leave(start, RowsIn::from(read), RowsOut::from(made));
```

The edges: the product and every plain gate image compose `InstrumentsOff::new()` and hand a clone to every service's
`new`;
a `*_metered` image, the `ryo-profile` binary and an SDK user pass a real adapter of `ryo_profile` (outbound/profile;
`InstrumentsRunCountersAdapter` among them) through the SDK's `Linter::instrumented(languages, pool, cache, adapter,
report)`; tests compose
`InstrumentsOff::new()` or `RecordingInstruments`. The METER row (metered images only; the Off prints nothing) is
`METER\t<point>\t<crate>\t<tool>\t<key>=<value>..` (profiling.md 1.4, as `checks/profiling.py outputs` reads it;
`<crate>` uses the emitting library from the crate map; sdk maps to ryo); the clock's keys `calls cpu_ns self_cpu_ns
wall_ns off_cpu_ns
p50_ns p90_ns p99_ns max_ns`, the allocations' `allocs alloc_bytes`, the counts' `calls rows_in rows_out` and outcomes.
Per point they give runs (every enter), CPU and self CPU (`self_cpu_ns` is the old ledger's CPU), rows in and rows out;
the old ledger's per-program split, its cached-read exclusion and its same-node nesting rule are not kept (decision 6).

Why each shape (PATTERN.md section 5's five tests):

- One trait, one Off: owner: "yes you've amde it too comoplex simplify it". A service names one parameter; what is
  measured is the adapter an edge passes ("the "feature flags" should be different adapters passed in").
- The Off holds no state. G1 bounds measured instructions, G5 excludes tool symbols and I11 checks isolated Ir.
- Generic `I: Instruments`, never `dyn`: the `Clone` supertrait (which requires `Sized`) makes the trait not
  object-safe, so `dyn Instruments` cannot be named (PATTERN.md section 6).
- `'static` on the trait: a factory bounded only by `I: Instruments` erases what it builds into `Arc<dyn ..>` or moves
  a clone to a worker thread; every adapter owns its state, so the bound costs nothing (fit.rs `linked`, `erase`).
- `leave` takes the rows always: a point that makes none passes zero, a count, not a missing value (no `Option`).
- `PointName` wraps a `&'static str` so a point costs no allocation; a crate never writes the literal at a call site,
  its enum conversion selects a named constant from constants.rs.
- The crate is pure (Tastemaker `measure-is-pure`): no outside crate. The clocks, the profiler clients and the run
  counters are adapters in `ryo_profile`. The crate has no `unsafe` (build 139's workspace forbids `unsafe_code`).

**Files** (domain pattern, PATTERN.md sections 2 and 3): `src/lib.rs` (README via include_str!, the `pub mod` line and
the flat `pub use` of
every listed item); `src/instruments.rs` (mod lines); `src/instruments/interface.rs` (`Instruments`);
`src/instruments/service.rs` (`InstrumentsService` aliased as `InstrumentsOff`); `src/instruments/types.rs`
(`PointName`, `RowsIn`, `RowsOut`,
`OutcomeName`, `Unmeasured`); `src/instruments/service_test.rs`; `src/instruments/fixtures.rs` (mod lines, behind
`fixtures`); `src/instruments/fixtures/recording_instruments.rs`, `.../recording_instruments/service.rs`,
`.../recording_instruments/service_test.rs`, `.../recording_instruments/types.rs`,
`src/instruments/fixtures/tool_contract.rs`; `benches/performance.rs`.

### 5t. Tastemaker (tm-entries.md section 10)

**Files.** The concept tree (PATTERN.md sections 2 and 3); each directory's module file `<dir>.rs` holds `mod` lines
only. Beside `src/`: `README.md` (crate-readme template with runnable Off example), `Cargo.toml` (no dependencies),
`benches/performance.rs`, `tests/listing.rs`, `tests/tastemaker.rs`.

```text
src/
├── cases.rs                            # shared test-only CASES runner support
├── lib.rs                              # the `pub mod` line and the flat `pub use` of every listed item
├── instruments.rs                      # mod lines of instruments/ (fixtures behind the fixtures feature)
└── instruments/                        # the measuring contract, the one concept
    ├── point_name.rs  # mod lines: value and test-only value_test
    ├── point_name/{value.rs,value_test.rs}  # opaque value and cases
    ├── rows_in.rs  # mod lines: value and test-only value_test
    ├── rows_in/{value.rs,value_test.rs}  # opaque value and cases
    ├── rows_out.rs  # mod lines: value and test-only value_test
    ├── rows_out/{value.rs,value_test.rs}  # opaque value and cases
    ├── outcome_name.rs  # mod lines: value and test-only value_test
    ├── outcome_name/{value.rs,value_test.rs}  # opaque value and cases
    ├── interface.rs                    # the trait Instruments: enter, leave, outcome
    ├── service.rs                      # InstrumentsService, exported as InstrumentsOff; the one Off every default composition passes
    ├── service_test.rs                 # the Off is zero-sized and keeps the tool contract
    ├── types.rs                        # PointName, RowsIn, RowsOut, OutcomeName, Unmeasured
    ├── fixtures.rs                     # mod lines: recording_instruments, tool_contract
    └── fixtures/                       # test support, never in a release image
        ├── tool_contract.rs            # reports_every_point, tool_contract: the cases every adapter runs
        ├── recording_instruments.rs    # mod lines: service, types, service_test
        └── recording_instruments/      # the recording test double
            ├── enter_count.rs  # mod lines: value and test-only value_test
            ├── enter_count/{value.rs,value_test.rs}  # opaque value and cases
            ├── service.rs              # RecordingInstruments: records every enter, leave and outcome
            ├── service_test.rs         # records in order, counts enters, the checks fail where they must
            └── types.rs                # RecordedEvents, RecordedEvent, EnterCount
```

**Entries.** `crate-measure`, `domain-measure` (`contracts = []`: `instruments/` is a concept with its service, the
Off), `internal-package-allowlist` (allowed-packages = []); `measure-is-pure` uses no-normal-dependencies for all
normal declarations
(`every-tool-has-off` is retired); `test-only-features` gains `idiomatic-sh-ryo-measure/fixtures`.

## 6. Proof it brings

tests.tsv: `succeeds [zero_sized]`, `succeeds [tool_contract]`,
`recording_instruments_records_in_order`, `recording_instruments_counts_enters_per_point`,
`reports_every_point_fails_on_an_unentered_point`, `reports_every_point_fails_on_an_unbalanced_enter`,
`reports_every_point_passes_interleaved_workers`, `listing_matches`, `tastemaker_rules_hold`. Each opaque value also
has a round-trip CASES row. The product cost: G1
(+0.2% instructions or less on TOTAL and each eligible non-std crate reaching 1% against build 139 with
`InstrumentsOff`) and the real-tool gate row
(gate-nocopy.md: no profile_tools or fixture symbol in a release image). Compile probes: `fit.rs`.

## 7. Perf gains it carries

None. It must cost nothing in the product: `InstrumentsOff` compiles away, run counters included (G1).

## 8. Benchmarks that cover it

`benches/performance.rs` (divan, harness = false): `bare_probe`, `off_probe`, `off_outcome`, `recording_probe` at N and
4N, printing ns-per-element, ns-per-element-4n, growth-percent (Asymptote `performance/measure`); under Callgrind
`off_probe`'s instructions equal `bare_probe`'s (brief.md I11).

## 9. Checks

IMPORTS: none
CROSSED: per point

Outside crates: none (`measure-is-pure`). Dev: divan, the crate itself with `features = ["fixtures"]`. Measured
services receive Instruments. Languages import its language-contract re-export. Table and symbols have no normal
dependency on measure. No feature but `fixtures`; the stubs carry it
(checks/stub-workspace.py:39-41), and a dev-dependency on idiomatic-sh-ryo-measure always names
`features = ["fixtures"]`.

## 10. Decisions for the owner              (each: why; what we get; my pick)

1. The tools reach a crate as ports injected through every service's `new` (design "B"), not as a wrapper at the edge
   (design "A") and not as attributes on traits. **B**: each crate sees inside itself (a kernel, a stage), and the Off
   compiles away. Decided by the owner: "B".
2. One injected thing holding every tool, not one port per tool. **One injected adapter** (decision 8 makes it one
   adapter of one trait). Decided by the owner: "we should have a data structure which holds all of our tools and we
   inject that".
3. Measured services receive Instruments. Languages import its language-contract re-export. Table and symbols have no
   normal dependency on measure.
4. Where allocation counts come from (profiling.md O3). **`dhat`, as build 139**: each allocation test's binary
   declares `#[global_allocator] static ALLOC: dhat::Alloc = dhat::Alloc;` and reads
   `dhat::HeapStats::get().total_blocks`; this crate holds no allocator. The code's way:
   2a207464c:crates/ryo/Cargo.toml:80-81 (`unsafe_code = "forbid"`) and
   core/src/outbound/scheduler/fixtures/fake.rs:53-55.
5. A fourth image family (`*_metered`) composing real adapters; the bar images stay byte-for-byte `InstrumentsOff`
   (profiling.md O6). **Yes**.
6. The dormant step ledger is dropped, not moved (profiling.md O2): runs, CPU and self CPU, rows in and rows out per
   point come back as the clock's and the counts' METER rows; its per-program split, cached-read exclusion and
   same-node nesting rule are not kept. **Yes**.
7. The edge prints the separate `CHECK_SESSION clocks` record from `clocks()`: prep, read_parse, first, second,
   project, assembly, admission, bound_proofs and the additional worker_cpu. Build 139 used worker_cpu in admission
   without printing it. Lint owns the independent live report. Decided by the owner:
   "wrong" on a run-counter tool the product turns on; "we noop them when we dont want to measure ... we're just not
   paying the price to run the tooling".
8. One trait with one Off instead of nine tool contracts in a kit. **One trait**. Decided by the owner: "yes you've
   amde it too comoplex simplify it".
9. What is measured is the adapter an edge passes in, not a cargo feature or a runtime tool list. **Adapters**.
   Decided by the owner: "the "feature flags" should be different adapters passed in".
10. Where the `'static` bound every erasing caller needs is written. **On the trait**
    (`Instruments: Clone + Send + Sync + 'static`); no caller writes `I: 'static`. One bound instead of one per factory
    line; every adapter owns its state (fit.rs `linked`, `erase`).
11. Where the test double and the contract cases live. **Inside the `instruments` concept**: `src/instruments/fixtures/`
    (`recording_instruments/`, `tool_contract.rs`), under `fixtures`; the domain spec places every `src/<dir>` as a
    concept, and a non-contract concept holds `fixtures/{*fixture}` but not `fixtures/contract.rs`.
12. What `reports_every_point` checks. **Each listed point entered; each point's enters equal its leaves**; no nesting
    check across points, because a multi-worker fixture interleaves balanced points and `RecordedEvent` carries no
    thread.

## 11. Not checked

- The cost of each real tool at a point (no timed runs here): a thread CPU read is a system call on Linux, so a
  per-kernel point costs more than a per-file one. It changes only the metered images.
- G1 bounds workload instructions and G5 checks symbols. I11 tests exact Ir for isolated fixed work.
- Instructions and samples require external observers. Hardware reads the PMU or reports unsupported.
