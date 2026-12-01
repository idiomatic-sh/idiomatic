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

## 0. The design now

Owner: "yes you've amde it too comoplex simplify it"; "the "feature flags" should be different adapters passed in".

- `ryo_measure` holds only: the trait `Instruments: Clone + Send + Sync` with `type Start`,
  `enter(PointName) -> Self::Start`,
  `leave(Self::Start, RowsIn, RowsOut)`, `outcome(PointName, OutcomeName)`; the newtypes `PointName`, `RowsIn`,
  `RowsOut`,
  `OutcomeName` and the Off start `Unmeasured`; `InstrumentsOff` (zero-sized; every method an empty `#[inline]` fn; the
  product
  default); `CountingAllocator` with its counts; under `fixtures`, the test double `RecordingInstruments` and the
  contract checks `reports_every_point`, `tool_contract`.
- Not public (api.txt `# NO LONGER PUBLIC`): the nine per-tool traits (`Clock` .. `Hardware`, `RunCounters`) and
  their Offs, `Kit<C, A, N, T, I, S, H, W, R>`, `KitStart`, `AllOff`, the `with_<tool>` builders, the per-tool getters on
  `Instruments`,
  `lines` with `MeterLines`/`MeterLine` (now `ryo_profile::meter::types`), `ThreadCpu`, `RecordingCounts`,
  `RecordingKit`,
  `TickingRunCounters`. A second test double is not needed: no engine crate reads a clock any more, so nothing ticks.
- Every real tool is one adapter of `Instruments` in `ryo_profile` (outbound/profile): `InstrumentsClockAdapter`,
  `InstrumentsAllocationsAdapter`,
  `InstrumentsCountsAdapter`, `InstrumentsTraceAdapter`, `InstrumentsInstructionsAdapter`, `InstrumentsSamplesAdapter`,
  `InstrumentsHeapSnapshotAdapter`, `InstrumentsHardwareAdapter`,
  `InstrumentsRunCountersAdapter`, and `InstrumentsOnAdapter` (every tool). What is measured is decided by the adapter
  an edge passes to `new`:
  no cargo feature, no runtime tool list.
- Every service still takes `I: Instruments` through `new`; default compositions pass `InstrumentsOff`;
  `Linter::instrumented(..,
  adapter)`, the command line package's second binary `ryo-profile` and the `*_metered` images' mains pass a real one.
- Build 139's printed clock keys (`prep read_parse first second project assembly admission bound_proofs worker_cpu`):
  with no clock
  read on the trait, the engine crates no longer carry them (execute's `ScanClocks`, scheduler's `ChildCpu`, project's
  `workers_cpu` are removed); `InstrumentsRunCountersAdapter` reads thread CPU between enter and leave at the owners'
  points and prints
  them as one `CHECK_SESSION clocks` line with build 139's names; lint's `print_measurement` keeps the count keys.
- Tastemaker: `service-takes-instruments`, `instruments-composed-at-edge`, `no-local-timing`, `measure-is-pure` keep
  their meaning
  with the new names; `every-tool-has-off` is retired (one Off for the one trait). G5 is checked per binary; G6 is "the
  `ryo`
  binary links no ryo_profile code".

## 1. Owns

The contract of measuring at points: the trait `Instruments` that every measuring service is handed through its `new`,
its point, row and outcome values, the one Off `InstrumentsOff`, the std-only counting allocator, and under `fixtures`
the test double `RecordingInstruments` and the contract checks. It does not own the real tools (adapters of the
same trait in `ryo_profile`, outbound/profile, composed only by a caller who opts in), where the points are (each
crate's own `<Crate>Point`), which adapter an image composes (the edges), or anything measured out of process (the benchmarks'
collector, by crate).

## 2. On main (f4ae3bd802)

No crate. Main counted per operator with `NodeCounters` keyed by `OperatorName`, exported only under the operators
crate's `profile` cargo feature through `FileBuffers::take_counters` (operators sheet section 8; mechanisms.md M46).

## 3. On the perf branch (2a207464c)

No crate. Two clocks, each private to the code that keeps it:

- the step ledger `ryo_values::profile`: `configure` opens a file; `enter`/`leave` take a `ThreadTime` per step only
  once
  it is open, keyed by the operator's or stage's text name, with rows in and out.
  `pub fn configure(path: &Path) -> std::io::Result<()> {`  @2a207464c:crates/ryo/crates/values/src/profile.rs:19
  `pub fn enter(node: usize, input: usize) -> Option<ThreadTime> {`  @2a207464c:crates/ryo/crates/values/src/profile.rs:83
  `if OUTPUT.get().is_none() {`  @2a207464c:crates/ryo/crates/values/src/profile.rs:84
  `pub fn rows_in(rows: usize) {`  @2a207464c:crates/ryo/crates/values/src/profile.rs:102
  `pub fn leave(start: ThreadTime, kind: &str, rows: usize, ran: bool) {`  @2a207464c:crates/ryo/crates/values/src/profile.rs:113
  `configure` is called nowhere since d93a15aab4 (the images build from the workspace), so every `enter` returns
  at line 84: the ledger is dormant, and no gate image runs it. Its 48 enter/leave call sites (executor
  `check_session/hosted.rs`, `check_session/project.rs`, `check_session/replay/batch.rs`, `replay/closed_workers.rs`,
  `finish.rs`, `finish/session.rs`, `finish/session/demand.rs`) are where build 139 put points.
- the thread CPU clock of the run's phases (`ScanClocks`, M18) and of the benches, over `cpu-time`:
  `pub fn thread_cpu() -> f64 {`  @2a207464c:crates/ryo/crates/executor/src/bench_support.rs:3
  `cpu-time = "=1.0.0"`  @2a207464c:crates/ryo/Cargo.toml:55

## 4. What changed between them

Main's per-operator counters behind a feature became the tip's file ledger behind `configure`; the images stopped
calling `configure`. Neither is a contract; neither reaches every crate.

## 5. The drafted public interface        (explains every line of api.txt; all new)

```rust
// USE CASES: what every measuring service takes through `new` (generic `I: Instruments`, never `dyn`)
/// The measuring contract: every measuring service holds one, the edge picks the adapter.
pub trait Instruments: Clone + Send + Sync {
    /// What `enter` hands `leave`: a real tool's reading, or the Off's zero-sized `Unmeasured`.
    type Start;
    /// Starts measuring a point; called each time a service reaches it.
    fn enter(&self, point: PointName) -> Self::Start;
    /// Stops measuring and records the rows the point read and made.
    fn leave(&self, start: Self::Start, rows_in: RowsIn, rows_out: RowsOut);
    /// Counts one answer at a point.
    fn outcome(&self, point: PointName, outcome: OutcomeName);
}
/// `<crate>.<concept>.<point>`, made only by the crate's own `<Crate>Point` (`From`).
pub struct PointName(pub &'static str);
/// Rows a point consumed.
pub struct RowsIn(pub u64);
/// Rows a point made.
pub struct RowsOut(pub u64);
/// A counted answer; named as `pub(crate) const` items of the concept's `constants.rs`, never a literal at a call site.
pub struct OutcomeName(pub &'static str);
/// The Off's start.
pub struct Unmeasured;
// PORTS: none; `ryo_profile`'s adapters implement `Instruments`
// FACTORIES
InstrumentsOff::new() -> InstrumentsOff;  // const; zero-sized, `Start = Unmeasured`, every method an empty #[inline] fn
CountingAllocator::new(System) -> CountingAllocator<System>;   // const; std only; `counts()` -> AllocationCounts
// fixtures (feature "fixtures", test-only): RecordingInstruments::{new, events, enters}, RecordedEvents, RecordedEvent,
// EnterCount, contract::{reports_every_point, tool_contract}
```

How a crate uses it (the pattern every crate follows; its own points come from each crate's spec.md section 9):

```rust
/// The crate's own points, in its types.rs; one variant per point.
pub enum OperatorsPoint { Kernel(OperatorName), Run }
impl From<OperatorsPoint> for PointName {
    /// A const match: "operators.kernel.<word>", ..; the only place the crate writes a point's name.
    fn from(p: OperatorsPoint) -> Self { /* .. */ }
}
/// A measuring service: the adapter injected like any port.
pub struct RunService<K, T, I> { kernels: K, stops: T, instruments: I }
impl<K: Kernels, T, I: Instruments> RunService<K, T, I> {
    /// Builds the service from its collaborators and the adapter the edge picked.
    pub fn new(kernels: K, stops: T, instruments: I) -> Self { /* .. */ }
}
// inside `run`, at a point (never inside a per-cell, per-row, per-element or per-token loop):
let start = self.instruments.enter(OperatorsPoint::Run.into());
/* the step runs */
self.instruments.leave(start, RowsIn(read), RowsOut(made));
```

The edges: the product and every gate image compose `InstrumentsOff::new()` and hand a clone to every service's `new`;
a `*_metered` image, the command line's `profile` build (the `ryo-profile` binary) and an SDK user pass a real adapter
of
`ryo_profile` (outbound/profile; `InstrumentsRunCountersAdapter` among them) through the SDK's
`Linter::instrumented(.., adapter)`; tests compose `InstrumentsOff::new()` or `RecordingInstruments`. The METER row
(metered images only; the Off prints nothing) is `METER\t<point>\t<crate>\t<tool>\t<key>=<value>..` (profiling.md 1.4,
as `checks/profiling.py outputs` reads it; `<crate>` is `ryo_` and the point name's first segment); the clock's keys
`calls cpu_ns self_cpu_ns wall_ns off_cpu_ns p50_ns p90_ns p99_ns max_ns`, the allocations' `allocs alloc_bytes`, the
counts' `calls rows_in rows_out` and outcomes. The counts' `calls`, `rows_in`, `rows_out` and the clock's `cpu_ns` are
the
old ledger's runs, input, output and CPU, so STEP-COSTS reports compare.

Why each shape (PATTERN.md section 5's five tests):

- One trait, one Off: owner: "yes you've amde it too comoplex simplify it". A service names one parameter; what is
  measured is the adapter an edge passes ("the "feature flags" should be different adapters passed in").
- The Off is zero-sized with empty `#[inline]` methods, so it vanishes after monomorphisation and a product or gate
  binary pays for no tool (G1, G5).
- Generic `I: Instruments`, never `dyn`: `Start` is an associated type, so `dyn Instruments` cannot be named (PATTERN.md
  section 6).
- `leave` takes the rows always: a point that makes none passes zero, a count, not a missing value (no `Option`).
- `PointName` wraps a `&'static str` so a point costs no allocation; a crate never writes the literal at a call site,
  only its
  `<Crate>Point` through `From` (typed).
- The crate is pure (Tastemaker `measure-is-pure`): no outside crate. The clocks, the profiler clients and the run
  counters are adapters in `ryo_profile`. The one `unsafe` is `CountingAllocator`'s `unsafe impl GlobalAlloc`: the
  language makes `GlobalAlloc` an unsafe trait (settlement 4).

**Files** (domain pattern, PATTERN.md sections 2 and 3): `src/lib.rs` (the `pub mod` lines and the flat `pub use` of
every
listed item); `src/instruments.rs` (mod lines); `src/instruments/interface.rs` (`Instruments`);
`src/instruments/service.rs`
(`InstrumentsOff`); `src/instruments/types.rs` (`PointName`, `RowsIn`, `RowsOut`, `OutcomeName`, `Unmeasured`);
`src/instruments/service_test.rs`; `src/allocations.rs` (mod lines); `src/allocations/types.rs` (`AllocationCounts`,
`AllocationCalls`, `AllocationBytes`); `src/allocations/counting_allocator.rs` (mod lines);
`src/allocations/counting_allocator/value.rs` (`CountingAllocator`), `src/allocations/counting_allocator/value_test.rs`;
`src/fixtures.rs` (mod lines, behind `fixtures`); `src/fixtures/recording_instruments.rs`,
`src/fixtures/recording_instruments/service.rs`, `src/fixtures/recording_instruments/service_test.rs`,
`src/fixtures/recording_instruments/types.rs`, `src/fixtures/contract.rs`; `benches/performance.rs`.

### 5t. Tastemaker (tm-entries.md section 10)

**Files.** The concept tree (PATTERN.md sections 2 and 3); each directory's module file `<dir>.rs` holds `mod` lines
only. Beside `src/`: `Cargo.toml` (no dependencies), `benches/performance.rs`, `tests/allocation.rs`,
`tests/listing.rs`,
`tests/tastemaker.rs`.

```text
src/
├── lib.rs                          # the `pub mod` lines and the flat `pub use` of every listed item
├── instruments.rs                  # mod lines of instruments/
├── instruments/                    # the measuring contract
│   ├── interface.rs                # the trait Instruments: enter, leave, outcome
│   ├── service.rs                  # InstrumentsOff, the one Off every default composition passes
│   ├── service_test.rs             # the Off is zero-sized and keeps the tool contract
│   └── types.rs                    # PointName, RowsIn, RowsOut, OutcomeName, Unmeasured
├── allocations.rs                  # mod lines of allocations/
├── allocations/                    # the one counting allocator and its counts
│   ├── types.rs                    # AllocationCounts, AllocationCalls, AllocationBytes
│   ├── counting_allocator.rs       # mod lines: value, value_test
│   └── counting_allocator/         # the allocator value
│       ├── value.rs                # CountingAllocator, the crate's one unsafe impl GlobalAlloc
│       └── value_test.rs           # counts direct alloc and dealloc calls
├── fixtures.rs                     # mod lines, behind the test-only fixtures feature
└── fixtures/                       # test support, never in a release image
    ├── contract.rs                 # reports_every_point, tool_contract: the cases every adapter runs
    ├── recording_instruments.rs    # mod lines: service, types, service_test
    └── recording_instruments/      # the recording test double
        ├── service.rs              # RecordingInstruments: records every enter, leave and outcome
        ├── service_test.rs         # records in order, counts enters, the checks fail where they must
        └── types.rs                # RecordedEvents, RecordedEvent, EnterCount
```

**Entries.** `crate-measure`, `domain-measure`, `internal-package-allowlist` (allowed-packages = []); the workspace
rules
`measure-is-pure` holds this crate (`every-tool-has-off` is retired); `test-only-features` gains
`idiomatic-sh-ryo-measure/fixtures`.

## 6. Proof it brings

tests.tsv: `instruments_off_is_zero_sized`, `instruments_off_passes_the_tool_contract`,
`recording_instruments_records_in_order`, `recording_instruments_counts_enters_per_point`,
`reports_every_point_fails_on_an_unentered_point`, `reports_every_point_fails_on_an_unbalanced_enter`,
`counting_allocator_counts_calls_and_bytes`, `counting_allocator_counts_direct_calls`, `listing_matches`,
`tastemaker_rules_hold`. The product cost: G1 (+0.2% instructions or less per crate against build 139 with
`InstrumentsOff`) and the
real-tool gate row (gate-nocopy.md: no profile_tools or fixture symbol in a release image).

## 7. Perf gains it carries

None. It must cost nothing in the product: `InstrumentsOff` compiles away, run counters included (G1).

## 8. Benchmarks that cover it

`benches/performance.rs` (divan, harness = false): `bare_probe`, `off_probe`, `off_outcome`, `recording_probe` at N and
4N, printing
ns-per-element, ns-per-element-4n, growth-percent (Asymptote `performance/measure`); under Callgrind `off_probe`'s Ir
equals
`bare_probe`'s.

## 9. Checks

IMPORTS: none
CROSSED: per point

Outside crates: none (`measure-is-pure`). Dev: divan, the crate itself with `fixtures`. Every crate may import it
(check-graph.py: first in the domain order); it imports none. No feature but `fixtures`.

## 10. Decisions for the owner              (each: why; what we get; my pick)

1. The tools reach a crate as ports injected through every service's `new` (design "B"), not as a wrapper at the edge
   (design "A") and not as attributes on traits. **B**: each crate sees inside itself (a kernel, a stage), and the Off
   compiles away. Decided by the owner: "B".
2. One injected thing holding every tool, not one port per tool. **One injected adapter** (decision 8 makes it one
   adapter of one trait). Decided by the owner: "we should have a data structure which holds all of our tools and we
   inject that".
3. Its own crate at the bottom of the domain layer, imported by every crate, importing none, holding only the contract
   and the Off (profiling.md O1). **Yes**; the real tools are in `ryo_profile` (outbound/profile, O10).
4. One counting allocator (profiling.md O3). Settled by the coordinator (settlement 4): **here, in the crate proper**
   (`ryo_measure::allocations::counting_allocator::value::CountingAllocator`, std only, the crate's one `unsafe impl`);
   the engine crates' allocation tests take it as a dev-dependency and the `*_metered` images install it as their
   `#[global_allocator]`, one definition for both; `ryo_profile`'s allocations adapter reads its counts in the metered
   images; `test-only-features` needs no entry for the images.
5. A fourth image family (`*_metered`) composing real adapters; the bar images stay byte-for-byte `InstrumentsOff`
   (profiling.md O6). **Yes**.
6. The dormant step ledger is dropped, not moved (profiling.md O2): its columns come back as the clock's and the
   counts' METER rows. **Yes**.
7. Build 139's printed run counters (O8). **`InstrumentsRunCountersAdapter` in `ryo_profile`**, Off in the product and
   every gate image (`InstrumentsOff`); it reads thread CPU between enter and leave at the owners' points and prints the
   clock keys with build 139's names, in the measuring images only (profiling.md O9, 1.7). Decided by the owner:
   "wrong" on a run-counter tool the product turns on; "we noop them when we dont want to measure ... we're just not
   paying the price to run the tooling".
8. One trait with one Off instead of nine tool contracts in a kit. **One trait**. Decided by the owner: "yes you've
   amde it too comoplex simplify it".
9. What is measured is the adapter an edge passes in, not a cargo feature or a runtime tool list. **Adapters**.
   Decided by the owner: "the "feature flags" should be different adapters passed in".

## 11. Not checked

- The cost of each real tool at a point (no timed runs here): a thread CPU read is a system call on Linux, so a
  per-kernel point costs more than a per-file one. It changes only the metered images.
- That `InstrumentsOff` vanishes in every crate's hot path after monomorphisation: G1 and G5 (gate-nocopy.md) prove it
  at the gate,
  not here.
- Where each crate's points go: each crate's spec.md section 9 (one locked spec per crate), not this sheet.
- `Instructions`, `Samples`, `Hardware` at a point need a profiler running the process (Callgrind, perf); outside one,
  their real adapters record nothing. Their per-crate figures come out of process first (profiling.md rule 5).
