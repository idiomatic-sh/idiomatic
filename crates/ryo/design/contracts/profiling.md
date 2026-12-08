# Profiling: Technical Requirements

## 0. Beads

<table>
<tr><th>Bead</th><th>What it tracks</th><th>State</th></tr>
<tr>
<td>ryo-fmx3.1.13.23.4.166</td>
<td>every crate profiled every way: checklist N and work-order lines for all crates</td>
<td>open</td>
</tr>
<tr>
<td>ryo-fmx3.1.13.23.4.166.1 to .23</td>
<td>per-crate profiling specs (<code>&lt;crate&gt;/spec.md section 9</code>): points, swappable parts, constructors</td>
<td>closed</td>
</tr>
</table>

## 1. Purpose

Every crate is measured every way, as a first-class part of the architecture, and measuring costs nothing in the
product. Owner: "every single crate needs to have profiling for every type of profiling set on it"; "it must be a first
class thing"; "we noop them when we dont want to measure ... we're just not paying the price to run the tooling". This
page defines the one measuring contract (`instrumentation::Instruments`), how every crate reports through it, which binary
or image composes each tool, the 39 active measures (P10 retired), coverage per crate and the
mechanisms that close the gaps, and the checks that hold every crate to it.

## 2. Scope

<table>
<tr><th>In</th><th>Out</th></tr>
<tr>
<td>The <code>Instruments</code> contract (<code>tools/instrumentation</code>) and its real adapters (outbound/profile)</td>
<td>Each crate's own points, swappable parts and constructors (locked per crate in each crate's spec.md section 9)</td>
</tr>
<tr>
<td>Every measurable (section 8.2) and its coverage per crate (section 8.3)</td>
<td>The cost of each real tool at a point (not measured; section 11)</td>
</tr>
<tr><td>Which image or binary each reading comes from</td><td>The one-edit bar (unchanged here)</td></tr>
<tr><td>The brief item every crate carries and the script that checks it</td><td></td></tr>
</table>

## 3. Definitions

<table>
<tr><th>Term</th><th>Meaning</th></tr>
<tr>
<td>Instruments</td>
<td>The one measuring trait, <code>instrumentation::Instruments</code>: <code>enter</code>, <code>leave</code>,
<code>outcome</code>.</td>
</tr>
<tr>
<td><code>Off</code></td>
<td>The one Off adapter: zero-sized, inline enter returns Unmeasured, inline leave/outcome return unit; every default
composition passes it.</td>
</tr>
<tr>
<td>Real adapter</td>
<td>An <code>Instruments</code> adapter in <code>ryo_profile</code> that measures something (clock, allocations, counts,
trace, instructions, samples, heap snapshot, hardware, run counters, or the five-tool combination).</td>
</tr>
<tr>
<td>Point</td>
<td>A typed place a crate measures: a variant of the crate's <code>&lt;Crate&gt;Point</code> enum, mapped to a stable
<code>PointName</code> such as <code>operators.kernel.select</code>.</td>
</tr>
<tr>
<td>METER row</td>
<td>One output row per point and tool:
<code>METER\t&lt;point&gt;\t&lt;crate&gt;\t&lt;tool&gt;\t&lt;key&gt;=&lt;value&gt;..</code>.</td>
</tr>
<tr>
<td>Metered image</td>
<td>A <code>*_metered</code> image: a gate image's code with a real adapter in its <code>main</code>; never stands for a
bar cell.</td>
</tr>
<tr>
<td>Observer</td>
<td>An out-of-process tool wrapping a run (Callgrind, Cachegrind, perf, heaptrack, strace, the heap observer).</td>
</tr>
<tr>
<td>CROSSED</td>
<td>A sheet's line saying how often an interface is crossed (per file, step, worker, request, cell).</td>
</tr>
<tr><td>P&lt;n&gt;</td><td>A measure of the inventory (section 8.2).</td></tr>
<tr>
<td>M&lt;n&gt; (this page)</td>
<td>A mechanism of section 8.4 that closes coverage gaps; not mechanisms.md's rows.</td>
</tr>
<tr><td>O&lt;n&gt;</td><td>A decision of section 10.</td></tr>
</table>

## 4. Context

<table>
<tr><th>Imports (Ryo crates)</th><th>Outside crates</th><th>Called by</th><th>Crossed per</th></tr>
<tr>
<td>Instrumentation has no normal dependencies. Its tests and optional recording feature are product-independent. Providers use only language's re-exports.</td>
<td>Real tools live in profile and the collector.</td>
<td>Measured services and edges</td>
<td>Point</td>
</tr>
</table>

Require the full Instruments bound or environment-associated equivalent at measured services. Point-free crates use
their own brief's dependency set. Table imports `instrumentation` for its index-build point. Symbols uses enclosing
points for token work. SDK points remain private.

## 5. Contract

### 5.1 Use cases (what the crate offers)

```rust
/// A measured component receives the kit from its caller and calls it at its typed points.
pub trait instrumentation::Instruments: Clone + Send + Sync + 'static {
    /// What `enter` hands back to `leave` (a start time, a counter snapshot, or `Unmeasured` when Off).
    type Start;
    /// Marks entry into a point; called before the work the point covers.
    fn enter(&self, point: instrumentation::PointName) -> Self::Start;
    /// Close each span once on its originating thread, innermost first, including refusals and early returns.
    /// Reports the caller’s named counts. An empty slice and a named zero are distinct.
    fn leave(&self, start: Self::Start, counts: &[instrumentation::MeasurementCount]);
    /// Records how a point answered (ok, refused, found, missing), for outcome rates.
    fn outcome(&self, point: instrumentation::PointName, outcome:
        instrumentation::OutcomeName);
}
```

### 5.2 Ports (what the crate needs or implements)

The real tools are adapters of the port in `ryo_profile` (outbound/profile), which adds the output:

```rust
/// A real measuring tool: an `Instruments` adapter that can also print what it measured.
pub trait ryo_profile::outbound::instruments::interface::InstrumentsPort:
        instrumentation::Instruments {
    /// The METER rows of this run, printed by `ryo-profile` or a metered image after the run.
    fn lines(&self) -> ryo_profile::outbound::instruments::types::MeterLines;
    /// Finalize all instance writers after joins so the caller may exit. Repeated calls are harmless.
    fn finish(&self);
}

/// The run counters' tool (the run-counters adapter and `on`): it also answers build 139's clock keys.
pub trait ryo_profile::outbound::instruments::interface::RunClocksPort: InstrumentsPort {
    /// The one `CHECK_SESSION clocks` line (outbound/profile/spec.md section 9), printed after the run.
    fn clocks(&self) -> ryo_profile::outbound::instruments::types::ClocksLine;
}
```

### 5.3 Factories (how an edge builds it)

```rust
/// The Off adapter every default and gate composition passes; its `Start` is `Unmeasured` and every call is empty.
pub struct instrumentation::Off;
/// Thread CPU, wall, self CPU, off-CPU and latency histogram per point (`ryo_profile::outbound::instruments::factory`).
pub fn clock() -> impl InstrumentsPort;
/// dhat's allocated blocks and bytes per point with one worker, in a binary whose global allocator is `dhat::Alloc`.
pub fn allocations() -> impl InstrumentsPort;
/// Calls, rows in and rows out per point.
pub fn counts() -> impl InstrumentsPort;
/// One span per point entry in build 139's Chrome trace, written to the file the edge names.
pub fn trace(file: TraceFile) -> impl InstrumentsPort;
/// All adapters in the child share its InstructionControl. Toggle Callgrind only on the executing thread’s
/// outermost enter and final leave, with collection initially off.
pub fn instructions(control: InstructionControl) -> impl InstrumentsPort;
/// One shared FIFO session serializes depth transitions and nonblocking perf writes; failures mark unsupported.
pub fn samples(control: PerfControl) -> impl InstrumentsPort;
/// dhat's live and peak bytes per point with one worker, in a binary whose global allocator is `dhat::Alloc`.
pub fn heap_snapshot() -> impl InstrumentsPort;
/// Hardware cache and branch counters, where the host supports them.
pub fn hardware() -> impl InstrumentsPort;
/// Build 139's run clocks: METER rows and one `CHECK_SESSION clocks` line through `RunClocksPort::clocks`.
pub fn run_counters() -> impl RunClocksPort;
/// The five in-process tools at once (hardware, trace, counts, run counters, clock): `ryo-profile` with no `--tool`.
pub fn on(file: TraceFile) -> impl RunClocksPort;
```

<table>
<tr><th>Composition</th><th>Passes</th></tr>
<tr>
<td>The product: the SDK's <code>Linter::new</code>, the <code>ryo</code> binary, the <code>tm</code>, <code>vec</code>,
<code>vec_ts</code>, <code>vec_rust</code> images</td>
<td><code>instrumentation::Off</code></td>
</tr>
<tr>
<td><code>ryo-profile</code> (the profiler package <code>idiomatic-sh-ryo-profiler</code> in
<code>tools/profiler</code>, outside the <code>ryo</code> package)</td>
<td><code>factory::on(trace_file)</code>, or the one adapter <code>--tool &lt;name&gt;</code> names</td>
</tr>
<tr>
<td><code>ryo-profile-alloc</code> (the same package; its global allocator is <code>dhat::Alloc</code>)</td>
<td><code>factory::allocations()</code>, or <code>factory::heap_snapshot()</code> with <code>--tool heap</code></td>
</tr>
<tr>
<td>Instrumented SDK user</td>
<td>Caller supplies languages, pool, cache, instruments and the fifth session report.</td>
</tr>
<tr><td>Diagnostic images</td><td>Fixed factory::on(TraceFile(..)); §8.1 defines their five tools and reports.</td></tr>
</table>

Use benchmarks/spec.md §9’s composition at each image: off for one-call cold, at_with(root, kit.clone()) for retained,
memory_with(kit.clone()) for reusable replay/harness. Plain images use the SDK's Off and
check_session_line().
Each metered twin passes check_session_line_with(kit.clone()) so its session report measures through the same kit.
Keep node_counters_event in the harness.

### 5.4 Key types

```rust
/// A point's stable name (two or more dotted components), mapped from each crate's `<Crate>Point` enum.
pub struct instrumentation::PointName(&'static str);
/// A name and full-width amount supplied by the caller.
pub struct instrumentation::MeasurementCount {
    pub name: instrumentation::CountName,
    pub value: instrumentation::CountAmount,
}
/// How a point answered, for outcome rates.
pub struct instrumentation::OutcomeName(&'static str);
/// The Off adapter's `Start`: nothing was measured.
pub struct instrumentation::Unmeasured;
```

### ReplayCase and the shared runner

`ReplayCase` belongs to shared development tooling. A case lives in the crate that owns the production
operation. The shared runner owns sample setup, tool selection, observation and verification. The shipped
operation accepts the existing `Instruments` contract. A replay can call the same operation on a clean
checkout with only the owning package and its dependencies.

```rust
pub struct Preparation<State, Oracle> {
    pub prepared: State,
    pub expected: Oracle,
}

pub trait ReplayCase<I: Instruments> {
    const OPERATION: OperationId;

    type Prepared;
    type Expected;
    type Output<'a>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError>;

    fn run<'a>(state: &'a mut Self::Prepared) -> Self::Output<'a>;

    fn verify<'a>(
        expected: &Self::Expected,
        actual: Self::Output<'a>,
        checks: &mut OracleChecks,
    )
    where
        Self::Prepared: 'a;
}
```

`prepare` returns a fresh `Preparation` for each sample. The runner passes its `prepared` field to
`run` and its `expected` field to `verify` after stopping the clocks. In `verify`, call `checks.check(name, result)` once for each independent
reference expectation. One named check may compare an entire sequence of captured IDs. Empty or
duplicate oracle names and an empty verification fail. A normal run prints one `CHECK` row per
requirement with its status, operation, requirement name and sample details. After a failed case,
the suite attempts the remaining selected cases and samples. `finish()` returns their aggregate
verdict. Only fully verified samples emit `REPLAY`, `POINT`, `OUTCOME` and `OPERATIONS`
measurement rows. A writer error ends the command immediately. The runner can report an unwinding
case panic; process termination or an abort ends the invocation. `--list` prints only matching
operation IDs.

Product package benches import the typed `ryo_replay` facade. Its `RecordingKit` implements
`instrumentation::Instruments`, and registration requires the case to accept that concrete kit.
Ryo’s bench-only package at `crates/ryo/tools/benchmark` owns capture validation, timing, observation verification and the typed runner. The replay kit composes the shared recorder with Ryo’s clock. The independent library tests without a product capture or product dependency. The Ryo benchmark tool retains the frozen adapter trace. [Tool ownership](tooling-ownership.md)

`Capture` contains the immutable input, starting state and independently recorded answers. `OperationId`
identifies the selected case's production operation. Its capture records the typed production point that
accounts for that work. `Output<'a>` lets the result borrow prepared storage through verification.

1. **Capture.** Run the pinned reference workload on a real project such as Django. Select the invocation
   reproducibly and record its project and engine revisions, workload, settings, worker count, component and
   invocation identity. Preserve input order, duplicates, starting state, relevant collaborator replies and
   expected outputs. Store the capture with the owning crate and pin its digest. Bootstrap a new crate from a
   capture of the matching reference boundary. At integration, exercise it through the candidate's real callers.
2. **Replay.** Select the case and capture through the package's Cargo bench target. For every sample and
   collector pass, load the verified capture and call `prepare` with the runner's kit to restore fresh state.
   Enable collection for `run`, which must complete the production work. Consume lazy iterators during
   `run` when iteration is part of the operation. The output can borrow a completed result.
   Pass the result through `std::hint::black_box` before ending the measurement. Verify against the stored
   answer after collection. Include destruction in `run` when release is part of the production operation.
   Otherwise retain the result through verification and dispose of it outside the sample.
   The shared runner's TOML adapter checks artifact bytes against the manifest before exposing a capture.
   Its public capture view returns verified bytes and counts to case decoders. Its argument parser and Divan
   report reader own their text formats. Internal collection compares every named count, its value and operation identity. TM places the Ryo benchmark and profiler packages separately. The repository root places the independent instrumentation package.
   The dev runner's `src/collector.rs` reads the monotonic wall clock and current-thread CPU clock for each
   interval. Package cases and shipped engine operations receive instruments through their existing contracts.
   Each use case, service and concrete adapter can be exercised in isolation.
3. **Compare.** Run both revisions with the same capture digest, case, workers and collector settings. Require
   correctness on both arms before comparing costs. Index construction emits `table.row_lookup.build` in
   both the crate replay and the engine. For per-key `get`, replay the recorded sequence under one outer
   measurement and report its lookup count. The integrated profile attributes those probes to the enclosing
   caller, keeping timers outside the key loop. Retain N/4N growth and existing specialized allocation proofs.
4. **Verify the whole path.** Run the metered executable on the pinned project with real collaborators. The
   root injects one session kit through the same production code. Check full findings, point counts, row
   counts and nesting against expectations fixed by the fixture. Compare a child's own CPU separately from
   its parent's inclusive cost. Ordinary product and scored images keep their existing Off composition.
5. **Require tool evidence.** Use the §8.3 applicability matrix and §9.2 output checks. Collect clock, counts,
   hardware, trace and run counters together in the diagnostic run. Collect allocations, heap snapshots,
   instructions and samples in their designated separate runs. Preserve actual host refusals and raw evidence.
   Report process-wide memory and external observer totals at the measured scope. A missing required reading,
   changed expected answer or dropped child point must fail CI even if the run exits successfully.

For domain crates, put the case for each covered service in `benches/suites/<subject>.rs`. Its real
fixture belongs under `tests/fixtures/<subject>/<case>/`. Its `case.toml` identifies the actual inputs and
expected outputs, their digests and provenance. A domain test and its replay may share the case. See the
[domain test suites](PATTERN.md#domain-test-suites) for fixture and allocation proofs. Nu-hex keeps the
role-specific paths in the [execute example](application/execute/spec.md#91-component-replays).

Declare `benches/performance.rs` as the replay target and disable automatic bench discovery when
`benches/*.rs` also contains case modules. Declare any other required benchmark targets explicitly.
Compile each component file as a module of its target. For a private component, include that same file under
`#[cfg(test)]` in its owning module. The Cargo entry point selects and runs its case in the owning package's
optimized library test harness. Compile the executable before measuring. A CI run compares the mapped files
to the case source files recorded by the runner after successful verification and fails on an orphaned file.
This checks execution independently of the three structural TM rules.

The [table replay](domain/table/spec.md#91-domain-replay-example) and
[execute replays](application/execute/spec.md#91-component-replays) specify the files, prepared states and
expected results for the two architectures. See the [three structural checks](tm-entries.md#10e-component-replays).

## 6. Requirements

Each crate tests and probes only itself, owns its inputs and mocks external traits locally. Its fit probe checks
its own listing composes. No crate exports test code, consumes another crate’s test code or inputs, or declares a
Cargo feature for tests. This includes shared fakes, helpers and generic conformance cases.

<table>
<tr><th>ID</th><th>Requirement</th><th>Verified by</th></tr>
<tr>
<td>REQ-PROF-01</td>
<td>Every public constructor of a service, adapter or use-case implementation whose interface is CROSSED per file, step,
worker or request MUST take <code>I: Instruments</code> (generic, or its environment's <code>Instruments</code> type),
at construction. The service owns measurement; its operation accepts only domain inputs.</td>
<td><code>profiling.py static</code> N49; Tastemaker <code>service-takes-instruments</code></td>
</tr>
<tr>
<td>REQ-PROF-02</td>
<td>Every such crate MUST call <code>enter</code>/<code>leave</code> at its own typed points (each public method, and
inside it each phase, stage, kernel or function worth seeing) with the rows read and made.</td>
<td>Each emitting crate drives its own points with its private recorder, checking entry and balanced leaves
for every exercised variant (N42).</td>
</tr>
<tr>
<td>REQ-PROF-03</td>
<td>Points MUST stay outside a per-cell, per-row, per-element or per-token loop; the sheet names each such place on one
line.</td>
<td>review; <code>profiling.py static</code> (NOT MEASURED AT A POINT)</td>
</tr>
<tr>
<td>REQ-PROF-04</td>
<td>Engine crates MUST NOT import <code>ryo_profile</code>, read a clock, count allocations, open a tracing span or call
a
profiler itself.</td>
<td><code>profiling.py static</code> N53; Tastemaker <code>no-local-timing</code>, <code>measure-is-pure</code></td>
</tr>
<tr>
<td>REQ-PROF-05</td>
<td>Only edges MUST pick tools, and every default composition MUST pass <code>Off</code>.</td>
<td>Tastemaker <code>instruments-composed-at-edge</code>; gate-nocopy.md G5, G6</td>
</tr>
<tr>
<td>REQ-PROF-06</td>
<td>Edges select measurement by injecting adapters. Cargo features and runtime tool lists MUST NOT select tools.</td>
<td>spec.md section 9; gate-nocopy.md G6</td>
</tr>
<tr>
<td>REQ-PROF-07</td>
<td>Every part worth swapping on its own (a kernel collection, a set of checks, a phase, a stage, a pool, a parse or
fill strategy) MUST be injected through <code>new</code>, unless it is per cell, row, element or token (said on one
line).</td>
<td>the brief's SWAPPABLE PARTS; review</td>
</tr>
<tr>
<td>REQ-PROF-08</td>
<td>Benchmark the crate's named public entry at N and 4N in both arms.</td>
<td>Owning brief §5 check IDs</td>
</tr>
<tr>
<td>REQ-PROF-09</td>
<td>Collect every applicable observer by crate.</td>
<td>Joined capture and build evidence (§9.4)</td>
</tr>
<tr>
<td>REQ-PROF-10</td>
<td>Engine points MUST name their emitting crate and no language or rule. A language library uses its own prefix. Point
names have two or more dotted components.</td>
<td>leaks.py L1, L2</td>
</tr>
</table>

### 6.1 Verification: `checks/profiling.py`

```text
usage: profiling.py static [FOLDER ...]         (default: every crate folder of the contracts that is not DROPPED)
       profiling.py outputs DIR [--crate LIB]   (by-crate.json and, for a metered capture, meter.txt)
       profiling.py plant                       (exit zero only when each planted failure is detected)
```

- Crates: the folders of check-graph.py's tree (`domain/*`, `application/*`, `outbound/*`, `inbound/*`, `edges/*`,
  `languages`) plus `benchmarks`, less a folder whose sheet.md starts `DROPPED` (inbound/describe). Engine crates: every
  one but `edges/sdk`, `edges/cli` (they compose it), `outbound/profile`
  (the real tools)
  and `benchmarks` (the images).
- `static` prints one line per failure, `<FOLDER> <N-line> <what>`, and checks:
  1. N56 checks the PROFILE labels and DONE WHEN references. Use the §5 check ID, its runnable Command and separate
     Passes when cell (templates/brief.md).
  2. N49 statically checks FACTORIES Service/Impl::new spelling, environment slots and a prose-listed exclusion.
     It cannot prove crossing frequency. Audit every factory and environment carrier at its actual caller against
     the owning brief. Require a failing source fixture for an uninstrumented per-file factory and a passing real
     per-element boundary. Apply tm-entries.md §5.13's service-takes-instruments rule.
  3. N50 checks public engine point declarations/conversions against listings. Inspect the actual types file, and
     exercise private edge points through their callers.
  4. (N55) every POINTS entry marked `(per step)` has a LANDING GATE line naming it with "+0.2% instructions or less
     against
     build 139 on fastapi and dagster, with Off".
  5. (N42) engine crates whose POINTS line is not `none`: tests.tsv has a row named `<crate>_enters_every_point`.
  6. (N57) every crate that takes the instruments: the sheet's IMPORTS line names `instrumentation`, and the brief's MAY IMPORT
     item
     names `instrumentation`; a language reaches it through `ryo_language`'s re-export, so its IMPORTS line is `language`.
  7. (N53) engine crates: no api.txt item line, moves.tsv destination or note, or brief MAY IMPORT names
     `profile_tools`,
     `idiomatic-sh-profile-tools`, `ryo_profile`, `idiomatic-sh-ryo-profile`, `Kit::all_on`, or a real tool type
     (outbound/profile,
     the tools' home, is not an engine crate for this check, as `benchmarks` was not).
  8. (N58) every crate: no api.txt item line (above `# NO LONGER PUBLIC`, tag dropped) names `ryo_operators::Profile`,
     `profile::interface::Profile`, `LedgerLines`, `LintRound`, `#[metered]`, `#[unmetered`, `ryo_measure::Meter`,
     `Timed<`, or an Env `::Profile` slot.
  9. (N12) lint-path briefs (lint, sdk, cli) carry the `PRICE_BY_CRATE=1` command.
  10. The standalone utility passes its signed-API, locked-source, exact instruction-parity and allocation gates. Repository Cargo ownership checks cover every dependency kind and feature.
- Table's index build emits its own point. Both point validation and the output checker must require
  its clock, counts and trace records when exercised. A capture missing table's row must fail.
- The listing and tests.tsv row checks cannot drive methods or prove fixture or source contents. Run the point
  coverage tests of each emitting crate, including each of the nine providers’ own inputs.
  Point-free crates have no such test.
  The static plants for omitted PROFILE, missing constructor instruments and retired LintRound must report N56, N49
  and N58 respectively. Profile owns observer_unsupported_is_recorded_not_numbered; benchmarks owns
  metered_images_build_and_print_meter_rows.
- The static check verifies the contract. The outputs check must reject missing meter.txt on a metered run, an absent
  required tuple and a kind with only a matching prefix.
  Acceptance requires the exact schema, capture partitions, raw evidence and negative tests in §9.2.

## 7. Behaviour

```gherkin
Feature: Measuring through the injected instruments

  Scenario: The product measures nothing
    Given the SDK's Linter::new composes Off
    When a lint call runs
    Then every enter and leave is an empty inline call
    And the release binary holds no ryo_profile symbol (gate-nocopy.md G5)

  Scenario: Timing a run
    Given the profiler test writes its own miniature Rust packages in a fresh temporary directory
    When it runs the documented README query there with the clock adapter
    Then stdout matches the README header and four tab-separated rows with final LF, status zero
    And stderr has clock METER rows and no CHECK_SESSION clocks line (outbound/profile/tests.tsv:17–19)

  Scenario: A crate reports every point
    Given a crate's service built with that crate's private mock of Instruments
    When its own tests exercise its public methods
    Then local assertions verify that every declared point enters and balances its leaves

  Scenario: A service constructor without instruments
    Given an api.txt FACTORIES line `pub fn ..Service::new(..)` that names no instrumentation bound
    When profiling.py static runs
    Then it prints an N49 line for that crate
```

From the assembled repository root, run the profiler package’s own clock test. Its test target creates the package
tree, sets the child’s working directory to its temporary root and supplies the README query and expected bytes
locally (outbound/profile/tests.tsv, ryo_profile_binary_prints_meter_rows).

```bash
cargo test --manifest-path tools/Cargo.toml -p idiomatic-sh-ryo-profiler --release \
  --test profile ryo_profile_binary_prints_meter_rows -- --exact
```

Require one passing test. It checks the profiler’s status, golden stdout and clock diagnostics described above.

## 8. Performance

### 8.1 Which image each reading comes from

<table>
<tr><th>Reading</th><th>Image</th><th>Why</th></tr>
<tr><td>Timed gate</td><td>Plain binaries use Off.</td><td>No tool readings enter timing cells.</td></tr>
<tr>
<td>Metered twins</td>
<td>vec_metered, vec_ts_metered, vec_rust_metered</td>
<td>on(TraceFile): clock, counts, trace, hardware, run_counters</td>
</tr>
<tr><td>Profiler</td><td>ryo-profile calls ryo_cli::resources::run with the selected adapter.</td>
<td>Measure query run and validate at their entered engine points. Metered lint images invoke the SDK.
The run_counters adapter supplies the nine-key clocks record.</td></tr>
<tr><td>SDK</td><td>Caller passes its adapter and report.</td><td>Only its selected measurements.</td></tr>
</table>

Read the 27-field CHECK_SESSION live record on stderr in lint images and stdout after replay receipts. Preserve order:
calls requests failed_calls programs bindings sources reads parses distinct_pairs skipped evaluated productive empty
refused prep read_parse first second project assembly admission bound_proofs literal_positions certified_pairs
requirement_programs requirement_bindings visit_projects. The eight clock fields in live are zero placeholders.
For each reason emit UNANSWERED, emit ADMISSION_EPOCH, and emit TM_ROUND_COUNTS only when an epoch size exceeds one.
Keep HARNESS_STARTUP at the image and ryo::node_counters run/runs/nodes in the harness.

Compare real phase CPU seconds from a separate diagnostic stderr CHECK_SESSION clocks record, on matched metered
139 and candidate workloads. It carries prep, read_parse, first, second, project, assembly, admission, bound_proofs
and additional worker_cpu. At each completed nonempty epoch replace published bound_proofs with session cumulative
proof CPU. Count fields stay in live. No environment selection in a metered main. The dedicated profiler prints real
clocks for run_counters or on; clock alone emits only METER. Plain binaries emit no METER or diagnostic clocks.

### 8.2 Every measurable: inventory

Scope: **crate** = must list every crate; **run** = one figure per workload, produced by the owner named, and
per crate through the crate's bench (M4) where the matrix says so. Today = build 139 (2a207464c) and its evidence tools.

<table>
<tr><th>Id</th><th>Group</th><th>Measure</th><th>Tool</th><th>Unit</th><th>Today</th><th>Scope</th><th>Owner</th></tr>
<tr>
<td>P1</td>
<td>time</td>
<td>Wall time per run, 1 and 10 workers</td>
<td><code>wait4</code>/GNU time (<code>price.py</code>, <code>gate-window.py</code> cells <code>wall1</code>,
<code>wall10</code>); <code>profile_tools</code> <code>Observer::Native</code></td>
<td>s</td>
<td>yes, whole run (judged <code>wall10</code>, ordinary <code>wall1</code> informational, replay <code>wall1</code>
judged)</td>
<td>run</td>
<td>benchmarks</td>
</tr>
<tr>
<td>P2</td>
<td>time</td>
<td>CPU time per run (user + system)</td>
<td>same (<code>cpu1</code>, <code>cpu10</code>, judged)</td>
<td>CPU-s</td>
<td>yes, whole run</td>
<td>run</td>
<td>benchmarks</td>
</tr>
<tr>
<td>P3</td>
<td>time</td>
<td>Nine diagnostic phase clocks</td>
<td>§8.1 CHECK_SESSION clocks</td>
<td>CPU-s</td>
<td>Paired metered runs</td>
<td>run</td>
<td>lint, execute, project, SDK</td>
</tr>
<tr>
<td>P4</td>
<td>time</td>
<td>Start-up: zero-file request wall, CPU, RSS; <code>HARNESS_STARTUP process_cpu request provider</code></td>
<td><code>startup-nine.py</code>, <code>gate-window.py</code> (<code>startup_wall</code>, <code>startup_cpu</code>,
<code>startup_rss</code>); the image's stderr ; replay judges startup_wall only, startup_rss is info</td>
<td>ms, MiB</td>
<td>yes</td>
<td>run</td>
<td>SDK lint images retain their independent gate. For CLI run the product over an empty directory using the
query-run fixture’s FUNCTIONS query on both arms. Compare wall, child CPU and peak RSS (edges/cli/brief.md I11).</td>
</tr>
<tr>
<td>P5</td>
<td>time</td>
<td>Warm rerun and one-edit CPU and wall</td>
<td><code>window-warm.py</code> (<code>warm_cpu</code>, <code>warm_wall</code>, <code>edit_cpu</code>,
<code>edit_wall</code>); Asymptote <code>warm-cpu-s</code>, <code>edited-cpu-s</code></td>
<td>CPU-s, s</td>
<td>yes</td>
<td>run</td>
<td>cache, lint, sdk</td>
</tr>
<tr>
<td>P6</td>
<td>time</td>
<td>CPU samples per crate (on-CPU time at native speed)</td>
<td><code>perf record -e cpu-clock:u -F 249</code> (<code>Observer::Samples</code>)</td>
<td>samples, %</td>
<td>whole run only; no crate split</td>
<td>crate</td>
<td>benchmarks (M2)</td>
</tr>
<tr>
<td>P7</td>
<td>time</td>
<td>Off-CPU time per crate (lock waits, I/O waits, idle)</td>
<td>none; M1 (the clock adapter: wall less thread CPU at a point); <code>perf sched</code> where tracepoints are
permitted (not here: <code>perf_event_paranoid=2</code>, sched tracepoints refused)</td>
<td>ns</td>
<td>no</td>
<td>crate</td>
<td>each crate's points (the clock adapter; M1)</td>
</tr>
<tr>
<td>P8</td>
<td>time</td>
<td>Use-case call time per method: calls, thread CPU, wall, self CPU</td>
<td>none (main's <code>NodeCounters</code> per operator only, private)</td>
<td>calls, ns</td>
<td>no</td>
<td>crate</td>
<td>each crate's points (the clock adapter; M1)</td>
</tr>
<tr>
<td>P9</td>
<td>time</td>
<td>At leave retain exact max_ns and log2 wall-ns bucket counts. For p50/p90/p99 return the lower edge of the first
bucket reaching ceil(p*N); zero has its own bucket. Emit no row for an unentered point.</td>
<td>none</td>
<td>ns</td>
<td>no</td>
<td>crate</td>
<td>each crate's points (the clock adapter; M1)</td>
</tr>
<tr>
<td>P10</td>
<td>time</td>
<td><s>Per-step CPU ledger (STEP-COSTS)</s></td>
<td>removed</td>
<td>-</td>
<td>no (dormant)</td>
<td>-</td>
<td>-</td>
</tr>
<tr>
<td>P11</td>
<td>time</td>
<td>Thread utilisation: sample each worker TID at start and before teardown. Divide its CPU delta by elapsed wall.
Aggregate busy CPU over wall times actual workers. <code>scheduler.off_owner_job</code> counts off-caller callbacks;
<code>scheduler.job</code> counts every callback.</td>
<td><code>CHECK_SESSION clocks</code> holds worker_cpu and signed admission; live keeps zero clock placeholders.
<code>quiet-nine.py</code>
<code>cpu_over_wall</code></td>
<td>ratio</td>
<td>partial (aggregate only)</td>
<td>run</td>
<td>scheduler</td>
</tr>
<tr>
<td>P12</td>
<td>time</td>
<td>Start-up split by crate</td>
<td>none (start-up cells are whole run)</td>
<td>Ir, ns</td>
<td>no</td>
<td>crate</td>
<td>benchmarks (M2 over the zero-file workload)</td>
</tr>
<tr>
<td>P13</td>
<td>instructions</td>
<td>Instructions per crate, exclusive</td>
<td>Callgrind (<code>price-line-run.py ... cg</code>), <code>price-root-split.py</code> <code>PRICE_BY_CRATE=1</code>
through <code>crate-map-from-moves.tsv</code> (G1, +0.2%)</td>
<td>Ir</td>
<td>yes for the code the five workloads run</td>
<td>crate</td>
<td>benchmarks</td>
</tr>
<tr>
<td>P14</td>
<td>instructions</td>
<td>Instructions inclusive per crate and per interface method; call counts</td>
<td><code>price-callgraph.py</code> (function-level self, inclusive, edges)</td>
<td>Ir, calls</td>
<td>function level only</td>
<td>crate</td>
<td>benchmarks (M2)</td>
</tr>
<tr>
<td>P15</td>
<td>microarch</td>
<td>Simulated cache misses (I1, D1, LL) per crate</td>
<td>Cachegrind <code>--cache-sim=yes</code> (today <code>profile_tools</code> passes <code>--cache-sim=no</code>)</td>
<td>misses</td>
<td>no</td>
<td>crate</td>
<td>benchmarks (M3)</td>
</tr>
<tr>
<td>P16</td>
<td>microarch</td>
<td>Simulated branch mispredictions per crate</td>
<td>Cachegrind <code>--branch-sim=yes</code> (today <code>--branch-sim=no</code>)</td>
<td>mispredicts</td>
<td>no</td>
<td>crate</td>
<td>benchmarks (M3)</td>
</tr>
<tr>
<td>P17</td>
<td>microarch</td>
<td>Raw cycles, instructions, cache_misses, branch_misses or unsupported; reader derives IPC only for supported counts
and nonzero cycles, otherwise unsupported</td>
<td><code>perf stat -e cycles,instructions,...</code></td>
<td>cycles, ratio</td>
<td>no; <strong>not supported on this host</strong> (<code>perf stat</code>: <code>&lt;not supported&gt;</code> for all
four)</td>
<td>run, crate</td>
<td>benchmarks (M3, on a PMU host)</td>
</tr>
<tr>
<td>P18</td>
<td>memory</td>
<td>Peak RSS per run</td>
<td><code>wait4</code> <code>ru_maxrss</code> (<code>rss1</code>, <code>rss10</code>, <code>startup_rss</code>,
info)</td>
<td>MiB</td>
<td>yes, whole run</td>
<td>run</td>
<td>benchmarks</td>
</tr>
<tr>
<td>P19</td>
<td>memory</td>
<td>Peak requested heap (high water)</td>
<td>jemalloc hook observer <code>heap.so</code> (<code>gate-paths.conf</code> <code>HEAP_OBSERVER</code>,
<code>heap1</code>, <code>heap10</code>, judged)</td>
<td>bytes</td>
<td>yes, whole run</td>
<td>run</td>
<td>benchmarks</td>
</tr>
<tr>
<td>P20</td>
<td>memory</td>
<td>Heap at peak per crate (live bytes at the high water, by asking crate)</td>
<td>heaptrack (<code>Observer::Heap</code>); <code>price-heap.c</code> sites</td>
<td>bytes</td>
<td>whole run; no crate split</td>
<td>crate</td>
<td>benchmarks (M2)</td>
</tr>
<tr>
<td>P21</td>
<td>memory</td>
<td>Allocator calls per crate</td>
<td>Callgrind edges into <code>_rjem_malloc</code> .. (<code>price-malloc-calls.py</code>, G3, +0.5%)</td>
<td>calls</td>
<td>total only</td>
<td>crate</td>
<td>benchmarks (M2)</td>
</tr>
<tr>
<td>P22</td>
<td>memory</td>
<td>Allocated bytes per crate (cumulative)</td>
<td><code>price-heap.c</code> (count, bytes per 24-frame stack); heaptrack</td>
<td>bytes</td>
<td>sites only; no crate split</td>
<td>crate</td>
<td>benchmarks (M2)</td>
</tr>
<tr>
<td>P23</td>
<td>memory</td>
<td>Allocations independent of N (per-file allocations constant in cells and files)</td>
<td>counting allocator contract tests (lint <code>tests/allocation.rs</code>, measure
<code>blocks-per-file-beyond-parser</code>; execute, project, screen, store per PATTERN 8 layer 4)</td>
<td>blocks</td>
<td>drafted in 12 crates</td>
<td>crate (hot path)</td>
<td>each crate (M6)</td>
</tr>
<tr>
<td>P24</td>
<td>memory</td>
<td>Cell crossings: <code>owned_cell</code> 0, <code>fact_cell + fact_at</code> = cells read</td>
<td>table spike C's <code>crossings</code> counters (test-only)</td>
<td>count</td>
<td>drafted in 10 crates</td>
<td>crate (hot data)</td>
<td>table (counters), each crate</td>
</tr>
<tr>
<td>P25</td>
<td>memory</td>
<td>Retained answer bytes after the run (row 18)</td>
<td>heap observer at the end (execute brief: dagster no more than 58,324,039 B)</td>
<td>bytes</td>
<td>yes (one figure)</td>
<td>run</td>
<td>execute</td>
</tr>
<tr>
<td>P26</td>
<td>memory</td>
<td>Page faults, minor and major</td>
<td>GNU time <code>%R %F</code>, <code>ru_minflt</code>/<code>ru_majflt</code> (neither recorded: <code>time -f &quot;%e
%U %S %M&quot;</code>; <code>price.py</code> keeps utime, stime, maxrss)</td>
<td>faults</td>
<td>no</td>
<td>run</td>
<td>benchmarks (M3)</td>
</tr>
<tr>
<td>P27</td>
<td>system</td>
<td>Context switches, voluntary and involuntary</td>
<td>GNU time <code>%w %c</code>; <code>perf stat context-switches</code> (software event, supported here)</td>
<td>count</td>
<td>no</td>
<td>run</td>
<td>benchmarks (M3)</td>
</tr>
<tr>
<td>P28</td>
<td>system</td>
<td>CPU migrations</td>
<td><code>perf stat cpu-migrations</code> (supported here)</td>
<td>count</td>
<td>no</td>
<td>run</td>
<td>benchmarks (M3)</td>
</tr>
<tr>
<td>P29</td>
<td>I/O</td>
<td>System calls by kind, and by calling crate</td>
<td><code>strace -f -c -e trace=%stat,statx,newfstatat,fstat</code> over <code>tm</code> (corpus brief:49; row 51);
<code>strace -k</code> <strong>not supported by this host's strace</strong></td>
<td>calls</td>
<td>stat family, whole run</td>
<td>crate</td>
<td>corpus (gate line); benchmarks (M3 I/O shim)</td>
</tr>
<tr>
<td>P30</td>
<td>I/O</td>
<td>File bytes read and written, by crate</td>
<td>none (<code>/proc/&lt;pid&gt;/io</code> readable here; not recorded)</td>
<td>bytes</td>
<td>no</td>
<td>crate</td>
<td>benchmarks (M3)</td>
</tr>
<tr>
<td>P31</td>
<td>I/O</td>
<td>Kept-store size on disk</td>
<td><code>gate-window.py</code> cell <code>store</code>; Asymptote <code>store-bytes</code>,
<code>store-files</code></td>
<td>bytes, files</td>
<td>yes</td>
<td>run</td>
<td>cache</td>
</tr>
<tr>
<td>P32</td>
<td>counters</td>
<td>Live counts and conditional diagnostics in §8.1</td>
<td>Session report</td>
<td>counts</td>
<td>139 live shape</td>
<td>run</td>
<td>lint</td>
</tr>
<tr>
<td>P33</td>
<td>counters</td>
<td>Node runs and nodes made</td>
<td>tracing <code>target &quot;ryo::node_counters&quot;</code>, event <code>run</code>, <code>runs</code>,
<code>nodes</code> (<code>entry.rs:405</code>); read in process by the harness</td>
<td>counts</td>
<td>yes in <code>tm</code> and the harness; <strong>absent from the build-139 <code>vec</code> image</strong>
(<code>grep -c node_counters vec</code> = 0, <code>tm</code> = 1)</td>
<td>run</td>
<td>sdk, lint (execute counts)</td>
</tr>
<tr>
<td>P34</td>
<td>counters</td>
<td>Rows in and out per point (per operator run, per stage, per fill)</td>
<td>was the ledger's <code>operator</code> rows; now the counts adapter at the crates' points (<code>leave(start,
rows_in, rows_out)</code>), and the provider bench's elements</td>
<td>rows, cells</td>
<td>no (the ledger is dormant)</td>
<td>crate</td>
<td>each crate's points (M1); languages</td>
</tr>
<tr>
<td>P35</td>
<td>counters</td>
<td>Outcome rates per method (ok/refused; found/missing in the kept store; the screen's answers; unreadable files)</td>
<td>partial (a point per answer where it matters: M1): <code>UNANSWERED</code> reasons, screen counters in
<code>CHECK_SESSION</code>; no kept-store hit rate</td>
<td>count, ratio</td>
<td>partial</td>
<td>crate</td>
<td>The emitting product’s declared outcome owner (M1)</td>
</tr>
<tr>
<td>P36</td>
<td>growth</td>
<td>ns per element at N and 4N, growth percent</td>
<td>provider benches (go registered at the tip; python <code>fillers</code> unregistered, no lock: benchmarks G11)</td>
<td>ns, %</td>
<td>go only</td>
<td>crate</td>
<td>each crate (M4)</td>
</tr>
<tr>
<td>P37</td>
<td>micro</td>
<td>Micro-bench per metered method</td>
<td>divan: harness <code>engine evidence execution linter</code>; core <code>corpus scheduler</code> (scheduler does not
build at the tip); empty mains in <code>query_language</code>, <code>sdk</code>; main's operators <code>kernels
graphs</code>, <code>facts</code>, <code>lint_store</code> gone at the tip</td>
<td>ns</td>
<td>partial</td>
<td>crate</td>
<td>each crate (M4)</td>
</tr>
<tr>
<td>P38</td>
<td>micro</td>
<td>Per-rule compile and case times</td>
<td><code>bench-verify/&lt;lang&gt;/&lt;linter&gt;</code> (Asymptote <code>compile-ms</code> 1,742,
<code>max-case-ms</code> 1,745, <code>total-ms</code> 1,744 entries)</td>
<td>ms</td>
<td>yes</td>
<td>run</td>
<td>benchmarks</td>
</tr>
<tr>
<td>P39</td>
<td>build</td>
<td>Binary size per crate in each image</td>
<td>none (<code>cargo-bloat</code> not installed); <code>nm -S --size-sort -C</code> grouped by crate path</td>
<td>bytes</td>
<td>no</td>
<td>crate</td>
<td>benchmarks (M5)</td>
</tr>
<tr>
<td>P40</td>
<td>build</td>
<td>Compile time per crate</td>
<td>none (<code>compile-ms</code> above is RyoQL compile, not cargo)</td>
<td>s</td>
<td>no</td>
<td>crate</td>
<td>benchmarks (M5)</td>
</tr>
</table>

**39 measures** (P10 removed by O2; ids are stable). Not listed, on purpose: parity and the three scores (correctness,
not performance; held by the gate's
identity step); output bytes (a correctness check in `window-warm.py`).

### 8.3 Coverage matrix: measure x crate

D means a drafted verification obligation from that folder's N row. It includes a runner or tool obligation where
the folder owns collection; use the emitting crate to attribute a point. n means inapplicable. N1–N9 map directly
to P1–P9, N10–N39 to P11–P40. L9 expands to each provider. The checker must map inst to instrumentation, proj to
ryo_cross_file, sdk to ryo, bm to benchmark, benchmark_contracts, profile_tools and ryo_replay, and prof to ryo_profile and ryo_profiler. Require every column once and
every active P row before checking data. Reject unknown columns, missing libraries and wrong row widths.

The `inst` column follows the independent utility when Ryo exercises it. P6 on a recording-enabled workload requires a positive native stack sample in `instrumentation::recording`. Ryo’s plain zero-file P12 uses the actual linked executable: reconcile the positive whole-program Ir to its complete exclusive costs, require zero instrumentation Ir and retain a same-revision metered twin with positive cost in the recorder. Record matching zero-file arguments and write its `artifact`, `target`, `revision` and `workload` into the P12 row’s `recording_control` object. All other positive startup gates and the integrated performance budgets still apply. The separate archive, API and exact bare/Off instruction-parity gates exercise the utility in isolation.

A focused aarch64 check ran 10,000 verified `table.row_lookup.build` operations on the frozen Django input (SHA-256 `100f5384bbb8149ed27939e8ce8e23b1866792d8cd341d3bc11a3e55809a204f`) from [table PR #75](https://github.com/idiomatic-sh/idiomatic/pull/75). An independent gperftools 2.16-1 on-CPU timer captured 382 native stack samples; source-attributed frames include span close and snapshot in `tools/instrumentation/src/recording.rs` at lines 178 and 141 of the measured candidate. The raw profile SHA-256 was `a03302e9cd6a94e29676a38afecf66fab40e46b4ec426e2c458f476f776e4659`. A machine with access to Linux perf must also produce the integrated P6 collector receipt. The focused check can be repeated on a release benchmark with debug information:

```sh
capture_dir=$(mktemp -d)
CPUPROFILE="$capture_dir/table-recording.prof" CPUPROFILE_FREQUENCY=1000 LD_PRELOAD="$LIBPROFILER" \
  "$TABLE_BENCH" --case table.row_lookup.build --samples 10000 > "$capture_dir/table-recording.tsv"
google-pprof --text --lines --cum "$TABLE_BENCH" "$capture_dir/table-recording.prof"
```

| Id | tab |tree|sym|rel|ops|rql|plan|prog|scr|exe|proj|lang|store|cache|corp|sched|L9|lint|val|sdk|cli|bm|prof|inst|
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| P1 |D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|
| P2 |D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|
| P3 |n|n|n|n|n|n|D|n|n|D|D|n|n|n|n|n|n|D|n|D|n|D|D|n|
| P4 |n|n|n|n|n|n|n|n|n|n|n|n|n|n|n|n|n|n|n|D|D|D|n|n|
| P5 |n|n|n|n|n|n|n|n|n|n|n|n|n|D|n|n|n|D|n|D|n|D|n|n|
| P6 |D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|
| P7 |D|D|n|n|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|n|D|n|n|
| P8 |D|D|n|n|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|n|D|n|n|
| P9 |D|D|n|n|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|n|D|n|n|
| P11 |n|n|n|n|n|n|n|n|n|n|n|n|n|n|n|D|n|n|n|n|n|n|n|n|
| P12 |D|D|D|D|D|D|D|D|D|D|n|D|D|n|n|D|D|D|n|D|D|D|n|D|
| P13 |D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|
| P14 |D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|
| P15 |D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|
| P16 |D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|
| P17 |D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|
| P18 |D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|
| P19 |D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|
| P20 |D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|
| P21 |D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|
| P22 |D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|
| P23 |D|D|D|n|D|n|n|n|D|D|D|D|D|D|D|D|D|D|n|n|n|n|n|n|
| P24 |D|D|n|n|D|n|n|n|D|D|D|D|D|n|n|n|D|D|n|n|n|n|n|n|
| P25 |n|n|n|n|n|n|n|n|n|D|n|n|n|n|n|n|n|n|n|n|n|n|n|n|
| P26 |D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|
| P27 |D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|
| P28 |D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|
| P29 |D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|
| P30 |D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|
| P31 |n|n|n|n|n|n|n|n|n|n|n|n|n|D|n|n|n|n|n|n|n|D|n|n|
| P32 |n|n|n|n|D|n|n|n|D|D|D|n|n|n|n|D|n|D|n|D|n|D|n|n|
| P33 |n|n|n|n|n|n|n|n|n|D|n|n|n|n|n|n|n|D|n|D|n|D|n|n|
| P34 |D|n|n|n|D|D|D|D|D|D|D|D|D|n|D|D|D|D|D|D|n|n|n|n|
| P35 |n|n|n|n|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|n|n|n|n|n|
| P36 |D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|
| P37 |D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|
| P38 |n|n|n|n|n|D|D|D|n|n|n|n|n|n|n|n|n|n|n|n|n|D|n|n|
| P39 |D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|
| P40 |D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|D|

The matrix has 693 D cells across the 24 contract folders. Split provider cells retain their own applicability.

Programs reports rules at load, screen rules screened and remaining, and SDK requests/reports. Where outcome rates
derive from rows or caller refusals, check that evidence at its emitter. Tree and benchmark have no outcome point.
P23 includes intern_allocations_independent_of_n and screen_allocations_independent_of_n, P24
tree_reads_cross_no_owned_cell.
See the owning tests.tsv. Five G1 projects include candidate SDK replay on root, compared against 139 replay.
Replay judges cpu1, wall1, wall10, heap1, heap10 and startup_wall. Ordinary wall1 and startup RSS are information.
The independent product check holds both matched 139 Ir and the 35,393,101,848 Ir ceiling (7.3%, upgrades §0.3). Apply
same-window NF and crate-specific
targets. G1 judges total and qualifying mapped groups (at least 1% of reference, exclusions in gate-nocopy §8.1).
G3 judges each workload total. The landing requires three matched trace passes per arm.

### 8.4 The mechanisms that close the gaps (each built once, every crate gets it)

<table>
<tr><th>#</th><th>Mechanism</th><th>Closes</th><th>Cost when off</th><th>Owner crate</th><th>Built from</th></tr>
<tr>
<td>M1</td>
<td>The injected instruments (<code>tools/instrumentation</code>): a measured service receives the kit through <code>new</code>
and retains it for the service lifetime. Ordinary calls supply domain inputs. Each component owns its points
and calls <code>enter</code>/<code>leave</code> at its typed points; the edges compose
<code>instrumentation::Off</code> (product, gate, every default build) or the real tools of ryo_profile (metered
images, tools/profiler, an SDK user's <code>Linter::instrumented</code>); edge prints the METER rows from lines()</td>
<td>P7, P8, P9, P34, P35, and P11's per-worker part (points in the scheduler's job sets), P12's in-process part; at a
point also P6 (samples markers), P13 (Callgrind collection), P17 (hardware); P15/P16 are external Cachegrind
simulations. The dedicated adapters supply P19 (heap snapshots), P21/P22 (allocations)</td>
<td>zero: the zero-sized Off returns Unmeasured or unit inline; G1 bounds measured instructions and G5 checks
symbols</td>
<td>instrumentation (contract, Off and opt-in recorder); ryo_profile (outbound/profile: every real tool,
<code>InstrumentsRunCountersAdapter</code> included); each crate (its points)</td>
<td>the dormant ledger's 46 enter/leave call sites (the first points) and its columns; M18's <code>cpu-time</code> clock
(a ryo_profile adapter)</td>
</tr>
<tr>
<td>M2</td>
<td>Crate attribution of every observer: <code>benchmark-collector profile &lt;target&gt; --by-crate</code>; source file
of each instruction, sample, heap site, allocator call and I/O call to its package (<code>cargo metadata</code> manifest
dirs; <code>crate-map-from-moves.tsv</code> for build 139); one <code>by-crate.json</code></td>
<td>P6, P12, P14, P15, P16, P20, P21, P22, P29, P30 per crate</td>
<td>zero: out of process</td>
<td>benchmarks (<code>tools/profile_tools</code>, <code>attribute/service.rs</code>; collector application
<code>profile_by_crate</code>)</td>
<td><code>price-root-split.py</code> <code>PRICE_BY_CRATE</code> (Callgrind by file and line, today),
<code>price-callgraph.py</code> (edges), <code>price-malloc-calls.py</code> (allocator entry points),
<code>price-heap.c</code> (stacks); the scripts' logic moves into the collector so Ryo, Tastemaker and Asymptote all get
it (<code>benchmark-collector profile</code> is already their shared command)</td>
</tr>
<tr>
<td>M3</td>
<td>Seal the system-allocator worker for external heap measurements. Collect native process and live-thread evidence
from the measured worker itself. Four observers added to <code>profile_tools::Observer</code> (one enum,
<code>lib.rs:39-47</code>): <code>CacheSim</code> (Cachegrind with <code>--cache-sim=yes --branch-sim=yes</code>),
<code>Counters</code> (<code>perf stat</code> software events always; hardware events where supported, recorded
<code>unsupported</code> otherwise), <code>Io</code> (an LD_PRELOAD shim beside <code>heap.so</code> over libc's
open/read/write/stat family, recording count, bytes and the native return stack, as <code>price-heap.c</code> does for
malloc), <code>OffCpu</code> (<code>perf sched</code> where tracepoints are permitted); and the launcher of
<code>Native</code> reads <code>/proc/&lt;pid&gt;/{io,status}</code> at exit (direct child, waitid with WNOWAIT before
reap); sample task/*/stat by TID while workers live and GNU time gains <code>%F %R %w %c</code></td>
<td>P15, P16, P17, P26, P27, P28, P29, P30, P11 (per-thread CPU), P7 where permitted</td>
<td>zero: out of process</td>
<td>benchmarks (<code>tools/profile_tools</code>)</td>
<td><code>Observer::{Native, Samples, Heap, Instructions}</code> and <code>price-heap.c</code>'s hook pattern</td>
</tr>
<tr>
<td>M4</td>
<td>Use paired per-size reference comparisons with identical operations and workers at N and 4N. Collect build-only
quantities with benchmark-collector build-profile --out DIR and join run/build evidence by library and measure. Every
crate's benches as a profile target: <code>[[bench]]</code> divan targets per crate, one bench per public use case or
service method, through the actual public entry, target and features in the owning brief (§9.4), with Off on measured
services, each at N and 4N printing <code>ns-per-element</code>, <code>ns-per-element-4n</code>,
<code>growth-percent</code>; <code>benchmark-collector bench crate:&lt;lib&gt;</code> and <code>profile
crate:&lt;lib&gt;</code> (builds with <code>cargo bench --no-run</code>, runs the binary under any observer); one
Asymptote operation template <code>performance/{crate}</code></td>
<td>P1, P2, P18, P19, P26, P27, P28 per crate; P13-P16, P20-P22 for crates no gate workload runs; P36, P37</td>
<td>zero: separate binaries</td>
<td>each crate writes its bench file (inputs are crate-specific); the runner, template, lock family and observers are
benchmarks'</td>
<td>the fillers bench's three measures (benchmarks G11), the corpus/scheduler/harness divan benches</td>
</tr>
<tr>
<td>M5</td>
<td>Build profile: <code>benchmark-collector build-profile</code>: <code>cargo build --release --timings</code>
(per-unit durations from the report's unit data), and <code>nm -S --size-sort -C</code> of each image grouped by crate
path prefix</td>
<td>P39, P40</td>
<td>zero: build-time only</td>
<td>benchmarks</td>
<td>none today</td>
</tr>
<tr>
<td>M6</td>
<td>Allocation tests start and retain one testing dhat profiler before HeapStats reads.</td>
<td>P23, P24</td>
<td>Test only</td>
<td>Owning tests.tsv</td>
<td>Independent N/4N and zero-owned-read tests</td>
</tr>
</table>

Owner rules held: no mechanism adds a feature or a clock to an engine crate (the instruments are injected; M18's keys
keep build
139's names and meaning, read in the measuring images, section 8.1; M46 is dropped, O2); a point has at least two
dotted components. Only a language library uses its language-specific prefix;
engine points use their own crate prefix. No point names a rule; every public item is a newtype or an enum (no
`Option`, no bare primitive; `&'static str` sits inside
`PointName`).

## 9. Dependency injection and measurement

### 9.1 How a crate reports

<table>
<tr><th>Channel</th><th>What it measures</th><th>What the crate writes</th><th>Zero when off because</th></tr>
<tr>
<td>A. The instruments at the crate's points</td>
<td>per point: calls, thread CPU, wall, self CPU, off-CPU, latency histogram (clock); allocations and bytes
(allocations); rows in and out (counts); spans (trace); Callgrind collection, perf markers, heap snapshots, hardware
counters (the other four)</td>
<td>the root-selected kit in the measured service constructor, one <code>&lt;Crate&gt;Point</code> enum;
<code>enter</code>/<code>leave</code> at each point</td>
<td>the product and gate compose <code>Off</code>: zero-sized service, inline enter returns Unmeasured,
inline leave/outcome return unit</td>
</tr>
<tr>
<td>B. Out of process, by crate</td>
<td>instructions, call counts, samples, simulated cache and branch misses, heap sites, peak contribution, allocator
calls and bytes, I/O calls and bytes</td>
<td>nothing</td>
<td>an observer wraps the process; a normal run has none</td>
</tr>
<tr>
<td>C. Crate bench</td>
<td>Real-input component replays, N/4N growth and process observers</td>
<td>Owning crate's production operation, replay fixture and Cargo target</td>
<td>Separate binary</td>
</tr>
<tr>
<td>D. Session</td>
<td>Counts, separate diagnostic clocks and conditional report records</td>
<td>§8.1</td>
<td>Off clock placeholders</td>
</tr>
</table>

### 9.2 Where the numbers come out

- One run-counters kit per live session. Charge versions on early continue. Decode covers actual decode work.
  Register contributes to project only on the terminal charged outcome. Each entered point leaves and emits METER.
  Commit fill read_parse at check_session.rs:1278 only. The refusal at :1228 bypasses that posting.
  Stage evaluation subwindows until :1611. Discard them at the layout return at :1420.
  Commit delivery worker deltas at session/entry.rs:755 and assembly at :818. Discard staged deltas on earlier exits.
  Charge scheduler.off_owner_job and off-caller decode_chunk only off the callback’s own caller.
  Signed admission subtracts six phases from worker_cpu in CHECK_SESSION clocks.
  CHECK_SESSION live keeps zero clock placeholders.
  Replace bound_proofs with cumulative proof CPU at each completed nonempty epoch.
- Exercise both sdk.linter.new and sdk.linter.lint, validate success and UnknownKind, both tree Locate points and each
  provider walk/project prefix. Each sampled child owns its shared PerfControl and control FIFO.
- Group METER by point, emitting library and tool. Map the static library prefix through the crate map (sdk to ryo);
  language.* belongs only to the shared contract.
- Join workers, flush the session report and METER rows, then finish the instance-owned trace before process exit.
  Check the finalized trace even if clones survive. Sample thread CPU by TID while each worker lives and retain its
  matched starting sample and final live sample before teardown for each worker TID.
  Read process I/O after exit before reap. Each dhat tool runs in an isolated allocator process
  with one active testing profiler; exact point allocation deltas require one worker. Otherwise label them process-wide.
- Each METER record is tab-separated: METER, point, emitting library, tool, then key=value fields. Validate against
  the fixture's exercised point set and declared outcomes, not the set that happened to print. For every expected
  tuple require exactly one aggregate row and finite numeric values in the units of outbound/profile/spec.md §5.2.
  Positive calls and balanced enter/leave counts must match the fixture. Check clock calls, cpu_ns, self_cpu_ns,
  wall_ns, off_cpu_ns, p50_ns, p90_ns, p99_ns and max_ns; ordered quantiles bounded by max. Check counts calls,
  rows_in, rows_out and each expected outcome.<name>. Hardware records carry raw cycles, instructions, cache_misses
  and branch_misses or the documented refusal. Derive IPC only for supported nonzero cycles.
- Diagnostic twins use exactly clock, counts, hardware, trace and run_counters. Validate meter.txt with the benchmark
  meter verifier, plus the complete expected tuple checks above. Check matching paired B/E Chrome events by thread
  after finish. Check run_counters calls/cpu_ns against §8.1. Run separate profiler captures for allocations
  (calls/allocs/alloc_bytes), heap (calls/live_bytes/live_blocks/peak_bytes/peak_growth_bytes), instructions and
  samples. Verify positive collected Ir only within outermost Callgrind regions and perf enable/disable transitions
  with matching raw samples. Require evidence of the actual unsupported host/control condition for permitted markers.
- Collect image:vec, image:vec_ts, image:vec_rust, image:tm, image:ryo or the three image:*_metered twins with their
  named workload, or crate:LIB, passing --by-crate, --observers and --out DIR as in benchmarks/brief.md.
  Preserve raw observer output, exact target/workload/revision, arm, workers and the library mapping beside
  by-crate.json. Key by full kind then library. Each record has value and unit. Component measures also carry
  components indexed by the dimensions below. Require all named dimensions and reconcile totals to the raw capture.

<table>
<tr><th>Kind</th><th>Required evidence and units</th></tr>
<tr><td>P6-samples</td><td>Positive on-CPU sample count per exercised library, with attributable stacks.</td></tr>
<tr>
<td>P11-utilisation</td>
<td>Per live worker TID: busy CPU seconds / elapsed wall seconds; aggregate over actual worker capacity.</td>
</tr>
<tr>
<td>P12-startup-ir, P13-instructions</td>
<td>Exclusive attributed Ir on zero-file and ordinary workloads respectively.</td>
</tr>
<tr><td>P14-inclusive</td><td>Per interface method inclusive Ir and incoming calls; use caller/callee edges.</td></tr>
<tr><td>P15-cache-misses</td><td>Cachegrind simulated I1, D1 and LL misses per library.</td></tr>
<tr><td>P16-branch-misses</td><td>Cachegrind simulated conditional and indirect branch misses.</td></tr>
<tr>
<td>P17-hardware</td>
<td>Supported raw PMU cycles, instructions, cache_misses, branch_misses; record refusal otherwise.</td>
</tr>
<tr><td>P26-faults</td><td>Minor and major fault counts, reconciled to child usage.</td></tr>
<tr><td>P27-switches</td><td>Voluntary and involuntary switch counts from child usage.</td></tr>
<tr><td>P28-migrations</td><td>CPU migrations, count, software event.</td></tr>
<tr>
<td>P29-syscalls</td>
<td>Counts by syscall kind and calling crate. Validate zero-I/O crates against observed attribution.</td>
</tr>
<tr><td>P30-io-bytes</td><td>Read and written bytes separately by crate, reconciled to process I/O.</td></tr>
</table>

The by-crate unit strings for P1/P2 are s and CPU-s. For P6/P11/P12/P13/P14 use samples, ratio, Ir, Ir, Ir.
For P15/P16/P17 use misses, mispredicts, cycles. P18/P19/P20 use MiB, bytes, bytes. P21/P22 use calls, bytes.
P26/P27/P28/P29/P30 use faults, count, count, calls, bytes. P39/P40 use bytes, s. Components preserve their
native units. P14 components are keyed by qualified method, each with calls and inclusive_ir from trace edges.
P29 components map syscall kind to nonnegative external call count. Their sum equals value. P11 components retain
per-TID busy_cpu_s and elapsed_wall_s and actual_workers. Divide total busy CPU by measured wall times actual workers.
P15 uses I1/D1/LL, P16 conditional/indirect, P26 minor/major, P27 voluntary/involuntary and P30 read/written.
Keep the worker sample series, frame map and observer file for recomputing each result.

Require matching full keys and units, not any P-number prefix. Reject missing capture, point, library, missing
component, wrong workload, nonnumeric or unearned zero, and unsupported on a supported capture. Plant each failure.
Keep verified true zero counts for no-I/O crates. Require raw allocation, heap, trace and counter evidence separately.

- The package bench reports three values for each named subject: ns per element at N, ns per element at 4N,
  and the percentage change between them. A complete report proves both sizes ran. It cannot decide whether
  either size is slower than a reference.
- The existing Ryo `joined-build` Asymptote check consumes the bench process exit status. The BMF locks for
  language-linter workloads apply to those workloads only. Table and symbols have no approved numerical BMF
  entries. When their packages join, the same check runs an immutable reference and candidate on one allowed
  CPU in two seven-pair blocks. Record both source identities and the raw measurements. The table and symbols
  build notes give the commands. A confirmed reference regression, a missed candidate target, or an inconclusive
  target blocks performance acceptance. The owner authorized an initial record only for a target the evidence meets.
- For these two packages, size comparisons preserve the frozen native resident input count at each size. Each
  source runs its registered workload in one process per pair, alternating N and 4N for 31 groups of serial
  native samples. The reported value is the median group mean. The native worker verifies the same caller-frame
  position for both sizes and both source binaries. Runs retain ordinary setup costs inside the native timed
  operation, including cold writes. Record the complete schedules and native output with the comparison.
- Table and symbols allow **up to 2% more candidate time per element at 4N than at N**, separately for each
  named operation. Compare the original median durations for each pair, in common units: `25 × elapsed_4N ≤ 102 × elapsed_N`
  is equivalent to `cost_per_element_4N ≤ 1.02 × cost_per_element_N`. The printed growth percentage is for reporting.
  The operation qualifies when all fourteen pairs meet the bound. If all fourteen exceed it, the operation misses. A mixture is
  inconclusive. Both a miss and an inconclusive result block package qualification. This comparison covers the
  two measured sizes. The frozen-reference checks at each size and on growth with a slower 4N keep their own
  thresholds. Other packages retain their existing absolute scaling rules.
- The [release budgets](BUILD.md#2-success-criteria) apply to assembled engine workloads at .27.
  A package timing cannot satisfy an engine CPU, peak-memory or allocation limit.

### 9.3 Enforcement

| Layer | What | New or changed |
|---|---|---|
| Compiler and B2 | Generic or environment Instruments bounds; private edge points remain private. | Owning listing |
| Source | service-takes-instruments, composed-at-edge, measure-is-pure, no-local-timing | tm-entries.md §5.13 |
| Replay structure | Covered source has the matching bench file, the file contains a `ReplayCase` implementation, and every implementing type in it ends in `Replay`. | tm-entries.md §5.13 |
| Replay execution | Compile registered cases. Perturb an expected result and remove an exercised point in separate negative controls. Each must fail its own check. | Package and metered corpus CI |
| Fixtures | test-only-features | tm-entries.md fixture-feature entry |
| Release | Full symbols, positive controls and fresh install | gate-nocopy G4/G5/G6 |

### 9.4 The PROFILE item every brief carries

Use the crate brief §5 check IDs in PROFILE's DONE WHEN. Each ID supplies the actual working tree, manifest,
entry, feature set, comparison arms, command and Passes when cell. Keep TAKES INSTRUMENTS, POINTS, NOT MEASURED
AT A POINT, SWAPPABLE PARTS, OWNS, BENCH and per-step LANDING GATE. Verify every per-step point with Off on
fastapi and dagster within +0.2% Ir. The 46 dormant ledger sites (23 enters, 23 leaves) seed the points.
M46 defines retained columns and dropped semantics. No points inside element loops.

Run the same named public operation, workers and fixed N/4N workload in the pinned and candidate implementations
(benchmarks/brief.md §5). Record tN/N, t4N/(4N) and percentage change between them; compare all three per arm.
Use table's Shape, WordMap, ColumnIndex and InlineKey public values; symbols' intern/find/freeze/seeded; relations'
Default catalog and CLI's binary. Store owns tables/* and store_factory/worker. Provider packages use their own
manifest and provider target (languages/brief.md I checks). Validate uses local benchmark inputs.
Outbound/profile I6 isolates both allocator tools. Set REFERENCE_MANIFEST and CANDIDATE_MANIFEST to the two manifests.
 Run these examples from the rebuilt crates/ryo workspace:

```bash
set -eu
cargo bench -p idiomatic-sh-ryo-validate --bench performance -- --sample-count 3
for manifest in "$REFERENCE_MANIFEST" "$CANDIDATE_MANIFEST"; do
  for lang in python typescript rust go html css markdown json toml; do
    cargo bench --manifest-path "$manifest" -p "idiomatic-sh-ryo-$lang" --bench provider -- --sample-count 3
  done
done
cargo bench -p idiomatic-sh-ryo-profile --bench performance
for tool in allocations heap; do cargo bench -p idiomatic-sh-ryo-profile --bench allocator -- "$tool"; done
```

Expect each target to exit zero and its brief's growth measures and limits at both sizes. From the integration root
with the built collector on PATH, set lib, IMAGE/WORKLOAD and ZERO_IMAGE/ZERO_WORKLOAD to the owning brief's
library, exercising image/workload and zero-file image/workload. P39/P40 come only from the identified build image,
P12 only from the applicable zero-file capture, P6 from a positive exercising capture. Use each crate's own bench
for crate measures. Bench-only libraries, including profile and the benchmark tools, use their exercising bench
for P6 and skip plain zero-file P12. Verify each requested library, including later arguments. A different workload
cannot supply a missing row. Forward the original meter.txt, trace and raw artifacts on designated metered captures.

```bash
set -eu
C=/workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts
CAP=$(mktemp -d)
benchmark-collector build-profile --out "$CAP/build"
benchmark-collector profile "crate:$lib" --by-crate --observers all --out "$CAP/bench"
benchmark-collector profile "$IMAGE" "$WORKLOAD" --by-crate --observers all --out "$CAP/work"
benchmark-collector profile "$ZERO_IMAGE" "$ZERO_WORKLOAD" --by-crate --observers all --out "$CAP/zero"
python3 "$C/benchmarks/verify.py" matrix-set "$CAP/build" "$CAP/bench" "$CAP/work" "$CAP/zero" "$lib"
```

Expect P39-binary-bytes and P40-compile-s only in build output, applicable execution measures in run output,
and empty verifier output with exit zero after joining. The verifier upgrade in §9.2 is required before acceptance.
For the diagnostic image also run the collector and five-tool verification:

```bash
benchmark-collector profile image:vec_metered fastapi --by-crate --observers native --out /tmp/vec-metered
python3 "$C/benchmarks/verify.py" meter /tmp/vec-metered
```

Expect raw meter.txt, finalized trace, exact five-tool rows and exit zero. Run the existing lint, SDK and CLI
price checks with the files-mode trace prerequisites in gate-nocopy §8.1. From the evidence build directory with
TAG bound to the prepared three-pass paired trace tag:

```bash
set -eu
for project in fastapi dagster hono ripgrep root; do
  MECH_PROJECT="$project" PRICE_BY_CRATE=1 python3 one-engine/scripts/price-root-split.py "$TAG"
done
```

Require G1 total and qualifying shares for every workload; propagate any breach. Run G3 on each workload total.

## 10. Decisions

<table>
<tr><th>#</th><th>Decision</th><th>Outcome</th><th>State</th><th>Why</th></tr>
<tr>
<td>O1</td>
<td>Profiling as its own crate</td>
<td><code>instrumentation</code> outside the product graph; measured services use it, languages through the language
re-export</td>
<td>Made</td>
<td>table uses measure for the index build. Symbols' per-token work stays under the caller's point.</td>
</tr>
<tr>
<td>O2</td>
<td>build 139's step ledger (M46)</td>
<td>dropped, not moved: its per-operator and per-stage CPU, runs, rows in and rows out come from the instruments at the
crates' points</td>
<td>Made</td>
<td>dormant at build 139 (owner: &quot;what is ledger why would you need that&quot;; &quot;who calls it&quot;)</td>
</tr>
<tr>
<td>O3</td>
<td>Allocation counts</td>
<td>allocation counts come from <code>dhat</code> (build 139's), never a hand-written allocator:
<code>unsafe_code</code> is forbid</td>
<td>Made</td>
<td>the code's way (2a207464c:crates/ryo/Cargo.toml:80-81; core/src/outbound/scheduler/fixtures/fake.rs:53-55)</td>
</tr>
<tr>
<td>O4</td>
<td>The command line's bench</td>
<td>restored as the cli's <code>performance</code> bench, run by the Asymptote template</td>
<td>Made</td>
<td>every crate has a bench</td>
</tr>
<tr>
<td>O5</td>
<td>Hardware counters (P17)</td>
<td>recorded <code>unsupported</code> on this host; Cachegrind's simulated misses (P15, P16) stand in; P17 runs only
where a PMU host exists</td>
<td>Made</td>
<td>this host's PMU is unsupported; no paid CI</td>
</tr>
<tr>
<td>O6</td>
<td>A metered image family</td>
<td><code>*_metered</code> images for the in-process measures, never used for a bar cell; bar images stay
<code>Off</code></td>
<td>Made</td>
<td>the gate measures the product as shipped</td>
</tr>
<tr>
<td>O7</td>
<td>In-process measures on domain concepts crossed per request (ryoql, plan, programs, operators' prepare and run)</td>
<td>yes, through their points; tree and symbols carry no point inside their per-element and per-token calls</td>
<td>Made</td>
<td>measured where it is not per element</td>
</tr>
<tr>
<td>O9</td>
<td>The product's instruments</td>
<td><code>Off</code> in the product and every gate image, run counters included</td>
<td>Settled</td>
<td>owner: &quot;we noop them when we dont want to measure&quot;</td>
</tr>
<tr>
<td>O10</td>
<td>Who turns the tools on</td>
<td>the caller: every real tool in <code>idiomatic-sh-ryo-profile</code> (<code>ryo_profile</code>,
<code>crates/ryo/crates/outbound/idiomatic-sh-ryo-profile</code>); the SDK never depends on it</td>
<td>Settled</td>
<td>owner: &quot;they can turn it on if they want sure but the default must not be that&quot;</td>
</tr>
<tr>
<td>O11</td>
<td>Turning a measurement on</td>
<td>a different adapter passed in, never a flag; the <code>ryo</code> binary has no <code>--timings</code>; build 139's
views map to adapters (<code>tree</code> to <code>--tool clock</code>, <code>chrome</code> to <code>--tool trace</code>,
<code>phases</code> to <code>--tool run_counters</code>)</td>
<td>Settled</td>
<td>owner: &quot;i dont want flags. i want different adapters&quot;</td>
</tr>
</table>

## 11. Open items and not checked

- Each crate's points, swappable parts and constructors: locked per crate in each crate's spec.md section 9 by read-only
  researchers, applied by the per-crate pass; `profiling.py static` reports any crate not yet applied.
- The cost of each real tool at a point was not measured (no timed runs); a thread CPU read is a system call on Linux,
  so a
  per-step point costs more than a per-file one. It changes only the metered images.
- G1 bounds workload instructions and G5 checks plain-image symbols. Exact Off instruction equality is measured
  by the standalone package’s `tools/instrumentation/checks/off.py`.
- Whether the build-139 images carry line tables good enough for P6/P20-P22 attribution: Callgrind's `fl=` lines work
  today (P13); perf and heaptrack symbolization through the same tables was not tried.
- `ryo::node_counters` is absent from the build-139 `vec` image (present in `tm`); the harness reads it in process, so
  no
  gate cell depends on the image carrying it. Not traced why the image lacks it.
- P11 uses scheduler.off_owner_job for callback CPU off each batch caller and scheduler.job for every callback.
  The collector samples thread CPU while workers live and reads process I/O before reap (§9.2).

## QA checklist

- [ ] Which caller needs each public operation? [Interface ownership](https://github.com/idiomatic-sh/idiomatic/blob/d01f8c7c4d054a54d8605b5a4e1e273a997a52ae/.agents/skills/interface-ownership/SKILL.md)
- [ ] Does the service get its dependencies when it’s built? [Dependency injection](PATTERN.md#67-injection)
- [ ] Can the caller tell a valid empty result from missing input? [Required inputs](https://github.com/idiomatic-sh/idiomatic/blob/d01f8c7c4d054a54d8605b5a4e1e273a997a52ae/.agents/skills/interface-ownership/SKILL.md)
- [ ] Do the files match the layout in the spec? [Tastemaker placements](tm-entries.md#55-package-placements)
- [ ] Can I replay a real fixture with just this package? [Replay contract](profiling.md#replaycase-and-the-shared-runner)
- [ ] Did the performance checks meet their budgets? [Performance targets](BUILD.md#2-success-criteria)
- [ ] Did this package and its callers pass their checks? [Package checks](BUILD.md#22-landing-a-crate-pr) · [Asymptote](https://github.com/idiomatic-sh/idiomatic/blob/f865102d12333b5dae9835bf41ad51942f064624/.agents/skills/asymptote/SKILL.md)
- [ ] What test would catch the last accepted review finding? [Review evidence](QA-DOCS.md#current-review-evidence)

[How to record this review](REVIEW-CHECKLIST.md#accepted-feedback-review).
