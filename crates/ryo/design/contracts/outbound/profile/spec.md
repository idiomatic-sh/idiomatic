# outbound/profile: Technical Requirements

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.171.21 | the spec work for this crate (drafting, review, owner audit) | open |
| ryo-fmx3.1.13.23.5.28 | the crate's build | open |

## 1. Purpose

`outbound/profile` (package `idiomatic-sh-ryo-profile`, library `ryo_profile`, published) holds every real measuring
tool,
each as one adapter of the one trait `ryo_measure::Instruments`: a clock, allocation counts, row counts, trace spans,
Callgrind instructions, perf samples, heap snapshots, hardware counters and build 139's run clocks, plus a tenth
adapter,
`InstrumentsOnAdapter`, which runs them all at once. It is its own crate so that no default build links any real tool:
the
product, every gate image, `Linter::new` and the `ryo` binary pass `InstrumentsOff` and never name this crate, and a
caller
who wants measuring opts in by depending on it and passing one of its adapters. What is measured is decided only by the
adapter an edge passes to `new`.

## 2. Scope

| In | Out |
|---|---|
| one adapter per real tool, and `InstrumentsOnAdapter` for all nine | the `Instruments` trait, `InstrumentsOff`, `Unmeasured`, `CountingAllocator`, `tool_contract` (domain/measure) |
| each tool's measuring code, once, in `tools/<tool>/service.rs` | placing points in the engine (each engine crate) |
| the port `InstrumentsPort` and its METER rows (`MeterLines`, `MeterLine`) | the out-of-process observer runner: heaptrack, perf, Callgrind (`tools/profile_tools`, the collector's library) |
| printing build 139's clock keys (`InstrumentsRunCountersAdapter`) | summing the clock keys at their owners' points (execute, project, scheduler, lint) |
| the port's fake `InstrumentsFake` and its contract | picking an adapter (edges: `ryo-profile`, the `*_metered` images, an SDK user) |

## 3. Definitions

| Term | Meaning |
|---|---|
| tool | one way of measuring a point: clock, allocations, counts, trace, instructions, samples, heap snapshot, hardware, run counters. |
| adapter | a `pub(crate)` struct implementing `Instruments` and `InstrumentsPort`, built by one `factory::<dir>()`. |
| point | a named place in an engine crate where `enter` and `leave` are called (`PointName`); this crate has none. |
| METER row | one line of a tool's report, answered by `InstrumentsPort::lines` and printed by the edge. |
| `Unmeasured` | ryo_measure's empty start value; every adapter here uses it, keeping its state inside itself. |
| run clocks | build 139's phase clock keys `prep read_parse first second project assembly admission bound_proofs worker_cpu`, printed as one `CHECK_SESSION clocks` line. |
| G5, G6 | gate checks: no tool symbol in `ryo`, `tm`, `vec`, `vec_ts`, `vec_rust` (G5); the `ryo` binary links no ryo_profile code (G6). |
| build 139 | the perf branch tip, commit 2a207464c. |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| measure | cpu-time =1.0.0, tracing =0.1.44, tikv-jemalloc-ctl =0.6.1, crabgrind =0.6.0, perf-event2 =0.7.4 (each in its tool module only) | the command line package's `ryo-profile` binary, the `*_metered` images' mains, an SDK user through `Linter::instrumented` | point (in a measuring composition only) |

## 5. Contract

### 5.1 Use cases (what the crate offers)

```rust
// none: the crate offers no use case of its own; it implements ryo_measure::Instruments for an edge to pass
```

### 5.2 Ports (what the crate needs or implements)

```rust
/// An Instruments (ryo_measure's one trait) that also answers its METER rows; every adapter of this crate implements
/// it, so an edge can pass any of them as `I: Instruments` and print what it measured afterwards.
pub trait InstrumentsPort: ryo_measure::instruments::interface::Instruments {
    /// The rows this adapter measured so far, one METER row per entry; called by the edge after the run to print them.
    fn lines(&self) -> MeterLines;
}

/// All the METER rows an adapter answers, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MeterLines(pub Vec<MeterLine>);

/// One METER row, printed as it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MeterLine(pub Box<str>);
```

### 5.3 Factories (how an edge builds it)

```rust
// ryo_profile::outbound::instruments::factory; each builds its pub(crate) adapter; every Start is Unmeasured

/// Thread CPU and wall time per point, with a latency histogram; takes nothing, returns the clock adapter.
pub fn clock() -> impl InstrumentsPort;
/// Allocator calls and bytes per point, read from ryo_measure's CountingAllocator; returns the allocations adapter.
pub fn allocations() -> impl InstrumentsPort;
/// Calls, rows in, rows out and outcomes per point; returns the counts adapter.
pub fn counts() -> impl InstrumentsPort;
/// One tracing span per point; returns the trace adapter.
pub fn trace() -> impl InstrumentsPort;
/// Callgrind collection on at enter, off at leave (a no-op outside Valgrind); returns the instructions adapter.
pub fn instructions() -> impl InstrumentsPort;
/// perf sampling enabled at enter and disabled at leave through its control FIFO; returns the samples adapter.
pub fn samples() -> impl InstrumentsPort;
/// jemalloc allocated and resident bytes at leave; returns the heap snapshot adapter.
pub fn heap_snapshot() -> impl InstrumentsPort;
/// Cycles, instructions and misses through perf_event_open, `unsupported` where the host refuses; returns the
/// hardware adapter.
pub fn hardware() -> impl InstrumentsPort;
/// Build 139's run clocks, one CHECK_SESSION clocks line under build 139's key names; returns the run-counters adapter.
pub fn run_counters() -> impl InstrumentsPort;
/// Every tool at once, the nine tools' rows in tool order; returns InstrumentsOnAdapter. Reads nothing.
pub fn on() -> impl InstrumentsPort;

/// Behind `fixtures`: the port's fake, recording each point entered and one METER row per leave, for tests of the
/// crates that take a kit; implements Instruments (Start = Unmeasured) and InstrumentsPort.
#[derive(Clone, Debug, Default)]
pub struct InstrumentsFake;
```

### 5.4 Key types

```rust
// MeterLines and MeterLine (5.2); the rest is ryo_measure's: Instruments, PointName, RowsIn, RowsOut, OutcomeName, Unmeasured
// 18 public lines in all: 0 USE CASES, 4 PORTS, 14 FACTORIES
```

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-PROFILE-1 | Every adapter MUST be a whole `Instruments`: any of the nine, or `factory::on()`, can be passed wherever `InstrumentsOff` is. | the ten `*_adapter_passes_tool_contract` tests, `fake_passes_the_contract` |
| REQ-PROFILE-2 | No default build MUST link it: the `ryo` binary, the SDK, every engine crate and every gate image never name this crate. | G5 and G6 `nm` lines; Tastemaker `instruments-composed-at-edge` |
| REQ-PROFILE-3 | The crate MUST NOT have a tool feature or a runtime switch: its one feature, `fixtures`, is test support; it reads no tool list; the adapter passed is the choice. | `cargo metadata` prints `{'fixtures': []}` |
| REQ-PROFILE-4 | State MUST be per thread, inside the adapter: every `Start` is `Unmeasured`; the state is a cell the adapter instance owns, never a `static` or `thread_local!`; no adapter type leaks into an engine signature. | listing check; Tastemaker `stateless-adapters`; the contract tests over threaded points |
| REQ-PROFILE-5 | Build 139's clock keys MUST survive: `InstrumentsRunCountersAdapter` reads thread CPU between enter and leave at the owners' points and prints `prep read_parse first second project assembly admission bound_proofs worker_cpu` under build 139's names. | test `run_counters_adapter_passes_tool_contract` |

## 7. Behaviour

```gherkin
Feature: measure a composition

  Scenario: the product measures nothing
    Given the product composition
    When it is built
    Then it passes InstrumentsOff to every service
    And no symbol of ryo_profile is in the binary

  Scenario: a caller opts in to every tool
    Given ryo-profile with no --tool argument
    When it composes the linter
    Then it passes factory::on() to every service's new
    And lines() answers the nine tools' rows in tool order

  Scenario: a caller picks one tool
    Given ryo-profile --tool clock
    When it composes the linter
    Then it passes factory::clock()
    And only clock rows are written

Feature: each adapter keeps the contract

  Scenario: balanced points
    Given any adapter of the crate
    When points are entered and left, nested and on several threads
    Then every enter is left
    And lines() parses as METER rows naming each point entered

  Scenario: a host that refuses hardware counters
    Given a host that refuses perf stat -e cycles
    When the hardware adapter leaves a point
    Then it writes unsupported, never a number

  Scenario: the run clocks
    Given the run-counters adapter
    When the owners' points are entered and left
    Then the CHECK_SESSION clocks line holds build 139's clock keys
    And worker_cpu counts only jobs off the calling thread
```

## 8. Performance

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| none (no perf-gains.tsv row); it costs the product nothing because no default composition links it | the whole crate | every `Start = Unmeasured`; default compositions pass `ryo_measure::InstrumentsOff` |

| Mechanism it must not change | Why |
|---|---|
| none of mechanisms.md belongs to it; M46's ledger columns come back as its METER rows | it measures; it is never on a default path |

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| G5: tool symbols in `tm`, `vec`, `vec_ts`, `vec_rust`, `ryo` | none | 0 |
| G6: ryo_profile code in the `ryo` binary | none | 0 |
| G1, G3, bar cells, landing-gate lines | n/a: absent from every gate image | the `*_metered` images never stand for a bar cell |

The cost of each real tool at a point (what a `ryo-profile` run adds) is measured by the crate's own bench,
`benches/performance.rs`, and its run profile (`benchmark-collector profile crate:ryo_profile`); it is not a gate
cell, since it changes only the measuring images (profiling.md section 9).

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| `factory::clock()` .. `factory::run_counters()` (nine) | nothing: each adapter holds only its own tool's per-thread state | `ryo-profile`'s `main` (the factory `--tool <name>` names), the `*_metered` images' mains, an SDK user before `Linter::instrumented(.., adapter, ..)` |
| `factory::on()` | nothing: `InstrumentsOnAdapter` holds the nine tools' per-thread states, never an adapter | `ryo-profile`'s `main` by default, the `*_metered` images, an SDK user |

| Never builds or reaches for itself | Handed in instead |
|---|---|
| a store, a scheduler, another Ryo crate's service, any engine crate, the SDK | not used |
| a global switch, a static configuration, an environment variable, a tool list | the adapter an edge picks |
| per-thread state in a `static` or `thread_local!` | a field of each adapter instance |

| No flags: build 139 behaviour switch | Replaced by |
|---|---|
| the lint images' `metered` cargo feature | the `*_metered` images pass an adapter |
| the cli's `profile` feature (flags-audit.md section 4) | the `ryo-profile` binary passes an adapter |
| a runtime tool list (`RYO_INSTRUMENTS`) | `factory::on()` reads nothing; one factory per tool |

`InstrumentsHardwareAdapter` answers `unsupported` where the PMU refuses, decided by the host's answer, never by a flag.

| Measuring point | Where | Rows in / out |
|---|---|---|
| none | a point inside a tool would measure the measuring | no |

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | Where does the crate live? | `crates/ryo/crates/outbound/idiomatic-sh-ryo-profile`, by the tree rules | Accepted | owner: "they can turn it on if they want sure but the default must not be that"; `tools/` is unpublished and an edge never imports an edge |
| 2 | Tools chosen by the adapter passed in, or by a cargo feature and a runtime list? | the adapter passed in: ten adapters, no feature, no runtime list | Accepted | owner: "the "feature flags" should be different adapters passed in" |
| 3 | How does one adapter run every tool? | the tenth adapter `InstrumentsOnAdapter` calls the same crate-private tool modules; no application service, no type with nine type parameters | Settled | owner: "simplify it"; PATTERN.md rule 3 holds with no exception |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| `tm check` against the three spec changes tm-entries.md 10d lists for this layout (`tools/` placement, `library-only` on a root of `pub mod outbound;`, `io-at-boundary` for `tools/samples/service.rs`, which opens perf's control FIFO) | the tm-steward | the specs are not released |
| each tool's cost at a point, as the bench measures it | the build (Integrator I6 to I8) | no timed run yet |
| whether `tikv-jemalloc-ctl` and the Callgrind client requests publish cleanly for every target the command line ships to | the build | a default install never builds them |
