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

## 1. Owns

The instruments: one injected kit, `Instruments`, that every measuring service is handed through its `new`, with one slot
per measuring tool (clock, allocations, counts, trace, instructions, samples, heap, hardware); each tool's contract and its
zero-sized `<Tool>Off`; the `Kit` value that holds one tool per slot (`AllOff`: every slot Off); the point and row values.
One thing: the contracts of measuring at points. It does not own the real tools (adapters in tools/profile_tools, the one
home of the profiling tools, composed by the edges and tools), where the points are (each crate's own `<Crate>Point`),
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

## 5. The drafted public interface        (explains every line of api.txt; all new)

```rust
// USE CASES: the kit every measuring service takes through `new` (generic `I: Instruments`, never `dyn`)
pub trait Instruments: Clone + Send + Sync {
    type Clock: Clock; type Allocations: Allocations; type Counts: Counts; type Trace: Trace;
    type Instructions: Instructions; type Samples: Samples; type Heap: Heap; type Hardware: Hardware;
    type Start;
    fn clock(&self) -> &Self::Clock;   // .. one getter per slot
    fn enter(&self, point: MeterPoint) -> Self::Start;                                  // starts every tool
    fn leave(&self, start: Self::Start, rows_in: MeterRowsIn, rows_out: MeterRowsOut);  // stops every tool
    fn lines(&self) -> MeterLines;                                                      // every tool's METER rows
}
pub struct MeterPoint(pub &'static str);   // `<crate>.<concept>.<point>`, made only by the crate's own `<Crate>Point`
pub struct MeterRowsIn(pub u64);  pub struct MeterRowsOut(pub u64);
pub struct MeterLines(pub Vec<MeterLine>);  pub struct MeterLine(pub Box<str>);
// PORTS: one contract per tool, the same shape each (start at a point, stop with the rows, its lines)
pub trait Clock: Clone + Send + Sync { type Start; fn start(&self, p: MeterPoint) -> Self::Start;
    fn stop(&self, s: Self::Start, i: MeterRowsIn, o: MeterRowsOut); fn lines(&self) -> MeterLines; }
// .. Allocations, Counts, Trace, Instructions, Samples, Heap, Hardware
// FACTORIES
ClockOff::new() -> Self;   // .. one zero-sized Off per tool: start and stop #[inline] and empty, no lines
pub struct Kit<C, A, N, T, I, S, H, W> { .. }          // implements Instruments over its eight slots
Kit::all_off() -> AllOff;                               // the product's and every gate image's kit
Kit::with_clock(self, clock) -> Kit<X, A, ..>;          // .. one per slot: an edge picks tools one by one
pub type AllOff = Kit<ClockOff, AllocationsOff, CountsOff, TraceOff, InstructionsOff, SamplesOff, HeapOff, HardwareOff>;
// behind `fixtures`: RecordingCounts::{new, points}, for each crate's point tests
```

How a crate uses it (the pattern every crate follows; its own points come from profiling-beads/):

```rust
pub enum OperatorsPoint { KernelSelect, KernelJoin, /* one per point */ }      // the crate's types.rs
impl OperatorsPoint { pub fn point(self) -> MeterPoint { match self { Self::KernelSelect => MeterPoint("operators.kernel.select"), /* .. */ } } }
pub struct RunService<K, I> { kernels: K, instruments: I }                      // the kit injected like any port
impl<K: Kernels, I: Instruments> RunService<K, I> { pub fn new(kernels: K, instruments: I) -> Self { .. } }
// inside `run`, at a point (never inside a per-cell, per-row, per-element or per-token loop):
let start = self.instruments.enter(OperatorsPoint::KernelSelect.point());
/* the kernel runs */
self.instruments.leave(start, MeterRowsIn(read), MeterRowsOut(made));
```

The edges: the product and every gate image compose `Kit::all_off()` and hand it (cloned, zero-sized) to every service's
`new`; a `*_metered` image composes `Kit::all_off().with_clock(..).with_allocations(..).with_counts(..)` and the other slots
from tools/profile_tools' adapters. The METER line (metered images only; `AllOff::lines` is empty, so a product or gate
image prints nothing new), one per point and tool, printed by the SDK's `print_measurement` after build 139's lines
unchanged: `METER\t<point>\t<crate>\t<tool>\t<key>=<value>..`; the clock's keys `calls cpu_ns self_cpu_ns wall_ns
off_cpu_ns p50_ns p90_ns p99_ns max_ns`, the allocations' `allocs alloc_bytes`, the counts' `calls rows_in rows_out`. The
counts' `calls`, `rows_in`, `rows_out` and the clock's `cpu_ns` are the old ledger's runs, input, output and CPU, so
STEP-COSTS reports compare.

Why each shape (PATTERN.md section 5's five tests):
- One kit, not one port per tool: the owner's "we are necessarily including all of our tools in every single instance
  of it". A service names one parameter; a new tool is a new slot, and every service has it at once.
- Every slot is a real tool or a zero-sized Off: the product composes `AllOff`, whose `#[inline]` empty methods vanish
  after monomorphisation, so a product or gate binary is today's code (G1, extended G4). Second implementation of each
  tool: its real adapter in tools/profile_tools (and `RecordingCounts` in tests).
- Generic `I: Instruments`, never `dyn`: the slots are associated types, so `dyn` cannot name the kit, and the hot path
  keeps static calls (PATTERN.md section 6).
- `leave` takes the rows always: a point that makes none passes zero, which is a count, not a missing value (no `Option`).
- `MeterPoint` wraps a `&'static str` so a point costs no allocation and its address keys a tool's slot; a crate never
  writes the literal at a call site, only its `<Crate>Point` (typed).
- The crate is pure (Tastemaker `measure-is-pure`): no outside crate, not even `cpu-time`; the clocks, the counting
  allocator and the profiler clients are adapters in tools/profile_tools, which no engine crate imports.

**Files** (domain pattern, PATTERN.md sections 2 and 3): `src/lib.rs` (the `pub mod` lines and the flat `pub use` of every
listed item); `src/instruments.rs` (mod lines); `src/instruments/interface.rs` (`Instruments`); `src/instruments/types.rs`
(`MeterPoint`, `MeterRowsIn`, `MeterRowsOut`, `MeterLines`, `MeterLine`); per tool `src/<tool>.rs` (mod lines),
`src/<tool>/interface.rs` (the tool's trait), `src/<tool>/service.rs` (its `<Tool>Off`), for the eight tools `clock`,
`allocations`, `counts`, `trace`, `instructions`, `samples`, `heap`, `hardware`; `src/counts/fixtures.rs`
(`RecordingCounts`, behind `fixtures`); `src/kit.rs` (mod lines); `src/kit/value.rs` (`Kit`, `KitStart`, `AllOff`);
`src/kit/value_test.rs`; `benches/performance.rs`.

### 5t. Tastemaker (PROFILING 29 Nov; tm-entries.md section 10)

**Files (PROFILING 29 Nov).**
- `Cargo.toml` (no dependencies), `src/lib.rs` (the `pub mod` lines and the flat `pub use`).
- `src/instruments.rs` (mod lines), `src/instruments/interface.rs` (`Instruments`), `src/instruments/types.rs` (the point and row values).
- `src/clock.rs` (mod lines), `src/clock/interface.rs` (the tool's trait), `src/clock/service.rs` (its Off).
- `src/allocations.rs` (mod lines), `src/allocations/interface.rs` (the tool's trait), `src/allocations/service.rs` (its Off).
- `src/counts.rs` (mod lines), `src/counts/interface.rs` (the tool's trait), `src/counts/service.rs` (its Off).
- `src/trace.rs` (mod lines), `src/trace/interface.rs` (the tool's trait), `src/trace/service.rs` (its Off).
- `src/instructions.rs` (mod lines), `src/instructions/interface.rs` (the tool's trait), `src/instructions/service.rs` (its Off).
- `src/samples.rs` (mod lines), `src/samples/interface.rs` (the tool's trait), `src/samples/service.rs` (its Off).
- `src/heap.rs` (mod lines), `src/heap/interface.rs` (the tool's trait), `src/heap/service.rs` (its Off).
- `src/hardware.rs` (mod lines), `src/hardware/interface.rs` (the tool's trait), `src/hardware/service.rs` (its Off).
- `src/counts/fixtures.rs` (`RecordingCounts`, behind `fixtures`).
- `src/kit.rs` (mod lines), `src/kit/value.rs` (`Kit`, `KitStart`, `AllOff`), `src/kit/value_test.rs`.
- `benches/performance.rs`.

**Entries.** `crate-measure`, `domain-measure`, `internal-package-allowlist` (allowed-packages = []); the workspace rules
`measure-is-pure` and `every-tool-has-off` hold this crate; `test-only-features` gains `idiomatic-sh-ryo-measure/fixtures`.

## 6. Proof it brings

tests.tsv (9 rows): every Off is zero-sized and silent; `AllOff` is zero-sized and its `lines` is empty; `Kit` starts its
slots in order and stops them in reverse; each `with_<tool>` replaces one slot only; `RecordingCounts` records order and
rows; every tool has an Off and a slot (the `every-tool-has-off` rule's scenario); the listing; the Tastemaker rules. The
product cost: G1 (+0.2% instructions or less per crate against build 139 with `AllOff` composed) and the extended G4 (0
real-tool symbols in `tm`, `vec`, `vec_ts`, `vec_rust` and the release `ryo`).

## 7. Perf gains it carries

None. It must cost nothing in the product: `AllOff` compiles away (G1, G4). Each real tool's own cost is measured by
tools/profile_tools' bench and reported, so a METER line's self time can be corrected.

## 8. Benchmarks that cover it

`benches/performance.rs` (divan, harness = false): `all_off/enter_leave` (must equal an empty bench) at N and 4N points,
printing ns-per-element, ns-per-element-4n, growth-percent (Asymptote `performance/measure`).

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
   Off types; the real tools in tools/profile_tools (profiling.md O1). **Yes**.
4. One counting allocator, a tools/profile_tools adapter behind the allocations slot, installed only by the metered
   images and the benches (profiling.md O3). **Yes**.
5. A fourth image family (`*_metered`) composing the real kit; the bar images stay byte-for-byte `AllOff` (profiling.md
   O6). **Yes**.
6. The dormant step ledger is dropped, not moved (profiling.md O2, revised): its columns come back as the clock's and the
   counts' METER rows. **Yes**.

## 11. Not checked

- The cost of each real tool at a point (no timed runs here): a thread CPU read is a system call on Linux, so a
  per-kernel point costs more than a per-file one. It changes only the metered images.
- That `AllOff` vanishes in every crate's hot path after monomorphisation: G1 and the extended G4 prove it at the gate,
  not here.
- Where each crate's points go: profiling-beads/ (one locked spec per crate), not this sheet.
- `Instructions`, `Samples`, `Hardware` at a point need a profiler running the process (Callgrind, perf); outside one,
  their real adapters record nothing. Their per-crate figures come out of process first (profiling.md rule 5).
