# domain/measure: Technical Requirements

## Measure crate directory structure

```text
idiomatic-sh-ryo-measure/
├── Cargo.toml
├── README.md
├── benches/
│   ├── performance.rs
│   ├── suites.rs
│   └── suites/
│       └── instruments.rs
├── src/
│   ├── cases.rs
│   ├── instruments.rs
│   ├── lib.rs
│   └── instruments/
│       ├── constants.rs
│       ├── interface.rs
│       ├── service.rs
│       ├── service_test.rs
│       ├── types.rs
│       └── types_test.rs
└── tests/
    ├── contracts.rs
    ├── suites.rs
    ├── support.rs
    ├── fixtures/
    │   └── instruments/
    │       └── django-index-build/
    │           ├── case.toml
    │           └── span.toml
    ├── suites/
    │   ├── instruments.rs
    │   └── instruments/
    │       ├── check_paths.py
    │       └── contract.rs
    └── support/
        ├── instruments.rs
        └── instruments/
            └── recorder.rs
```

### Source role ownership

| Concept | Data or contract | Operations and their owner |
|---|---|---|
| `instruments` | Timing and counter records describe observations. | Implement the measurement contract and scoped recording operations. |

The first tree is the package inventory. Use the [domain role rules](../../PATTERN.md#62-domain-roles-and-operation-ownership)
for each role. The destination columns in [moves.tsv](moves.tsv) and [tests.tsv](tests.tsv) locate implementation and proof.


The source inventory is the shipped measure package on the table branch. The target keeps its eight
listed tests, `src/cases.rs`, adjacent unit tests and existing public surface. `tests/contracts.rs`
loads the public Instruments suite. Move `listing_matches` and its native rustdoc-path checker together.
Retain the generic adapter witness, exact paths, associated start type, clone/thread bounds, Off behavior
and test-local recorder. The shared runner takes the old report parser and its regression tests.

`benches/suites/instruments.rs` replays a captured sequence of point, outcome and row-count events
from a pinned Django run through the adapter contract. Check event order and counts against the capture
using the recorder. Keep the bare-loop, Off-span and Off-outcome N/4N comparisons and the exact
instruction equality gate. Measure declares no allocator suite or normal dependency on a profiler.

Each `benches/suites/` file implements `ReplayCase` for its production service. Run public contract
cases as ordinary `#[test]` functions under the contracts target. The
[domain test suites](../../PATTERN.md#domain-test-suites) define the roles and isolation rules.
Each capture manifest pins its actual input and expected answers. The paths above are the build target.

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.171.4 | the spec work for this crate (drafting, review, owner audit) | open |
| ryo-fmx3.1.13.23.5.3 | the crate's build | open |

## 1. Purpose

`domain/measure` (package `idiomatic-sh-ryo-measure`, library `ryo_measure`) owns the contract of measuring at points:
one
trait, `Instruments` (`enter`, `leave`, `outcome`), its four newtypes, and one Off, `InstrumentsOff`, which is
zero-sized,
does nothing and compiles away. Every service in every other crate that does measurable work takes `I: Instruments`
through
its `new` and calls it at its own named points. Each real tool is another adapter of the same trait in `ryo_profile`
(outbound/profile), passed in by an edge that opts in; the product and every plain gate image pass `InstrumentsOff`,
so they pay
for no tool. The crate exposes only production items. Each crate counts allocations
with dhat in its own test. It has no normal dependencies.
Measured services receive Instruments. Languages import its language-contract re-export. Table imports measure for its
index-build point. Symbols keeps its caller-owned measurement. The runner is dev-only. Each test owns its mock.

## 2. Scope

| In | Out |
|---|---|
| the trait `Instruments` and its newtypes `PointName`, `RowsIn`, `RowsOut`, `OutcomeName`, `Unmeasured` | the real tools: clock, allocations, counts, trace, instructions, samples, heap, hardware, run counters, and the five-tool combination (adapters in `ryo_profile`, outbound/profile) |
| `InstrumentsOff`, the one Off and the default of every composition | where the points are: each crate's own `<Crate>Point` type and its sheet |
| private Off implementation tests | which adapter an image composes (the edges: `Linter::new`, `Linter::instrumented`, the `ryo` and `ryo-profile` binaries, the gate and `*_metered` images) |
| its own bench (`benches/performance.rs`) | the METER rows an edge prints (`ryo_profile::outbound::instruments::types`) |
| | allocation counts: `dhat::Alloc` as each allocation test's `#[global_allocator]` (build 139's counter) |
| | anything measured out of process (the benchmarks' collector, by crate) |

## 3. Definitions

| Term | Meaning |
|---|---|
| point | a named place in a crate's code where a service calls `enter` and later `leave`: a public method, or a phase, stage, kernel or function inside one. |
| `PointName` | the stable dotted name of a point, `<crate>.<point>`, dotted, first segment the crate (for example `operators.run`, `operators.kernel.antijoin.probe`); the emitting library supplies its prefix, including language libraries; shared language-contract points use language.*. |
| `<Crate>Point` | a crate's own enum of its points, in its `types.rs`, mapped by `From<<Crate>Point> for PointName` (for example to `operators.kernel.select`); constants.rs holds the static names constructed by `service::point_literal`. |
| adapter | one implementation of `Instruments`. `InstrumentsOff` is the Off; the real tools are `ryo_profile`'s adapters. |
| Off | an adapter whose inline enter returns Unmeasured and whose inline leave/outcome return unit and whose `Start` is zero-sized, so it vanishes after monomorphisation. |
| outcome | a counted answer at a point (for example `refused`, `found`, `missing`), passed as `OutcomeName`. |
| metered images | the `*_metered` gate images, the family that composes real tools; the bar images compose `InstrumentsOff`. |
| METER row | one line the edge prints from the adapter: `METER\t<point>\t<crate>\t<tool>\t<key>=<value>..`. |
| build 139 | the perf branch tip, commit 2a207464c, the reference the gate compares against. |
| G1, G3, G4, G5 | gate rows (gate-nocopy.md): instructions per crate (+0.2% or less), allocator calls (+0.5% or less), no test-only code and no real tool in a release image. |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| none | none (dev: divan =0.1.21) | every crate's measuring service; the edges compose `service::off()`; each crate tests with a local mock | point (per call, request, file, job or step; never per cell, row, element or token) |

## 5. Contract

### 5.1 Use cases (what the crate offers)

```rust
// ryo_measure::instruments::interface
/// The measuring contract every service that does measurable work takes through its `new`, as a type parameter and
/// never as `dyn`; the edge picks the adapter (`InstrumentsOff` in the product), so measuring costs nothing when off.
/// `'static` so a factory bounded only by `I: Instruments` may erase what it builds into `Arc<dyn ..>` or `Box<dyn ..>`
/// and move a clone to a worker thread; every adapter (the Off, a local mock, `ryo_profile`'s) owns its state.
pub trait Instruments: Clone + Send + Sync + 'static {
    /// What `enter` hands back to `leave`: a real tool's start reading, or the zero-sized `Unmeasured` for the Off.
    type Start;
    /// Starts measuring the named point; called once each time a service reaches that point. Returns the start to
    /// pass to `leave`. Never fails.
    fn enter(&self, point: PointName) -> Self::Start;
    /// Stops measuring the point `start` came from and records the rows it read and made (zero when it makes none).
    /// Pair each enter with exactly one leave on its originating thread, innermost first, including refusals and early returns.
    fn leave(&self, start: Self::Start, rows_in: RowsIn, rows_out: RowsOut);
    /// Counts one answer at a point (a refusal, a found or missing record), so reports show how often each happened.
    fn outcome(&self, point: PointName, outcome: OutcomeName);
}
```

### 5.2 Ports (what the crate needs or implements)

The public factories in `ryo_profile::outbound::instruments::factory` build the real tools. In `tools/profiler`,
`ryo-profile` can pass `factory::on(trace_file)` for clock, counts, trace, hardware and run counters. Instructions
and samples use their individual factories with external observers. Hardware reads the PMU or reports unsupported.
The sibling binary `ryo-profile-alloc` selects `factory::allocations()` or `factory::heap_snapshot()`.
The edge prints the rows returned by `lines()` and the separate clock record returned by `clocks()` on a run-clock
adapter. The live session report belongs to lint. Each row identifies the emitting library; sdk maps to ryo. See
outbound/profile/spec.md section 10 for the package and tools.

### 5.3 Factories (how an edge builds it)

```rust
// ryo_measure::instruments::service
/// The one Off: zero-sized, inline enter returns Unmeasured and inline leave/outcome return unit, so it vanishes after monomorphisation. The default
/// every composition passes (the product, every plain gate image, `Linter::new`, the `ryo` binary). Derives Clone, Copy,
/// Debug, Default.
pub struct InstrumentsService;
/// Constructs the default adapter for product compositions.
pub const fn off() -> InstrumentsService { InstrumentsService }
/// Makes point calls compile away in product compositions.
impl Instruments for InstrumentsService {
    /// Carries no runtime state across a span.
    type Start = Unmeasured;
    // Inline enter returns Unmeasured; leave and outcome have empty bodies.
}

```

### 5.4 Key types

```rust
// ryo_measure::instruments::types; each derives Clone, Copy, Debug, PartialEq, Eq (PointName also Hash)
/// The stable dotted name of a point, `<crate>.<point>` (first segment the crate); a `&'static str` so a point costs
/// no allocation.
pub struct PointName(&'static str);
/// Rows a point consumed; `RowsIn::from(0)` where it reads none, a count, never a missing value.
pub struct RowsIn(u64);
/// Rows a point made; `RowsOut::from(0)` where it makes none.
pub struct RowsOut(u64);
/// A counted answer at a point ("refused", "found", "missing").
pub struct OutcomeName(&'static str);
/// The Off's zero-sized start, so `enter`/`leave` on the Off carry nothing.
pub struct Unmeasured;

```

`src/lib.rs` provides the listed crate-root exports (`ryo_measure::Instruments`, `ryo_measure::InstrumentsOff`, ..). A crate
names its `OutcomeName` values as `pub(crate) const` items of the concept's `constants.rs`, with its point constants.
The enum lives in types.rs. Each caller
counts each with `outcome(point, OUTCOME)`; no call site writes the literal.

The instruments concept defines its four opaque scalars in `types.rs` and exercises their conversions in `types_test.rs`. Both From conversions preserve the value.
Static per-library points such as python.walk.syntax and typescript.walk.syntax retain their library prefixes.
Shared language-contract points use language.*. The Instruments methods take the same PointName in both cases.
Point and outcome names support constant construction. The public factories validate UTF-8 in the
service and pass validated text to private, direct representation constructors in the owning types module. Row counts use their u64 conversions.
The private service tests exercise Off directly on both workers.
The two Off cases run through the succeeds runner and shared CASES support.

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-MEASURE-1 | Every measuring service MUST take `I: Instruments` through `new`; the default MUST be `InstrumentsOff`; a real tool MUST be another adapter of the same trait, passed by an edge. | Workspace integration checks consumer placement with `checks/profiling.py static` and the service and edge Tastemaker rules. Measure’s listing test checks the trait and its Off implementation. |
| REQ-MEASURE-2 | With `InstrumentsOff`, the product and gate images MUST run build 139's code: no tool symbol, and instructions within +0.2% on TOTAL and each non-std crate reaching 1% of build 139 TOTAL. | tests `succeeds [zero_sized]`, `succeeds [off_nested_workers]`; brief.md I11 (Callgrind: `off_probe`'s instructions equal `bare_probe`'s); gate G1, G5 |
| REQ-MEASURE-3 | Every point MUST be typed: a crate names its points in its own `<Crate>Point`; no call site writes a string. | `checks/profiling.py static` (N50: the `<Crate>Point` enum and its `From`); review of each crate's call sites |
| REQ-MEASURE-4 | No point MUST sit inside a per-cell, per-row, per-element or per-token loop; each crate's sheet names such a loop in one line. | review of each crate's PROFILE item (POINTS and NOT MEASURED AT A POINT); gate G1 |
| REQ-MEASURE-5 | per point: runs (every enter), CPU and self CPU, rows in and rows out; the ledger's per-program split, its cached-read exclusion and its same-node nesting rule are not kept (the ledger is dropped, decision 6) | `succeeds [local_nested_batch]` checks both row counts; CPU and self CPU belong to the profile adapter |
| REQ-MEASURE-6 | The crate MUST import nothing, neither a Ryo crate nor an outside crate. | brief I2 counts zero normal dependencies in the crate’s `cargo tree` output |

## 7. Behaviour

```gherkin
Feature: the Off costs nothing

  Scenario: the Off is zero-sized
    Given InstrumentsOff and its start Unmeasured
    When their sizes are measured
    Then both are 0 bytes

  Scenario: the Off keeps the tool contract
    Given service::off()
    When its own service test directly enters nested spans on two workers
    Then every enter is balanced by a leave, outcome is accepted anywhere, and nothing panics

Feature: worker conformance

  Scenario: a local mock observes nested work on two workers
    Given a private mock sharing event history across its clones
    When both workers close inner and outer starts on their originating threads
    Then the history contains each outcome and each paired row count
```

The private mock records outer (17 in, 11 out) and inner (5 in, 3 out) on each of two workers. The local test
checks the paired counts, worker-local nesting and the outcome of an inner refusal.

## 8. Performance

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| none of its own; it must cost nothing: `InstrumentsOff` compiles away | `src/instruments/service.rs` | `InstrumentsOff` and `Unmeasured` zero-sized, inline enter returns Unmeasured and inline leave/outcome return unit; callers generic over `I: Instruments`, never `dyn` |

The Off compiles away only for the arguments a point already holds: `enter(<Crate>Point::X.into())` and
`leave(start, RowsIn::from(n), RowsOut::from(m))` evaluate their arguments with `InstrumentsOff` too. A point passes
counts the code
already holds; it never calls to compute a count only for `leave` (a count behind a non-inlined or `dyn` call stays in
the product).

| Mechanism it must not change | Why |
|---|---|
| none | no mechanism of mechanisms.md belongs to it; M46 (the step ledger) is dropped, not moved |

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| G1 instructions in every crate, `InstrumentsOff` composed | measured beside the new tree on fastapi, dagster, hono, ripgrep, root | +0.2% or less per non-std crate of at least 1% of the total, and on the program total |
| G3 allocator calls | the same five workloads | +0.5% or less |
| G4, G5 symbols in `tm`, `vec`, `vec_ts`, `vec_rust`, `ryo` | none | successful extraction and zero matches of both complete patterns on their respective binaries (gate-nocopy.md §§8.4–8.5) |
| bar-table cells, every plain gate image composing `InstrumentsOff` | re-measured in the same window | Judged relative cells: candidate median <= reference median × (1 + relative floor). Store: candidate median <= reference median + floor in bytes. Report informational cells. Use three paired passes in the same window. |
| `benches/performance.rs` | `bare_probe` | `off_probe`'s instructions equal `bare_probe`'s under Callgrind |

The benchmark measures the Off span and outcome calls against the bare loop at N and 4N.
Upgrades sections 1–7 assign their implementations to other crates. Measure supplies the injected contract.

The isolated `measure.instruments.span` replay times the shipped `InstrumentsOff` adapter's
`enter` and `leave` on the captured Django arguments. The fixture records one completed
`table.row_lookup.build` span, with 1,043 rows in and 1,043 out. Preparation drives the
same calls through an independent recorder and compares the point name, call count and
both row counts with the manifest. The timed adapter’s return type guarantees `Unmeasured`. This case times the production
adapter. Only preparation observes dispatch events. I11 compares the Off and bare instruction
probes to check elimination of instrumentation work. Table's own replay measures index
construction and checks the resulting postings.

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| `service::off` | nothing (zero-sized) | every default composition: `Linter::new`, the `ryo` binary, every plain gate image's `main`, ordinary unit tests and benchmarks measuring Off overhead |

| Never builds or reaches for itself | Handed in instead |
|---|---|
| a clock, a profiler client, a tracing span, a thread CPU read, a file, an environment variable, a global or static, an allocator, any Ryo or outside crate | the real tools are `ryo_profile` adapters, composed only by an edge; allocation counts are `dhat`'s, installed by each allocation test's binary |

| No flags: build 139 behaviour switch | Replaced by |
|---|---|
| the step ledger's `configure` file switch (`ryo_values::profile`, dormant at build 139) | dropped; the clock and counts adapters' METER rows carry its columns |
| main's node counters switched on by a listening subscriber (`count_nodes`) | the counts adapter at operators' points |
| the sdk's `bench-hooks` feature (collects `CHECK_SESSION` measures) | the run-counters adapter in the measuring images (decision 7) |
| `VEC_STEP_TIME` (finish.rs:33-39) | the clock adapter at `operators.kernel.<word>` |

| Measuring point | Where | Rows in / out |
|---|---|---|
| none | the crate defines the trait and its Off; it has no service that does measured work | no |

Places with deliberately no point: the whole crate (it holds the contract of measuring, so it has no points of its
own). It is measured by its own bench and out of process by crate like every other crate.

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | How the tools reach a crate: a wrapper at the edge (design A) or ports in every service's `new` (design B)? | B: the tools are injected through every measuring service's `new`, Off in the product | Accepted | each crate sees inside itself (a kernel, a stage) and the Off compiles away; owner: "B" |
| 2 | One kit holding every tool, or one port per tool? | One injected thing; decision 8 makes it one adapter of one trait | Accepted | owner: "we should have a data structure which holds all of our tools and we inject that" |
| 3 | Who imports measure? | Measured services receive Instruments. Languages import its language-contract re-export. Table imports measure for its index-build point. Symbols keeps its existing caller-owned measurement. | Made | The import graph places real tools in outbound/profile. |
| 4 | Where allocation counts come from? | `dhat`, as build 139: each allocation test's binary declares `#[global_allocator] static ALLOC: dhat::Alloc = dhat::Alloc;` and reads `dhat::HeapStats::get().total_blocks`; this crate holds no allocator | Made | the code's way: 2a207464c:crates/ryo/Cargo.toml:80-81 (`unsafe_code = "forbid"`) and core/src/outbound/scheduler/fixtures/fake.rs:53-55 (`dhat` is build 139's counter) |
| 5 | A separate family of metered images, the bar images untouched? | Yes: `*_metered` images compose real tools; the bar images stay byte for byte `InstrumentsOff` | Made | the bar is measured with no tool in it |
| 6 | Drop the dormant step ledger instead of moving it? | Yes: runs, CPU and self CPU, rows in and rows out per point come back as the clock's and the counts' METER rows; the ledger's per-program split, cached-read exclusion and same-node nesting rule are not kept | Made | its `configure` is called nowhere, so it never runs (mechanisms.md M46) |
| 7 | How build 139's printed run counters (the `CHECK_SESSION` phase clocks) survive? | The edge prints the separate `CHECK_SESSION clocks` record from `clocks()`: prep, read_parse, first, second, project, assembly, admission, bound_proofs and the additional worker_cpu. Build 139 used worker_cpu in admission without printing it. Lint owns the independent live report. | Accepted | owner: "we noop them when we dont want to measure"; no engine crate reads a clock |
| 8 | Nine tool contracts in one kit, or one trait with one Off? | One trait, `Instruments`, with one Off, `InstrumentsOff` | Accepted | owner: "yes you've amde it too comoplex simplify it" |
| 9 | Pick the tools by a cargo feature and a runtime list, or by the adapter passed in? | The adapter an edge passes to `new` | Accepted | owner: "the "feature flags" should be different adapters passed in" |
| 10 | Where the `'static` bound every erasing caller needs is written? | On the trait: `Instruments: Clone + Send + Sync + 'static`; no caller writes `I: 'static` | Made | one bound instead of one per factory line; every adapter owns its state (fit.rs `linked`, `erase`) |
| 11 | Where are tests defined? | All test code stays private to measure. The crate declares no Cargo features. | Accepted | Owner D8: "Every single crate needs to be self-contained." |
| 12 | How is nested measurement tested? | A private mock checks both workers’ paired counts and outcomes. | Made | The Start belongs to its originating thread. |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| The cost of each real tool at a point | outbound/profile | no timed runs here; a thread CPU read is a system call, so a per-kernel point costs more than a per-file one; it changes only the metered images |
| That `InstrumentsOff` vanishes in every crate's hot path after monomorphisation | the gate (bead .27) | G1 bounds measured workloads and G5 checks symbols; only isolated I11 requires exact instruction equality |
| Where each crate's points go | each crate's spec and each crate's spec.md section 9 | not this crate's |
| External observers | outbound/profile | Instructions need Callgrind and samples need perf control. Hardware uses its own PMU access or reports unsupported. |
