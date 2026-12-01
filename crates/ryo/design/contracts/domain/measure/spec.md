# domain/measure: Technical Requirements

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.171.4 | the spec work for this crate (drafting, review, owner audit) | open |
| ryo-fmx3.1.13.23.5.3 | the crate's build | open |

## 1. Purpose

`domain/measure` (package `idiomatic-sh-ryo-measure`, library `ryo_measure`) owns the contract of measuring at points: one
trait, `Instruments` (`enter`, `leave`, `outcome`), its four newtypes, and one Off, `InstrumentsOff`, which is zero-sized,
does nothing and compiles away. Every service in every other crate that does measurable work takes `I: Instruments` through
its `new` and calls it at its own named points. Each real tool is another adapter of the same trait in `ryo_profile`
(outbound/profile), passed in by an edge that opts in; the product and every gate image pass `InstrumentsOff`, so they pay
for no tool. The crate also holds the one std-only counting allocator and, behind the test-only `fixtures` feature,
the test double `RecordingInstruments` and the contract checks. It is its own crate at the bottom of the domain
layer because every crate imports it and it imports nothing, not even an outside crate.

## 2. Scope

| In | Out |
|---|---|
| the trait `Instruments` and its newtypes `PointName`, `RowsIn`, `RowsOut`, `OutcomeName`, `Unmeasured` | the real tools: clock, allocations, counts, trace, instructions, samples, heap, hardware, run counters, and every tool at once (adapters in `ryo_profile`, outbound/profile) |
| `InstrumentsOff`, the one Off and the default of every composition | where the points are: each crate's own `<Crate>Point` type and its sheet |
| `CountingAllocator` and its counts, std only | which adapter an image composes (the edges: `Linter::new`, `Linter::instrumented`, the `ryo` and `ryo-profile` binaries, the gate and `*_metered` images) |
| under `fixtures`: `RecordingInstruments`, `reports_every_point`, `tool_contract` | the METER rows a real tool prints (`ryo_profile::meter::types`) |
| its own bench (`benches/performance.rs`) | anything measured out of process (the benchmarks' collector, by crate) |

## 3. Definitions

| Term | Meaning |
|---|---|
| point | a named place in a crate's code where a service calls `enter` and later `leave`: a public method, or a phase, stage, kernel or function inside one. |
| `PointName` | the stable dotted name of a point, `<crate>.<concept>.<phase>` (for example `lint.lint.load`); never a language or rule name. |
| `<Crate>Point` | a crate's own enum of its points, in its `types.rs`, mapped by `From<<Crate>Point> for PointName` (for example to `operators.kernel.select`); the only place `PointName(` is written. |
| adapter | one implementation of `Instruments`. `InstrumentsOff` is the Off; the real tools are `ryo_profile`'s adapters. |
| Off | an adapter whose methods are empty `#[inline]` functions and whose `Start` is zero-sized, so it vanishes after monomorphisation. |
| outcome | a counted answer at a point (for example `refused`, `found`, `missing`), passed as `OutcomeName`. |
| metered images | the `*_metered` gate images, the family that composes real tools; the bar images compose `InstrumentsOff`. |
| METER row | one line a real adapter prints: `METER\t<point>\t<crate>\t<tool>\t<key>=<value>..`. |
| build 139 | the perf branch tip, commit 2a207464c, the reference the gate compares against. |
| G1, G3, G4, G5 | gate rows (gate-nocopy.md): instructions per crate (+0.2% or less), allocator calls (+0.5% or less), no test-only code and no real tool in a release image. |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| none | none (dev: divan =0.1.21, the crate itself with `fixtures`) | every crate's measuring service; the edges compose `InstrumentsOff::new()`; the metered images and every engine crate's allocation test install `CountingAllocator` | point (per call, request, file, job or step; never per cell, row, element or token) |

## 5. Contract

### 5.1 Use cases (what the crate offers)

```rust
// ryo_measure::instruments::interface
/// The measuring contract every service that does measurable work takes through its `new`, as a type parameter and
/// never as `dyn`; the edge picks the adapter (`InstrumentsOff` in the product), so measuring costs nothing when off.
pub trait Instruments: Clone + Send + Sync {
    /// What `enter` hands back to `leave`: a real tool's start reading, or the zero-sized `Unmeasured` for the Off.
    type Start;
    /// Starts measuring the named point; called once each time a service reaches that point. Returns the start to
    /// pass to `leave`. Never fails.
    fn enter(&self, point: PointName) -> Self::Start;
    /// Stops measuring the point `start` came from and records the rows it read and made (zero when it makes none).
    /// Never fails.
    fn leave(&self, start: Self::Start, rows_in: RowsIn, rows_out: RowsOut);
    /// Counts one answer at a point (a refusal, a found or missing record), so reports show how often each happened.
    fn outcome(&self, point: PointName, outcome: OutcomeName);
}
```

### 5.2 Ports (what the crate needs or implements)

None. `Instruments` is the one contract; `ryo_profile`'s ten adapters (`InstrumentsClockAdapter` to
`InstrumentsRunCountersAdapter`, and `InstrumentsOnAdapter` for every tool at once) implement it.

### 5.3 Factories (how an edge builds it)

```rust
// ryo_measure::instruments::service
/// The one Off: zero-sized, every method an empty `#[inline]` fn, so it vanishes after monomorphisation. The default
/// every composition passes (the product, every gate image, `Linter::new`, the `ryo` binary). Derives Clone, Copy,
/// Debug, Default.
pub struct InstrumentsOff;
impl InstrumentsOff {
    /// Builds the Off; `const`, so a static can hold it. Takes nothing, never fails.
    pub const fn new() -> Self;
}
impl Instruments for InstrumentsOff { type Start = Unmeasured; /* every method an empty #[inline] fn */ }

// ryo_measure::allocations::counting_allocator::value
/// The one counting global allocator (std only): wraps an inner allocator and counts the calling thread's allocation
/// calls and bytes, so allocation tests and the metered images read one definition.
pub struct CountingAllocator<A> { /* .. */ }
impl<A> CountingAllocator<A> {
    /// Wraps `inner` (`std::alloc::System`); `const`, for a `#[global_allocator]` static. Never fails.
    pub const fn new(inner: A) -> Self where A: Copy;
    /// The calling thread's allocation calls and bytes so far; `dealloc` leaves them unchanged.
    pub fn counts(&self) -> AllocationCounts;
}
/// The crate's only `unsafe`: the language requires `GlobalAlloc` to be an unsafe trait; alloc and dealloc are
/// forwarded to `A`.
unsafe impl<A: GlobalAlloc> GlobalAlloc for CountingAllocator<A> { /* .. */ }

// ryo_measure::fixtures (feature "fixtures", test-only)
/// The test double: an `Instruments` that records every enter, leave (with rows) and outcome in call order behind a
/// shared handle (`Arc<Mutex<..>>`), so a crate's test can prove it enters every point.
pub struct RecordingInstruments { /* an Arc<Mutex<..>> handle */ }
impl RecordingInstruments {
    /// Builds an empty recorder. Never fails.
    pub fn new() -> Self;
    /// Every event recorded so far, in call order, across all clones of the handle.
    pub fn events(&self) -> RecordedEvents;
    /// How many times `point` was entered.
    pub fn enters(&self, point: PointName) -> EnterCount;
}
impl Instruments for RecordingInstruments { type Start = PointName; /* .. */ }
/// Panics unless every listed point was entered at least once and every enter was left, nested in order; the check
/// each crate's `<crate>_enters_every_point` test runs.
pub fn reports_every_point(events: &RecordedEvents, points: &[PointName]);
/// The cases every adapter runs: enter and leave balanced over nested and threaded points, no panic, `outcome`
/// accepted at any point. Panics on a breach.
pub fn tool_contract<K: Instruments>(instruments: K);
```

### 5.4 Key types

```rust
// ryo_measure::instruments::types; each derives Clone, Copy, Debug, PartialEq, Eq (PointName also Hash)
/// The stable dotted name of a point, `<crate>.<concept>.<phase>`; a `&'static str` so a point costs no allocation.
pub struct PointName(pub &'static str);
/// Rows a point consumed; `RowsIn(0)` where it reads none, a count, never a missing value.
pub struct RowsIn(pub u64);
/// Rows a point made; `RowsOut(0)` where it makes none.
pub struct RowsOut(pub u64);
/// A counted answer at a point ("refused", "found", "missing").
pub struct OutcomeName(pub &'static str);
/// The Off's zero-sized start, so `enter`/`leave` on the Off carry nothing.
pub struct Unmeasured;

// ryo_measure::allocations::types; each derives Clone, Copy, Debug, PartialEq, Eq
/// What `CountingAllocator::counts` answers for the calling thread.
pub struct AllocationCounts {
    /// Allocation calls so far.
    pub calls: AllocationCalls,
    /// Bytes allocated so far.
    pub bytes: AllocationBytes,
}
/// A number of allocation calls.
pub struct AllocationCalls(pub u64);
/// A number of allocated bytes.
pub struct AllocationBytes(pub u64);

// ryo_measure::fixtures::recording_instruments::types
/// Everything a `RecordingInstruments` saw, in call order.
pub struct RecordedEvents(pub Vec<RecordedEvent>);
/// One recorded call.
pub enum RecordedEvent {
    /// `enter` was called at this point.
    Entered(PointName),
    /// `leave` was called for this point with these rows.
    Left(PointName, RowsIn, RowsOut),
    /// `outcome` was called at this point with this answer.
    Answered(PointName, OutcomeName),
}
/// How many times a point was entered.
pub struct EnterCount(pub u64);
```

`src/lib.rs` re-exports every listed item flat (`ryo_measure::Instruments`, `ryo_measure::InstrumentsOff`, ..). A crate
names its `OutcomeName` values as `pub(crate) const` items of the concept's `constants.rs`, beside its `<Crate>Point`, and
counts each with `outcome(point, OUTCOME)`; no call site writes the literal.

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-MEASURE-1 | Every measuring service MUST take `I: Instruments` through `new`; the default MUST be `InstrumentsOff`; a real tool MUST be another adapter of the same trait, passed by an edge. | `checks/profiling.py static`; Tastemaker `service-takes-instruments`, `instruments-composed-at-edge` |
| REQ-MEASURE-2 | With `InstrumentsOff`, the product and gate images MUST run build 139's code: no tool symbol, and instructions within +0.2% of build 139 per crate. | tests `instruments_off_is_zero_sized`, `instruments_off_passes_the_tool_contract`; bench `off_probe` equals `bare_probe`; gate G1, G5 |
| REQ-MEASURE-3 | Every point MUST be typed: a crate names its points in its own `<Crate>Point`; no call site writes a string. | `checks/profiling.py static` (N50) |
| REQ-MEASURE-4 | No point MUST sit inside a per-cell, per-row, per-element or per-token loop; each crate's sheet names such a loop in one line. | `checks/profiling.py static` (N51); each crate's PROFILE item |
| REQ-MEASURE-5 | The step ledger's columns MUST come back: runs, CPU, rows in and rows out per point (the counts and clock adapters), so old reports compare. | `ryo_profile`'s tests; `RecordedEvent::Left` carries both row counts (`recording_instruments_records_in_order`) |
| REQ-MEASURE-6 | The crate MUST import nothing, neither a Ryo crate nor an outside crate. | test `tastemaker_rules_hold` (`measure-is-pure`); `cargo tree` prints no dependency |

## 7. Behaviour

```gherkin
Feature: the Off costs nothing

  Scenario: the Off is zero-sized
    Given InstrumentsOff and its start Unmeasured
    When their sizes are measured
    Then both are 0 bytes

  Scenario: the Off keeps the tool contract
    Given InstrumentsOff::new()
    When tool_contract runs it over nested and threaded points
    Then every enter is balanced by a leave, outcome is accepted anywhere, and nothing panics

Feature: the recorder

  Scenario: events are recorded in call order
    Given a RecordingInstruments and a clone of it
    When enter, leave with rows, and outcome are called through both handles
    Then events() lists Entered, Left with its rows, and Answered in call order

  Scenario: enters are counted per point
    Given a RecordingInstruments where a point was entered 3 times
    When enters(point) is called
    Then the answer is EnterCount(3)

  Scenario: a point never entered fails the check
    Given recorded events that never enter a listed point
    When reports_every_point runs
    Then it panics

  Scenario: an enter with no leave fails the check
    Given recorded events with an enter that has no leave
    When reports_every_point runs
    Then it panics

Feature: the counting allocator

  Scenario: installed as the global allocator
    Given CountingAllocator::new(System) as the #[global_allocator]
    When the calling thread runs Vec::with_capacity(64)
    Then counts() rises by one call and 64 bytes

  Scenario: called directly
    Given CountingAllocator::new(System), not installed
    When one alloc of 64 bytes and then its dealloc are called
    Then the alloc counts one call and 64 bytes, and the dealloc leaves the counts unchanged

Feature: purity

  Scenario: a dependency is refused
    Given the crate's Cargo.toml with a cpu-time dependency planted
    When tm check runs
    Then measure-is-pure reports a finding
```

## 8. Performance

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| none of its own; it must cost nothing: `InstrumentsOff` compiles away | `src/instruments/service.rs` | `InstrumentsOff` and `Unmeasured` zero-sized, methods `#[inline]` and empty; callers generic over `I: Instruments`, never `dyn` |

| Mechanism it must not change | Why |
|---|---|
| none | no mechanism of mechanisms.md belongs to it; M46 (the step ledger) is dropped, not moved |

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| G1 instructions in every crate, `InstrumentsOff` composed | measured beside the new tree on fastapi, dagster, hono, ripgrep, root | +0.2% or less per crate of at least 1% of the total, and on the program total |
| G3 allocator calls | the same five workloads | +0.5% or less |
| G4, G5 symbols in `tm`, `vec`, `vec_ts`, `vec_rust`, `ryo` | none | 0 symbols matching `profile_tools`, `ryo_profile`, `InstrumentsRunCountersAdapter`, `RecordingInstruments`, `CountingAllocator` |
| bar-table cells, every gate image composing `InstrumentsOff` | re-measured in the same window | `median(new) <= median(build 139) x (1 + NF)` |
| `benches/performance.rs` | `bare_probe` | `off_probe`'s instructions equal `bare_probe`'s under Callgrind |

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| `InstrumentsOff::new` | nothing (zero-sized) | every default composition: `Linter::new`, the `ryo` binary, every gate image's `main`, every crate's bench and tests |
| `CountingAllocator::new` | `A: GlobalAlloc + Copy` (`std::alloc::System`) | a `#[global_allocator]` static in the `*_metered` images and in each engine crate's allocation test |
| `RecordingInstruments::new` (fixtures) | nothing | tests only: every crate's `<crate>_enters_every_point` |

| Never builds or reaches for itself | Handed in instead |
|---|---|
| a clock, a profiler client, a tracing span, a thread CPU read, a file, an environment variable, a global or static, any Ryo or outside crate | the real tools are `ryo_profile` adapters, composed only by an edge; the one static is the user's own `#[global_allocator]` of `CountingAllocator` |

| No flags: build 139 behaviour switch | Replaced by |
|---|---|
| the step ledger's `configure` file switch (`ryo_values::profile`, dormant at build 139) | dropped; the clock and counts adapters' METER rows carry its columns |
| operators' `profile` cargo feature (main's `NodeCounters`) | the counts adapter passed through `new` |
| a cargo feature or runtime list naming the tools | the adapter an edge passes to `new` |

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
| 3 | Its own crate at the bottom of the domain layer, imported by every crate, importing none, holding only the contract and the Off? | Yes; the real tools are in `ryo_profile` (outbound/profile) | Made | every crate needs the contract and none of the tools |
| 4 | Where the one counting allocator lives? | Here, in the crate proper (std only, the crate's one `unsafe impl`), for every engine crate's allocation tests and the `*_metered` images' `#[global_allocator]` | Settled | one definition for both; `test-only-features` needs no entry for the images |
| 5 | A separate family of metered images, the bar images untouched? | Yes: `*_metered` images compose real tools; the bar images stay byte for byte `InstrumentsOff` | Made | the bar is measured with no tool in it |
| 6 | Drop the dormant step ledger instead of moving it? | Yes: its columns come back as the clock's and the counts' METER rows | Made | its `configure` is called nowhere, so it never runs |
| 7 | How build 139's printed run counters (the `CHECK_SESSION` phase clocks) survive? | `ryo_profile::outbound::instruments::adapters::run_counters::adapter::InstrumentsRunCountersAdapter` reads thread CPU at the owners' points and prints the clock keys with build 139's names; it is Off in the product and every gate image | Accepted | owner: "we noop them when we dont want to measure"; no engine crate reads a clock |
| 8 | Nine tool contracts in one kit, or one trait with one Off? | One trait, `Instruments`, with one Off, `InstrumentsOff` | Accepted | owner: "yes you've amde it too comoplex simplify it" |
| 9 | Pick the tools by a cargo feature and a runtime list, or by the adapter passed in? | The adapter an edge passes to `new` | Accepted | owner: "the "feature flags" should be different adapters passed in" |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| The cost of each real tool at a point | outbound/profile | no timed runs here; a thread CPU read is a system call, so a per-kernel point costs more than a per-file one; it changes only the metered images |
| That `InstrumentsOff` vanishes in every crate's hot path after monomorphisation | the gate (bead .27) | proved by G1 and G5 at the gate, not here |
| Where each crate's points go | each crate's spec and each crate's spec.md section 9 | not this crate's |
| `Instructions`, `Samples`, `Hardware` adapters at a point | outbound/profile | they need a profiler running the process (Callgrind, perf) and record nothing outside one; their per-crate figures come out of process first |
