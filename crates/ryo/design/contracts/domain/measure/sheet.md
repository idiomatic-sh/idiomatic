# domain/measure

STATUS: drafted 29 Nov 2026 (PROFILING 29 Nov, bead ryo-fmx3.1.13.23.4.166.22); not agreed by the owner. New crate: every
line of api.txt is new. Package `idiomatic-sh-ryo-measure`, library `ryo_measure`, folder
`crates/ryo/crates/domain/idiomatic-sh-ryo-measure`.

Owner, 29 Nov (verbatim): "every single crate needs to have profiling for every type of profiling set on it"; "it must be
a first class thing"; "why isnt all of the profiling stuff DI'd in? why would you ever have an interface for it?"; on two
designs (A: the edge wraps injected parts; B: the tools injected into every crate through `new`, no-ops in the product):
"B"; "the tools we're injecting in are just part of the logic. we noop them when we dont want to measure"; "the way that
we inject tools, we should have a data structure which holds all of our tools and we inject that. That way we are
necessarily including all of our tools in every single instance of it."; "Yes and then this needs to be enforced for
Tastemaker".

## 0. SIMPLER and ADAPTERS 29 Nov: the design now (supersedes sections 1, 5, 6 and 9 where they speak of tools, slots or a kit) [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]

Owner, 29 Nov (verbatim): "yes you've amde it too comoplex simplify it"; then: "the "feature flags" should be different adapters passed in".

- `ryo_measure` holds only: the trait `Instruments: Clone + Send + Sync` with `type Start`, `enter(PointName) -> Self::Start`,
  `leave(Self::Start, RowsIn, RowsOut)`, `outcome(PointName, OutcomeName)`; the newtypes `PointName`, `RowsIn`, `RowsOut`,
  `OutcomeName` and the Off start `Unmeasured`; `InstrumentsOff` (zero-sized; every method an empty `#[inline]` fn; the product
  default); `CountingAllocator` with its counts, as before; under `fixtures`, the test double `RecordingInstruments` and the
  contract checks `reports_every_point`, `tool_contract`.
- Removed (api.txt NO LONGER PUBLIC, each line tagged): the nine per-tool traits (`Clock` .. `Hardware`, `RunCounters`) and their
  Offs, `Kit<C, A, N, T, I, S, H, W, R>`, `KitStart`, `AllOff`, the `with_<tool>` builders, the per-tool getters on `Instruments`,
  `lines` with `MeterLines`/`MeterLine` (now `ryo_profile::meter::types`), `ThreadCpu`, `RecordingCounts`, `RecordingKit`,
  `TickingRunCounters`. A second test double is not needed: no engine crate reads a clock any more, so nothing ticks.
- Every real tool is one adapter of `Instruments` in `ryo_profile` (outbound/profile): `InstrumentsClockAdapter`, `InstrumentsAllocationsAdapter`,
  `InstrumentsCountsAdapter`, `InstrumentsTraceAdapter`, `InstrumentsInstructionsAdapter`, `InstrumentsSamplesAdapter`, `InstrumentsHeapSnapshotAdapter`, `InstrumentsHardwareAdapter`,
  `InstrumentsRunCountersAdapter`, and `InstrumentsOnAdapter` (every tool). What is measured is decided by the adapter an edge passes to `new`: [changed: ON-ADAPTER 29 Nov: owner "simplify it": was `InstrumentsOnService`, an application service over nine adapters]
  no cargo feature, no runtime tool list.
- Every service still takes `I: Instruments` through `new`; default compositions pass `InstrumentsOff`; `Linter::instrumented(..,
  adapter)`, the command line package's second binary `ryo-profile` and the `*_metered` images' mains pass a real one.
- Build 139's printed clock keys (`prep read_parse first second project assembly admission bound_proofs worker_cpu`): with no clock
  read on the trait, the engine crates no longer carry them (execute's `ScanClocks`, scheduler's `ChildCpu`, project's
  `workers_cpu` are removed); `InstrumentsRunCountersAdapter` reads thread CPU between enter and leave at the owners' points and prints
  them as one `CHECK_SESSION clocks` line with build 139's names; lint's `print_measurement` keeps the count keys.
- Tastemaker: `service-takes-instruments`, `instruments-composed-at-edge`, `no-local-timing`, `measure-is-pure` keep their meaning
  with the new names; `every-tool-has-off` is retired (one Off for the one trait). G5 is checked per binary; G6 is "the `ryo`
  binary links no ryo_profile code".


## 1. Owns

The instruments: one injected kit, `Instruments`, that every measuring service is handed through its `new`, with one slot
per measuring tool (clock, allocations, counts, trace, instructions, samples, heap, hardware, run counters); each tool's
contract and its zero-sized `<Tool>Off`; the `Kit` value that holds one tool per slot (`InstrumentsOff`: every slot Off); the point, [changed: SIMPLER 29 Nov: owner "simplify it"]
row and outcome values; the std-only counting allocator; under `fixtures`, the test doubles (`RecordingInstruments`, `RecordingInstruments`). [changed: RECHECK-SHARED 29 Nov: O3: the allocator left `fixtures`] [changed: SIMPLER 29 Nov: owner "simplify it"]
One thing: the contracts of measuring at points. It does not own the real tools (adapters in `ryo_profile`, outbound/profile,
the one home of every real tool, composed only by a caller who opts in [changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that"]), where the points are (each crate's own `<Crate>Point`),
which kit an image composes (the edges), or anything measured out of process (the benchmarks' collector, by crate).

## 2. On main (f4ae3bd802)

No crate. Main counted per operator with `NodeCounters` keyed by `OperatorName`, exported only under the operators
crate's `profile` cargo feature through `FileBuffers::take_counters` (operators sheet section 8; mechanisms.md M46).

## 3. On the perf branch (2a207464c)

No crate. Two clocks, each private to the code that keeps it:

- the step ledger `ryo_values::profile`: `configure` opens a file; `enter`/`leave` take a `ThreadTime` per step only once
  it is open, keyed by the operator's or stage's text name, with rows in and out.
  `pub fn configure(path: &Path) -> std::io::Result<()> {`  @2a207464c:crates/ryo/crates/values/src/profile.rs:19
  `pub fn enter(node: usize, input: usize) -> Option<ThreadTime> {`  @2a207464c:crates/ryo/crates/values/src/profile.rs:83
  `if OUTPUT.get().is_none() {`  @2a207464c:crates/ryo/crates/values/src/profile.rs:84
  `pub fn rows_in(rows: usize) {`  @2a207464c:crates/ryo/crates/values/src/profile.rs:102
  `pub fn leave(start: ThreadTime, kind: &str, rows: usize, ran: bool) {`  @2a207464c:crates/ryo/crates/values/src/profile.rs:113
  `configure` is called nowhere since d93a15aab4 (26 Nov: the images build from the workspace), so every `enter` returns
  at line 84: the ledger is dormant, and no gate image has run it since. Its 48 enter/leave call sites (executor
  `check_session/hosted.rs`, `check_session/project.rs`, `check_session/replay/batch.rs`, `replay/closed_workers.rs`,
  `finish.rs`, `finish/session.rs`, `finish/session/demand.rs`) are where build 139 put points.
- the thread CPU clock of the run's phases (`ScanClocks`, M18) and of the benches, over `cpu-time`:
  `pub fn thread_cpu() -> f64 {`  @2a207464c:crates/ryo/crates/executor/src/bench_support.rs:3
  `cpu-time = "=1.0.0"`  @2a207464c:crates/ryo/Cargo.toml:55

## 4. What changed between them

Main's per-operator counters behind a feature became the tip's file ledger behind `configure`; the images stopped
calling `configure` on 26 Nov. Neither is a contract; neither reaches every crate.

## 5. The drafted public interface        (explains every line of api.txt; all new; aligned 29 Nov with profiling-beads/22-measure.md and the coordinator's settlements)

```rust
// USE CASES: the kit every measuring service takes through `new` (generic `I: Instruments`, never `dyn`)
pub trait Instruments: Clone + Send + Sync {
    type Clock: Clock; type Allocations: Allocations; type Counts: Counts; type Trace: Trace;
    type Instructions: Instructions; type Samples: Samples; type Heap: Heap; type Hardware: Hardware;
    type RunCounters: RunCounters;                                                   // O8, decided 29 Nov
    type Start;
    fn clock(&self) -> &Self::Clock;   // .. one getter per slot
    fn enter(&self, point: PointName) -> Self::Start;                                // starts every tool, clock last
    fn leave(&self, start: Self::Start, rows_in: RowsIn, rows_out: RowsOut);         // stops them in reverse
    fn outcome(&self, point: PointName, outcome: OutcomeName);                       // to the counts tool
    fn lines(&self) -> MeterLines;                                                   // every tool's METER rows
}
pub struct PointName(pub &'static str);   // `<crate>.<concept>.<point>`, made only by the crate's own `<Crate>Point` (`From`)
pub struct RowsIn(pub u64);  pub struct RowsOut(pub u64);  pub struct OutcomeName(pub &'static str);   // [changed: RECHECK-SHARED 29 Nov: N34: a crate names its `OutcomeName` values as `pub(crate) const` items of the concept's `constants.rs` beside its `<Crate>Point` (`types.rs`), each counted with `outcome(point, OUTCOME)`; never a literal at a call site, as `PointName(` is written only in types.rs]
pub struct MeterLines(pub Vec<MeterLine>);  pub struct MeterLine(pub Box<str>);  pub struct Unmeasured;
pub type InstrumentsOff = Kit<ClockOff, AllocationsOff, CountsOff, TraceOff, InstructionsOff, SamplesOff, HeapOff, HardwareOff, RunCountersOff>;   // [changed: SIMPLER 29 Nov: owner "simplify it"]
// PORTS: one contract per tool, the same shape each
pub trait Clock: Clone + Send + Sync { type Start; fn enter(&self, p: PointName) -> Self::Start;
    fn leave(&self, s: Self::Start, i: RowsIn, o: RowsOut); fn lines(&self) -> MeterLines; }
// .. Allocations, Counts (+ outcome), Trace, Instructions, Samples, Heap, Hardware,
//    RunCounters (+ thread_cpu(&self) -> ThreadCpu: build 139's printed clocks, O8)
// FACTORIES
ClockOff::new() -> Self;   // .. one zero-sized Off per tool: enter and leave #[inline] and empty, no lines
pub struct Kit<C, A, N, T, I, S, H, W, R> { .. }     // implements Instruments over its nine slots
InstrumentsOff::new() -> InstrumentsOff;                             // const   // [changed: SIMPLER 29 Nov: owner "simplify it"]
Kit::with_clock(self, clock) -> Kit<C2, A, ..>;       // .. one per slot: an edge picks tools one by one
CountingAllocator::new(System) -> CountingAllocator<System>;   // const; std only; `counts()` -> AllocationCounts [RECHECK-SHARED 29 Nov: O3: in the crate proper]
// fixtures (feature "fixtures", test-only): RecordingInstruments::{new, events, enters}, RecordedEvents, RecordedEvent,   // [changed: SIMPLER 29 Nov: owner "simplify it"]
// EnterCount, RecordingInstruments, contract::{reports_every_point, tool_contract}   // [changed: SIMPLER 29 Nov: owner "simplify it"]
```

How a crate uses it (the pattern every crate follows; its own points come from profiling-beads/):

```rust
pub enum OperatorsPoint { Kernel(OperatorName), Run, /* one per point */ }      // the crate's types.rs
impl From<OperatorsPoint> for PointName { fn from(p: OperatorsPoint) -> Self { /* a const match: "operators.kernel.<word>", .. */ } }
pub struct RunService<K, T, I> { kernels: K, stops: T, instruments: I }         // the kit injected like any port
impl<K: Kernels, T, I: Instruments> RunService<K, T, I> { pub fn new(kernels: K, stops: T, instruments: I) -> Self { .. } }
// inside `run`, at a point (never inside a per-cell, per-row, per-element or per-token loop):
let start = self.instruments.enter(OperatorsPoint::Run.into());
/* the step runs */
self.instruments.leave(start, RowsIn(read), RowsOut(made));
```

The edges: the product and every gate image compose `InstrumentsOff` (`InstrumentsOff::new()`: every slot Off, RunCounters included) [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8] [changed: SIMPLER 29 Nov: owner "simplify it"]
and hand a clone to every service's `new`; a `*_metered` image, the command line's `profile` build (the `ryo-profile` binary) and an SDK user [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
pass the real tools of `ryo_profile` (outbound/profile; `InstrumentsRunCountersAdapter` among them) through the SDK's [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
`Linter::instrumented(.., kit)` [changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that"]; tests compose `InstrumentsOff::new()` or `RecordingInstruments`. The METER row (metered images only; an Off [changed: SIMPLER 29 Nov: owner "simplify it"]
tool has no lines) is `METER\t<point>\t<crate>\t<tool>\t<key>=<value>..` (profiling.md 1.4, as `checks/profiling.py outputs` reads it; `<crate>` is `ryo_` and the point name's first segment) [changed: RECHECK 29 Nov: N8, N40: was `METER\t<tool>\t<point>\t..`]; the clock's keys `calls cpu_ns self_cpu_ns wall_ns off_cpu_ns
p50_ns p90_ns p99_ns max_ns`, the allocations' `allocs alloc_bytes`, the counts' `calls rows_in rows_out` and outcomes. The counts'
`calls`, `rows_in`, `rows_out` and the clock's `cpu_ns` are the old ledger's runs, input, output and CPU, so STEP-COSTS reports
compare.

Why each shape (PATTERN.md section 5's five tests):
- One kit, not one port per tool: the owner's "we are necessarily including all of our tools in every single instance of it".
  A service names one parameter; a new tool is a new slot, and every service has it.
- Every slot is a real tool or a zero-sized Off: the product's and gate's kit, `InstrumentsOff`, is every slot Off, so it vanishes after [changed: SIMPLER 29 Nov: owner "simplify it"]
  monomorphisation and a product or gate binary pays for no tool [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8] (G1, the new real-tool
  gate row).
- Generic `I: Instruments`, never `dyn`: the slots are associated types, so `dyn` cannot name the kit (PATTERN.md section 6).
- `leave` takes the rows always: a point that makes none passes zero, a count, not a missing value (no `Option`).
- `PointName` wraps a `&'static str` so a point costs no allocation; a crate never writes the literal at a call site, only its
  `<Crate>Point` through `From` (typed).
- The crate is pure (Tastemaker `measure-is-pure`): no outside crate. The clocks, the profiler clients and the RunCounters
  clock are adapters elsewhere (`ryo_profile`, `InstrumentsRunCountersAdapter` included [changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that"]). The one `unsafe` is the test-only [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
  `CountingAllocator`'s `unsafe impl GlobalAlloc`: the language makes `GlobalAlloc` an unsafe trait (settlement 4).

**Files** (domain pattern, PATTERN.md sections 2 and 3): `src/lib.rs` (the `pub mod` lines and the flat `pub use` of every
listed item); `src/instruments.rs` (mod lines); `src/instruments/interface.rs` (`Instruments`); `src/instruments/service.rs`
(`Kit`'s `Instruments` impl); `src/instruments/types.rs` (the point, row, outcome and line values, `Unmeasured`, `KitStart`,
`InstrumentsOff`); `src/instruments/kit.rs` (mod lines); `src/instruments/kit/value.rs` (`Kit`); per tool `src/<tool>.rs` (mod lines), [changed: SIMPLER 29 Nov: owner "simplify it"]
`src/<tool>/interface.rs` (the tool's trait), `src/<tool>/service.rs` (its Off), for the nine tools `clock`, `allocations`,
`counts`, `trace`, `instructions`, `samples`, `heap`, `hardware`, `run_counters` (and `src/run_counters/types.rs`, `ThreadCpu`);
`src/fixtures.rs` (mod lines, behind `fixtures`); `src/fixtures/recording_instruments.rs`, `src/fixtures/recording_instruments/service.rs`, [changed: SIMPLER 29 Nov: owner "simplify it"]
`src/fixtures/recording_instruments/types.rs`, `src/fixtures/ticking_run_counters.rs`, `src/fixtures/ticking_run_counters/service.rs` [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8], `src/fixtures/contract.rs`; `src/allocations/types.rs` (`AllocationCounts`, [changed: SIMPLER 29 Nov: owner "simplify it"]
`AllocationCalls`, `AllocationBytes`), `src/allocations/counting_allocator.rs` (mod lines),
`src/allocations/counting_allocator/value.rs` (`CountingAllocator`), `src/allocations/counting_allocator/value_test.rs`;
`src/instruments/kit/value_test.rs`; `benches/performance.rs`. [changed: RECHECK-SHARED 29 Nov: O3: the allocator moved from
`src/fixtures/allocation/{service,types}.rs` into the crate proper]

### 5t. Tastemaker (PROFILING 29 Nov; tm-entries.md section 10)

**Files (PROFILING 29 Nov).**
- `Cargo.toml` (no dependencies), `src/lib.rs` (the `pub mod` lines and the flat `pub use`).
- `src/instruments.rs`, `src/instruments/interface.rs`, `src/instruments/service.rs`, `src/instruments/types.rs`, `src/instruments/kit.rs`, `src/instruments/kit/value.rs`, `src/instruments/kit/value_test.rs`.
- `src/clock.rs`, `src/clock/interface.rs`, `src/clock/service.rs`; the same three for `allocations`, `counts`, `trace`, `instructions`, `samples`, `heap`, `hardware`.
- `src/run_counters.rs`, `src/run_counters/interface.rs`, `src/run_counters/service.rs`, `src/run_counters/types.rs`.
- `src/allocations/types.rs`, `src/allocations/counting_allocator.rs`, `src/allocations/counting_allocator/value.rs`, `src/allocations/counting_allocator/value_test.rs` [changed: RECHECK-SHARED 29 Nov: O3: the allocator in the crate proper].
- `src/fixtures.rs`, `src/fixtures/recording_instruments.rs`, `src/fixtures/recording_instruments/service.rs`, `src/fixtures/recording_instruments/types.rs`, `src/fixtures/ticking_run_counters.rs`, `src/fixtures/ticking_run_counters/service.rs`, `src/fixtures/contract.rs`. [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8] [changed: SIMPLER 29 Nov: owner "simplify it"]
- `benches/performance.rs`.

**Entries.** `crate-measure`, `domain-measure`, `internal-package-allowlist` (allowed-packages = []); the workspace rules
`measure-is-pure` holds this crate ([changed: GAPS 29 Nov: gap 4: `every-tool-has-off` dropped: retired SIMPLER 29 Nov]); `test-only-features` gains `idiomatic-sh-ryo-measure/fixtures`. [changed: SIMPLER 29 Nov: owner "simplify it"]

## 6. Proof it brings

tests.tsv: `all_off_is_zero_sized`, `every_off_tool_is_zero_sized`, `with_builders_replace_one_slot_and_keep_eight`,
`kit_enters_in_tool_order_and_leaves_in_reverse`, `off_lines_are_empty`, `recording_counts_records_in_order`,
`recording_counts_counts_enters_per_point`, `reports_every_point_fails_on_an_unentered_point`,
`reports_every_point_fails_on_an_unbalanced_enter`, `counting_allocator_counts_calls_and_bytes`, the listing and the
Tastemaker rules. The product cost: G1 (+0.2% instructions or less per crate against build 139 with `InstrumentsOff` [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8]) and the [changed: SIMPLER 29 Nov: owner "simplify it"]
real-tool gate row (gate-nocopy.md: no profile_tools or fixture symbol in a release image).

## 7. Perf gains it carries

None. It must cost nothing in the product: [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8]: `InstrumentsOff`'s slots, RunCounters included, compile away [was: the gate kit's Off slots compile away and its RunCounters slot reads the clock [changed: SIMPLER 29 Nov: owner "simplify it"]
build 139 already reads] (G1).

## 8. Benchmarks that cover it

`benches/performance.rs` (divan, harness = false): `bare_probe`, `off_probe`, `off_outcome`, `recording_probe` [changed: RECHECK 29 Nov: N36: + `outcome` and `lines`, the use case's other methods] [changed: GAPS 29 Nov: gap 4: was `all_off_probe`, `all_off_outcome`, `all_off_lines`: `Kit::all_off` is removed and the trait has no `lines`] at N and 4N, printing
ns-per-element, ns-per-element-4n, growth-percent (Asymptote `performance/measure`); under Callgrind `off_probe`'s Ir equals
`bare_probe`'s.

## 9. Checks
IMPORTS: none
CROSSED: per point

Outside crates: none (`measure-is-pure`). Dev: divan, the crate itself with `fixtures`. Every crate may import it
(check-graph.py: first in the domain order); it imports none. No feature but `fixtures`.

## 10. Decisions for the owner              (each: why; what we get; my pick)

1. The tools reach a crate as ports injected through every service's `new` (design "B"), not as a wrapper at the edge
   (design "A") and not as attributes on traits. **B**: each crate sees inside itself (a kernel, a stage), and the Off
   tools compile away. Decided by the owner, 29 Nov: "B".
2. One injected kit holding every tool, each slot real or Off, not one port per tool. **One kit**. Decided by the owner,
   29 Nov: "we should have a data structure which holds all of our tools and we inject that".
3. Its own crate at the bottom of the domain layer, imported by every crate, importing none, holding only contracts and
   Off types; the real tools in tools/profile_tools (profiling.md O1). **Yes**. [changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that"]: the real tools are in `ryo_profile` (outbound/profile, O10).
4. One counting allocator (profiling.md O3). Settled by the coordinator 29 Nov (settlement 4), then moved out of `fixtures`:
   **here, in the crate proper** (`ryo_measure::allocations::counting_allocator::value::CountingAllocator`, std only, the
   crate's one `unsafe impl`); the engine crates' allocation tests take it as a dev-dependency and the `*_metered` images
   install it as their `#[global_allocator]`, one definition for both; the allocations slot's real adapter in
   tools/profile_tools reads its counts in the metered images ([changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that"]: `ryo_profile`'s allocations adapter). [changed: RECHECK-SHARED 29 Nov: O3: was "here, under `fixtures`"; `test-only-features`
   then needs no entry for the images]
5. A fourth image family (`*_metered`) composing the real kit; the bar images stay byte-for-byte `InstrumentsOff` (profiling.md [changed: SIMPLER 29 Nov: owner "simplify it"]
   O6). **Yes**.
6. The dormant step ledger is dropped, not moved (profiling.md O2, revised): its columns come back as the clock's and the
   counts' METER rows. **Yes**.
7. Build 139's printed run counters (O8): **a ninth tool, `RunCounters`**, the one real slot of the product's and every gate
   image's kit (`ryo_scheduler::GateKit`), so `CHECK_SESSION` prints as build 139 and `no-local-timing` holds with no
   exception. Decided by the coordinator, 29 Nov (move, don't redesign: build 139 pays this cost already).
   [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8]: superseded by the owner's "wrong". The ninth tool stays; it is Off in the product and every gate image
   (`InstrumentsOff`), `GateKit` is withdrawn, its real adapter `InstrumentsRunCountersAdapter` lives in `ryo_profile`, and the clock keys carry a [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
   reading only in the measuring images (profiling.md O9, 1.7). `TickingRunCounters` (fixtures) lets the off-thread CPU tests
   run with no real clock.
8. One trait with one Off instead of nine tool contracts in a kit. **One trait**. Decided by the owner, 29 Nov: "yes you've
   amde it too comoplex simplify it". Decision 2's kit is superseded (section 0). [changed: SIMPLER 29 Nov: owner "simplify it"]
9. What is measured is chosen by the adapter an edge passes in, not by a cargo feature or a runtime tool list. **Adapters**.
   Decided by the owner, 29 Nov: "the "feature flags" should be different adapters passed in" (section 0). [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]

## 11. Not checked

- The cost of each real tool at a point (no timed runs here): a thread CPU read is a system call on Linux, so a
  per-kernel point costs more than a per-file one. It changes only the metered images.
- That `InstrumentsOff` vanishes in every crate's hot path after monomorphisation: G1 and G5 (gate-nocopy.md) prove it at the gate, [changed: SIMPLER 29 Nov: owner "simplify it"]
  not here.
- Where each crate's points go: profiling-beads/ (one locked spec per crate), not this sheet.
- `Instructions`, `Samples`, `Hardware` at a point need a profiler running the process (Callgrind, perf); outside one,
  their real adapters record nothing. Their per-crate figures come out of process first (profiling.md rule 5).
