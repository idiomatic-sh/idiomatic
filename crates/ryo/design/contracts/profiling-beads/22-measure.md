# ryo-fmx3.1.13.23.4.166.22: domain/measure

SIMPLER and ADAPTERS 29 Nov (owner: "yes you've amde it too comoplex simplify it"; "the "feature flags" should be different adapters passed in"): this locked spec reads with the one-trait design (profiling.md, top): "the kit" is the injected `I: Instruments` adapter, `Kit::all_off()`/`AllOff` is `InstrumentsOff`, a real tool is a `ryo_profile` adapter passed by an edge (no `profile` feature, no `with_<tool>`, no `RunCounters` slot, no `thread_cpu` read in an engine crate). [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]


[superseded: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: the product and gate images compose `AllOff` (every slot Off, RunCounters included); `GateKit` is withdrawn; `ThreadCpuClock` and every real tool live in the published crate `ryo_profile` (outbound/profile, OPT-IN 29 Nov: "they can turn it on if they want sure but the default must not be that"); profiling.md O9, O10 and section 1.7 govern where this page says otherwise; this page is kept as the record]
OWNS: the measuring contract every crate is handed: one injected kit (`Instruments`) holding all eight tools, each slot a real tool or its zero-sized Off, and the typed point a crate names when it enters and leaves a piece of work. (New crate: no summary.md yet. The nearest page, `edges/measure/{api.txt, sheet.md}`, drafts design A, the `Timed<T>` decorators. Design B and the AMENDMENT replace it; see "Removed profiling code".)
INJECTED TODAY: nothing. The crate is new, and it holds no service, so nothing is injected into it. Its kit is what every other crate takes through `new`.
Folder `crates/ryo/crates/domain/idiomatic-sh-ryo-measure`, package `idiomatic-sh-ryo-measure`, library `ryo_measure`, spec `idiomatic.arch/domain@0.1.0`. It has no `[dependencies]` at all: no Ryo crate and no outside crate (`measure-is-pure`). The only dev-dependency is `divan`, for the bench.

## Parts (one row each; every candidate considered, including the ones that stay private)
The crate has no work of its own to point. Its parts are the tools and the kit, and they are listed so that each one's place and the reason for it can be checked.

| Point or part | Today's code (TIP path:line) | Crossed per | Decision | Point name / trait | Rows counted | Lever ids (levers.md) |
|---|---|---|---|---|---|---|
| the kit itself | crates/ryo/crates/values/src/profile.rs:83 (`enter` returns `Option<ThreadTime>`: the dormant ledger was a global switch, not an injected part) | per point of every crate | inject (swappable) | `ryo_measure::Instruments`, `Kit<C, A, N, T, I, S, H, W>` | rows in/out passed through to each tool | L18 |
| clock tool (thread CPU, wall, latency histogram) | crates/ryo/crates/executor/src/bench_support.rs:3 (`thread_cpu`); crates/ryo/crates/values/src/profile.rs:3 (`cpu_time::ThreadTime`) | per point | inject (swappable) | `Clock` / `ClockOff` | - | L18 |
| allocations tool (calls, bytes) | crates/ryo/crates/executor/benches/lint_image/allocator.rs:22 (the image's `#[global_allocator]`; no counting allocator at the tip) | per point | inject (swappable) | `Allocations` / `AllocationsOff` | - | L34, L35 |
| counts tool (calls, rows in/out, outcomes) | crates/ryo/crates/values/src/profile.rs:102 (`rows_in`), :113 (`leave(.., rows, ran)`) | per point | inject (swappable) | `Counts` / `CountsOff` | rows in, rows out, outcomes | - |
| trace tool (spans for tracing viewers) | crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:604 (`tracing::info_span!("compile")`) | per point | inject (swappable) | `Trace` / `TraceOff` | - | - |
| instructions tool (Callgrind collection around a point) | crates/ryo/crates/benchmark/profile_tools/src/lib.rs:130 (Cachegrind over the whole process; nothing at a point today) | per point | inject (swappable) | `Instructions` / `InstructionsOff` | - | L44, L45 |
| samples tool (perf markers) | crates/ryo/crates/benchmark/profile_tools/src/lib.rs:43 (`Observer::Samples`, whole process) | per point | inject (swappable) | `Samples` / `SamplesOff` | - | L44 |
| heap tool (heap snapshot at a point) | crates/ryo/crates/benchmark/profile_tools/src/lib.rs:45 (`Observer::Heap`, whole process) | per point | inject (swappable) | `Heap` / `HeapOff` | - | L15, L35 |
| hardware tool (cache and branch counters where supported) | crates/ryo/crates/benchmark/profile_tools/src/lib.rs:135 (`--cache-sim=no`), :136 (`--branch-sim=no`) | per point | inject (swappable) | `Hardware` / `HardwareOff` | - | - |
| the ledger's per-thread table | crates/ryo/crates/values/src/profile.rs:40 (`thread_local! STATE`) | per point | none: per-element | moves as a mechanism into `tools/profile_tools`' clock (bead .23); nothing of it stays here | - | - |
| the ledger's file output | crates/ryo/crates/values/src/profile.rs:13 (`static OUTPUT`), :19 (`configure`), :137 (`flush`) | per run | none: per-element | dropped (O2: `configure` is called nowhere since d93a15aab4); lines now come from `Instruments::lines` | - | - |

Nothing in this crate runs per cell, row, element or token. Off methods are empty, and the real tools are not here.

## Constructors after
The crate has no service and so no `<Concept>Service::new`. The only constructors are the kit's:
```
pub const fn ryo_measure::instruments::kit::value::Kit::all_off() -> ryo_measure::instruments::types::AllOff  [new: PROFILING-DI 29 Nov: the kit with every slot Off; what the product, every gate image and every engine test composes; `impl Kit<ClockOff, AllocationsOff, CountsOff, TraceOff, InstructionsOff, SamplesOff, HeapOff, HardwareOff>`]
pub fn ryo_measure::instruments::kit::value::Kit::with_clock<C2: ryo_measure::clock::interface::Clock>(self, C2) -> ryo_measure::instruments::kit::value::Kit<C2, A, N, T, I, S, H, W>  [new: PROFILING-DI 29 Nov: replaces one slot; the other seven are moved over unchanged]
pub fn ryo_measure::instruments::kit::value::Kit::with_allocations<A2: ryo_measure::allocations::interface::Allocations>(self, A2) -> ryo_measure::instruments::kit::value::Kit<C, A2, N, T, I, S, H, W>  [new: PROFILING-DI 29 Nov]
pub fn ryo_measure::instruments::kit::value::Kit::with_counts<N2: ryo_measure::counts::interface::Counts>(self, N2) -> ryo_measure::instruments::kit::value::Kit<C, A, N2, T, I, S, H, W>  [new: PROFILING-DI 29 Nov]
pub fn ryo_measure::instruments::kit::value::Kit::with_trace<T2: ryo_measure::trace::interface::Trace>(self, T2) -> ryo_measure::instruments::kit::value::Kit<C, A, N, T2, I, S, H, W>  [new: PROFILING-DI 29 Nov]
pub fn ryo_measure::instruments::kit::value::Kit::with_instructions<I2: ryo_measure::instructions::interface::Instructions>(self, I2) -> ryo_measure::instruments::kit::value::Kit<C, A, N, T, I2, S, H, W>  [new: PROFILING-DI 29 Nov]
pub fn ryo_measure::instruments::kit::value::Kit::with_samples<S2: ryo_measure::samples::interface::Samples>(self, S2) -> ryo_measure::instruments::kit::value::Kit<C, A, N, T, I, S2, H, W>  [new: PROFILING-DI 29 Nov]
pub fn ryo_measure::instruments::kit::value::Kit::with_heap<H2: ryo_measure::heap::interface::Heap>(self, H2) -> ryo_measure::instruments::kit::value::Kit<C, A, N, T, I, S, H2, W>  [new: PROFILING-DI 29 Nov]
pub fn ryo_measure::instruments::kit::value::Kit::with_hardware<W2: ryo_measure::hardware::interface::Hardware>(self, W2) -> ryo_measure::instruments::kit::value::Kit<C, A, N, T, I, S, H, W2>  [new: PROFILING-DI 29 Nov]
```

## Traits added
The full listing, in api.txt form (USE CASES / PORTS / FACTORIES). Every line is `[new: PROFILING-DI 29 Nov]`. Every tool trait has the same three methods so that a slot type-checks only against its own tool. Counts adds `outcome`.
```
# idiomatic-sh-ryo-measure  library ryo_measure
# Owns: the injected measuring kit and its typed points. Imports nothing. Holds only contracts and zero-sized Off tools.
# Concepts: instruments/ (interface.rs, service.rs, types.rs, kit/value.rs), clock/, allocations/, counts/, trace/,
# instructions/, samples/, heap/, hardware/ (each interface.rs, service.rs with its <Tool>Off), fixtures/ (feature "fixtures").

# USE CASES
pub trait ryo_measure::instruments::interface::Instruments: core::clone::Clone + core::marker::Send + core::marker::Sync  [new: PROFILING-DI 29 Nov: the kit every service takes through `new`, generic, never dyn; CROSSED per point (per call, request, file, job or step; never per cell, row, element or token)]
pub type ryo_measure::instruments::interface::Instruments::Clock: ryo_measure::clock::interface::Clock  [new: PROFILING-DI 29 Nov]
pub type ryo_measure::instruments::interface::Instruments::Allocations: ryo_measure::allocations::interface::Allocations  [new: PROFILING-DI 29 Nov]
pub type ryo_measure::instruments::interface::Instruments::Counts: ryo_measure::counts::interface::Counts  [new: PROFILING-DI 29 Nov]
pub type ryo_measure::instruments::interface::Instruments::Trace: ryo_measure::trace::interface::Trace  [new: PROFILING-DI 29 Nov]
pub type ryo_measure::instruments::interface::Instruments::Instructions: ryo_measure::instructions::interface::Instructions  [new: PROFILING-DI 29 Nov]
pub type ryo_measure::instruments::interface::Instruments::Samples: ryo_measure::samples::interface::Samples  [new: PROFILING-DI 29 Nov]
pub type ryo_measure::instruments::interface::Instruments::Heap: ryo_measure::heap::interface::Heap  [new: PROFILING-DI 29 Nov]
pub type ryo_measure::instruments::interface::Instruments::Hardware: ryo_measure::hardware::interface::Hardware  [new: PROFILING-DI 29 Nov]
pub type ryo_measure::instruments::interface::Instruments::Start  [new: PROFILING-DI 29 Nov: what `enter` hands `leave`: every tool's start (zero-sized for AllOff)]
pub fn ryo_measure::instruments::interface::Instruments::clock(&self) -> &Self::Clock  [new: PROFILING-DI 29 Nov: one getter per tool; CROSSED rarely (a crate reaches one tool only to read it in a test)]
pub fn ryo_measure::instruments::interface::Instruments::allocations(&self) -> &Self::Allocations  [new: PROFILING-DI 29 Nov]
pub fn ryo_measure::instruments::interface::Instruments::counts(&self) -> &Self::Counts  [new: PROFILING-DI 29 Nov]
pub fn ryo_measure::instruments::interface::Instruments::trace(&self) -> &Self::Trace  [new: PROFILING-DI 29 Nov]
pub fn ryo_measure::instruments::interface::Instruments::instructions(&self) -> &Self::Instructions  [new: PROFILING-DI 29 Nov]
pub fn ryo_measure::instruments::interface::Instruments::samples(&self) -> &Self::Samples  [new: PROFILING-DI 29 Nov]
pub fn ryo_measure::instruments::interface::Instruments::heap(&self) -> &Self::Heap  [new: PROFILING-DI 29 Nov]
pub fn ryo_measure::instruments::interface::Instruments::hardware(&self) -> &Self::Hardware  [new: PROFILING-DI 29 Nov]
pub fn ryo_measure::instruments::interface::Instruments::enter(&self, ryo_measure::instruments::types::PointName) -> Self::Start  [new: PROFILING-DI 29 Nov: drives every tool at once: hardware, samples, instructions, heap, trace, counts, allocations, then clock last, so that no tool times another's cost; CROSSED per point]
pub fn ryo_measure::instruments::interface::Instruments::leave(&self, Self::Start, ryo_measure::instruments::types::RowsIn, ryo_measure::instruments::types::RowsOut)  [new: PROFILING-DI 29 Nov: the reverse order; CROSSED per point]
pub fn ryo_measure::instruments::interface::Instruments::outcome(&self, ryo_measure::instruments::types::PointName, ryo_measure::instruments::types::OutcomeName)  [new: PROFILING-DI 29 Nov: forwards to the counts tool (a refusal, a found or missing kept record); CROSSED per point]
pub fn ryo_measure::instruments::interface::Instruments::lines(&self) -> ryo_measure::instruments::types::MeterLines  [new: PROFILING-DI 29 Nov: every tool's METER rows in tool order; empty for every Off tool; CROSSED once per run, by an edge]
pub struct ryo_measure::instruments::types::PointName(pub &'static str)  [new: PROFILING-DI 29 Nov: a stable dotted name, `<crate>.<concept>.<phase>` ("lint.lint.load"); each crate maps its own `<Crate>Point` enum into it with `From`; never a language or rule name]
pub struct ryo_measure::instruments::types::RowsIn(pub u64)  [new: PROFILING-DI 29 Nov: rows a point consumed; `RowsIn(0)` where the crate makes no rows]
pub struct ryo_measure::instruments::types::RowsOut(pub u64)  [new: PROFILING-DI 29 Nov: rows a point made]
pub struct ryo_measure::instruments::types::OutcomeName(pub &'static str)  [new: PROFILING-DI 29 Nov: a counted answer ("refused", "found", "missing")]
pub struct ryo_measure::instruments::types::MeterLines(pub Vec<ryo_measure::instruments::types::MeterLine>)  [new: PROFILING-DI 29 Nov]
pub struct ryo_measure::instruments::types::MeterLine(pub Box<str>)  [new: PROFILING-DI 29 Nov: one `METER\t<point>\t<crate>\t<tool>\t<key>=<value>..` row without its line end (profiling.md 1.4's keys, plus the tool column)]  [changed: RECHECK-SHARED 29 Nov: the one METER row format, as profiling.md 1.4, domain/measure api.txt and `checks/profiling.py outputs` read it; was `METER\t<tool>\t<point>\t..`]
pub struct ryo_measure::instruments::types::Unmeasured  [new: PROFILING-DI 29 Nov: the zero-sized start of every Off tool]
pub struct ryo_measure::instruments::types::KitStart<C: ryo_measure::clock::interface::Clock, A: ryo_measure::allocations::interface::Allocations, N: ryo_measure::counts::interface::Counts, T: ryo_measure::trace::interface::Trace, I: ryo_measure::instructions::interface::Instructions, S: ryo_measure::samples::interface::Samples, H: ryo_measure::heap::interface::Heap, W: ryo_measure::hardware::interface::Hardware> { pub clock: C::Start, pub allocations: A::Start, pub counts: N::Start, pub trace: T::Start, pub instructions: I::Start, pub samples: S::Start, pub heap: H::Start, pub hardware: W::Start }  [new: PROFILING-DI 29 Nov: `Kit`'s `Start`]
pub type ryo_measure::instruments::types::AllOff = ryo_measure::instruments::kit::value::Kit<ryo_measure::clock::service::ClockOff, ryo_measure::allocations::service::AllocationsOff, ryo_measure::counts::service::CountsOff, ryo_measure::trace::service::TraceOff, ryo_measure::instructions::service::InstructionsOff, ryo_measure::samples::service::SamplesOff, ryo_measure::heap::service::HeapOff, ryo_measure::hardware::service::HardwareOff>  [new: PROFILING-DI 29 Nov: zero-sized; every method inlined and empty]
pub struct ryo_measure::instruments::kit::value::Kit<C, A, N, T, I, S, H, W> { .. }  [new: PROFILING-DI 29 Nov: eight private slots, one per tool]
impl<C: Clock, A: Allocations, N: Counts, T: Trace, I: Instructions, S: Samples, H: Heap, W: Hardware> ryo_measure::instruments::interface::Instruments for ryo_measure::instruments::kit::value::Kit<C, A, N, T, I, S, H, W>  [new: PROFILING-DI 29 Nov: in instruments/service.rs; `Start = KitStart<C, A, N, T, I, S, H, W>`; every method `#[inline]`]
impl<..> core::clone::Clone, core::fmt::Debug for ryo_measure::instruments::kit::value::Kit<C, A, N, T, I, S, H, W>  [new: PROFILING-DI 29 Nov: derived]
impl core::marker::Copy, core::default::Default for ryo_measure::instruments::types::AllOff  [new: PROFILING-DI 29 Nov: derived through the eight Off types]
# No conversion from a Ryo type is defined here (the crate imports none): `From<ryo_table::RowCount> for RowsIn` and `for RowsOut` live in table, which imports measure.

# PORTS (the eight tool contracts; real adapters live in tools/profile_tools, bead .23)
pub trait ryo_measure::clock::interface::Clock: core::clone::Clone + core::marker::Send + core::marker::Sync  [new: PROFILING-DI 29 Nov: thread CPU, wall and a log2 latency histogram per point; CROSSED per point]
pub type ryo_measure::clock::interface::Clock::Start  [new: PROFILING-DI 29 Nov]
pub fn ryo_measure::clock::interface::Clock::enter(&self, ryo_measure::instruments::types::PointName) -> Self::Start  [new: PROFILING-DI 29 Nov]
pub fn ryo_measure::clock::interface::Clock::leave(&self, Self::Start, ryo_measure::instruments::types::RowsIn, ryo_measure::instruments::types::RowsOut)  [new: PROFILING-DI 29 Nov]
pub fn ryo_measure::clock::interface::Clock::lines(&self) -> ryo_measure::instruments::types::MeterLines  [new: PROFILING-DI 29 Nov]
pub trait ryo_measure::allocations::interface::Allocations: Clone + Send + Sync  (Start, enter, leave, lines: the same four lines as Clock)  [new: PROFILING-DI 29 Nov: allocator calls and bytes on the calling thread between enter and leave]
pub trait ryo_measure::counts::interface::Counts: Clone + Send + Sync  (Start, enter, leave, lines as Clock)  [new: PROFILING-DI 29 Nov: calls, rows in, rows out]
pub fn ryo_measure::counts::interface::Counts::outcome(&self, ryo_measure::instruments::types::PointName, ryo_measure::instruments::types::OutcomeName)  [new: PROFILING-DI 29 Nov: outcome counts per point]
pub trait ryo_measure::trace::interface::Trace: Clone + Send + Sync  (Start, enter, leave, lines as Clock)  [new: PROFILING-DI 29 Nov: one span per point for standard viewers (tracing-chrome, tracing-flame); lines empty: a viewer reads the spans]
pub trait ryo_measure::instructions::interface::Instructions: Clone + Send + Sync  (Start, enter, leave, lines as Clock)  [new: PROFILING-DI 29 Nov: switches Callgrind collection on at enter and off at leave, so a run started with --collect-atstart=no counts only the points]
pub trait ryo_measure::samples::interface::Samples: Clone + Send + Sync  (Start, enter, leave, lines as Clock)  [new: PROFILING-DI 29 Nov: marks enter and leave for perf (a control-fifo enable/disable, or a marker the report groups by)]
pub trait ryo_measure::heap::interface::Heap: Clone + Send + Sync  (Start, enter, leave, lines as Clock)  [new: PROFILING-DI 29 Nov: a heap snapshot (live bytes, peak) at leave]
pub trait ryo_measure::hardware::interface::Hardware: Clone + Send + Sync  (Start, enter, leave, lines as Clock)  [new: PROFILING-DI 29 Nov: cycles, instructions, cache and branch misses where the PMU is supported; its lines say `unsupported`, never a number, where it is not (O5)]
pub struct ryo_measure::clock::service::ClockOff  [new: PROFILING-DI 29 Nov: zero-sized; `Start = Unmeasured`; enter, leave `#[inline]` and empty; lines `MeterLines(Vec::new())` (no allocation)]
pub struct ryo_measure::allocations::service::AllocationsOff  [new: PROFILING-DI 29 Nov: as ClockOff]
pub struct ryo_measure::counts::service::CountsOff  [new: PROFILING-DI 29 Nov: as ClockOff; `outcome` empty]
pub struct ryo_measure::trace::service::TraceOff  [new: PROFILING-DI 29 Nov: as ClockOff]
pub struct ryo_measure::instructions::service::InstructionsOff  [new: PROFILING-DI 29 Nov: as ClockOff]
pub struct ryo_measure::samples::service::SamplesOff  [new: PROFILING-DI 29 Nov: as ClockOff]
pub struct ryo_measure::heap::service::HeapOff  [new: PROFILING-DI 29 Nov: as ClockOff]
pub struct ryo_measure::hardware::service::HardwareOff  [new: PROFILING-DI 29 Nov: as ClockOff]
impl ryo_measure::clock::interface::Clock for ryo_measure::clock::service::ClockOff  (and one impl per tool for its Off)  [new: PROFILING-DI 29 Nov]
impl core::clone::Clone, core::marker::Copy, core::fmt::Debug, core::default::Default, core::cmp::PartialEq, core::cmp::Eq for each <Tool>Off and for Unmeasured  [new: PROFILING-DI 29 Nov: derived]

# FACTORIES (not a contract)
pub const fn ryo_measure::instruments::kit::value::Kit::all_off() -> ryo_measure::instruments::types::AllOff  [new: PROFILING-DI 29 Nov]
pub fn ryo_measure::instruments::kit::value::Kit::with_<tool>(..)  (the eight builders under "Constructors after")  [new: PROFILING-DI 29 Nov]

# fixtures (feature "fixtures", test-only-features; never in a release image)
pub struct ryo_measure::fixtures::RecordingCounts { .. }  [new: PROFILING-DI 29 Nov: a Counts tool that records every enter, leave (with rows) and outcome in order, behind a shared handle; std only]
pub fn ryo_measure::fixtures::RecordingCounts::new() -> Self  [new: PROFILING-DI 29 Nov]
pub fn ryo_measure::fixtures::RecordingCounts::events(&self) -> ryo_measure::fixtures::RecordedEvents  [new: PROFILING-DI 29 Nov]
pub struct ryo_measure::fixtures::RecordedEvents(pub Vec<ryo_measure::fixtures::RecordedEvent>)  [new: PROFILING-DI 29 Nov]
pub enum ryo_measure::fixtures::RecordedEvent { Entered(PointName), Left(PointName, RowsIn, RowsOut), Answered(PointName, OutcomeName) }  [new: PROFILING-DI 29 Nov]
pub type ryo_measure::fixtures::RecordingKit = ryo_measure::instruments::kit::value::Kit<ClockOff, AllocationsOff, ryo_measure::fixtures::RecordingCounts, TraceOff, InstructionsOff, SamplesOff, HeapOff, HardwareOff>  [new: PROFILING-DI 29 Nov: what every engine crate's `<crate>_enters_every_point` test composes: `Kit::all_off().with_counts(RecordingCounts::new())`]
pub fn ryo_measure::fixtures::contract::reports_every_point(&ryo_measure::fixtures::RecordedEvents, &[ryo_measure::instruments::types::PointName])  [new: PROFILING-DI 29 Nov: every listed point entered at least once, every enter left, nesting balanced per thread]
pub fn ryo_measure::fixtures::contract::tool_contract<K: ryo_measure::instruments::interface::Instruments>(K)  [new: PROFILING-DI 29 Nov: the cases every real tool adapter in tools/profile_tools runs: enter and leave balanced over nested and threaded points, lines parse as METER rows, a tool that is not supported writes `unsupported`]
```
Counts: 1 USE CASE trait (8 associated types, Start, 13 methods), 8 tool traits (4 lines each, Counts 5), 8 Off types, `Kit`, `KitStart`, `AllOff`, `Unmeasured`, 6 value types, 9 kit constructors, and 7 fixture items.

## Composition (the edge)
This crate composes nothing. Every edge composes the kit like this:
```rust
// product, every gate image, every engine test:
let instruments: ryo_measure::AllOff = ryo_measure::Kit::all_off();
// a *_metered image, or a measured bench (the real slots come from tools/profile_tools, bead .23):
let instruments = ryo_measure::Kit::all_off()
    .with_clock(profile_tools::instruments::factory::thread_clock())
    .with_allocations(profile_tools::instruments::factory::counting_allocations())
    .with_counts(profile_tools::instruments::factory::row_counts());
// a test:
let instruments = ryo_measure::Kit::all_off().with_counts(ryo_measure::fixtures::RecordingCounts::new());
```

## Points (the crate's point type, api.txt form)
None. The crate is the instrument and opens no point of its own. It defines `ryo_measure::instruments::types::PointName`, which every other crate's `<Crate>Point` maps into.

## Landing-gate lines
- The cost-zero seam (every point in every crate goes through it): with `AllOff`, the four gate images and the release `ryo` show +0.2% instructions or less against build 139 on fastapi and dagster. Measured with `PRICE_BY_CRATE=1` (`price-root-split.py`), which also shows `ryo_measure` holds 0 Ir of its own.
- The crate's bench: Callgrind's inclusive Ir of `all_off_probe` equals `bare_probe` exactly, at N and at 4N.

## Removed profiling code
- `edges/measure/api.txt` (design A, whole): `ryo_measure::timed::value::Timed<Inner>`, its 32 decorator impls and their 4 forwarded `type` lines, `Timed::new`, the private `timed!` macro, `ryo_measure::spans::service::Spans` (+ `new`, `lines`, `Clone`, `Debug`), `spans::types::MeterLines`/`MeterLine`. The last two return here as `instruments::types::MeterLines`/`MeterLine`.
- `edges/measure/sheet.md` line `IMPORTS: table, tree, ..., validate` (17 crates). The crate imports none of them, and the folder moves from `crates/edges/` to `crates/domain/`.
- `edges/measure/api.txt`: `CountingAllocator<A>` with `new`, `counts` and its `GlobalAlloc` impl, plus `AllocationCounts`, `AllocationCalls` and `AllocationBytes`. These leave this crate because they are a real tool: they go to `tools/profile_tools` as the allocations adapter (bead .23). `measure-is-pure` and `every-tool-has-off` keep only `AllocationsOff` here.
- `profiling.md` 1.2 (design A): `Meter` with `Start`, `Wrap<T>`, `enter`, `leave`, `wrap` and `flush`; `MeterPoint`, `MeterPath`, `ImplementerName`, `MeterOutcome`, `MeterStart`; `Metered<T, M>` with `Metered::new`; the macros `#[metered]` and `#[unmetered(..)]`; the `Outcome` trait and derive; the derive package `idiomatic-sh-ryo-measure-derive` (syn, quote, proc-macro2); `MeterOff` and `MeterClock` (renamed `AllOff`, and `ThreadClock` in profile_tools); `RecordingMeter` and `reports_every_method` (renamed `RecordingCounts` and `reports_every_point`); and the outside dependency `cpu-time`.
- `profiling.md` 1.2, the moved ledger: `ProfileService::new`, `Profile` (open, query, scope, enter, rows_in, leave, flush), `LedgerRows`, `LedgerQuery`, `LedgerText`, `LedgerPhase`, `LedgerNode`, `LedgerKind`, `LedgerScope`, `LedgerStart`, `LedgerEntry`, `LedgerRun`, `LedgerLines`, `LedgerLine` and `ProfileError`. All dropped (O2).
- Build 139 (deleted with values): `crates/ryo/crates/values/src/profile.rs` (`configure` :19, `query` :43, `scope` :56, `enter` :83, `rows_in` :102, `leave` :113, `flush` :137) and its re-export `crates/ryo/crates/executor/src/finish.rs:15` (`pub use ryo_values::profile as operators`). Its 54 call sites are now points in their crates' beads.

## Done when
- `cargo tree -p idiomatic-sh-ryo-measure -e normal --depth 1` prints the package line and nothing under it. This is Tastemaker `measure-is-pure`.
- `tm check` over `crates/ryo/crates/domain/idiomatic-sh-ryo-measure` reports 0 violations of `measure-is-pure` and `every-tool-has-off`. That means each of the 8 tool traits has a zero-sized `<Tool>Off` that implements it and a slot in `Kit`. `service-takes-instruments`, `instruments-composed-at-edge` and `no-local-timing` have nothing to hold here: the crate has no service, no real tool and no clock call.
- `cargo test -p idiomatic-sh-ryo-measure --features fixtures` passes these tests:
  - `all_off_is_zero_sized` (`size_of::<AllOff>() == 0`, `size_of::<<AllOff as Instruments>::Start>() == 0`);
  - `every_off_tool_is_zero_sized`;
  - `with_builders_replace_one_slot_and_keep_seven`;
  - `kit_enters_in_tool_order_and_leaves_in_reverse` (a recording tool in every slot);
  - `off_lines_are_empty`;
  - `recording_counts_records_in_order`;
  - `reports_every_point_fails_on_an_unentered_point`;
  - `reports_every_point_fails_on_an_unbalanced_enter`.
- `cargo bench -p idiomatic-sh-ryo-measure --bench performance -- --sample-count 3` exits 0 and prints `bare_probe`, `all_off_probe` and `recording_probe` at N and at 4N.
- The bench binary under `valgrind --tool=callgrind`, with `callgrind_annotate --inclusive=yes`, gives `all_off_probe`'s Ir equal to `bare_probe`'s at N and at 4N. That is the proof that AllOff costs nothing.
- The listing gate (A7): the built crate's `cargo public-api --features fixtures -ss` equals the listing above, line for line.
- `checks/check-graph.py` places `measure` below every crate, with no edge out of it.

## Not checked
- I did not compile or measure anything (no Cargo, as the brief says), so the equal-Ir claim is a target, not a result. `#[inline]` on generic methods of zero-sized types normally erases them. The one cost that can survive is a crate's `<Crate>Point -> PointName` conversion when it is not a `const` match. Each crate's G1 line catches it.
- Fixtures against `measure-is-pure`. The rule says the crate holds "only contracts and Off types". `RecordingCounts` is a test double under the test-only `fixtures` feature, std only. I read it as a contract fixture (PATTERN.md: `fixtures/contract.rs`); the owner may read it otherwise.
- The NOCOPY layer-4 allocation tests (lint, execute, project, screen, store) need a counting global allocator. The real one now lives in `tools/profile_tools`, and no engine crate may depend on profile_tools, not even as a dev-dependency. So where the test-only counting allocator lives is UNRESOLVED. My pick is `ryo_measure::fixtures::CountingAllocator` (std only, test-only), which needs one `unsafe impl GlobalAlloc` in this crate.
- Whether one kit that drives eight tools at every point keeps the observers out of each other. The order (clock innermost) limits it, but profile_tools' own rule is "run observers separately". The metered images therefore turn on one or two real slots per run (bead .23).
