# outbound/profile

A new crate: every line of api.txt is new. Package `idiomatic-sh-ryo-profile`, library `ryo_profile`, folder
`crates/ryo/crates/outbound/idiomatic-sh-ryo-profile`, published. These pages also describe the profiler package
`idiomatic-sh-ryo-profiler` (`tools/profiler`), whose two binaries pass this crate's adapters to the command line.

Owner, on the run-counters clock (profiling.md O9, O10): "we noop them when we dont want to measure ... we're just not
paying the price to run the tooling"; "they can turn it on if they want sure but the default must not be that". On the
layout: "the "feature flags" should be different adapters passed in"; "yes you've amde it too comoplex simplify it". On
the binary: "5. agreed shouldbnt be part of ryo" (D5). On measuring: "6. we want maxium instrumentation so we can
default make great decisions" (D6).

## 1. Owns

Every real measuring tool, each one an adapter of `Instruments`, plus `InstrumentsOnAdapter` (hardware, trace, counts,
run counters and clock). An edge measures by passing one to `new`; no default build links this crate.

It does not own when the tools run: the product and every gate image compose `instrumentation::Off` and never
link this crate (profiling.md O9). A caller opts in: an SDK user depends on this crate and passes an adapter to
`ryo::linter::Linter::instrumented`; the profiler package's `ryo-profile` passes `factory::on(trace_file)` or the one
factory `--tool <name>` names, and its `ryo-profile-alloc` passes one of the two dhat adapters; the `*_metered` images'
mains use it.

The design:

- The crate is one outbound port, placed as nu-hex 0.4.1 places every outbound crate (the scheduler is the model;
  tm-entries.md 10d). The port `instruments` (`src/outbound/instruments/`): `interface.rs` `InstrumentsPort:
  instrumentation::Instruments` with `lines() -> MeterLines` and `finish()`, and `RunClocksPort: InstrumentsPort` with one
  method, `clocks() -> ClocksLine`; `types.rs` `MeterLines`, `MeterLine` (moved from ryo_measure), `ClocksLine`,
  `TraceFile`, `PerfControl`, `InstructionControl`; `factory.rs`, one function per adapter, named for its directory;
  `adapters/<dir>/adapter.rs` for each of the nine real tools: `clock/InstrumentsClockAdapter`,
  `allocations/InstrumentsAllocationsAdapter`, `counts/InstrumentsCountsAdapter`, `trace/InstrumentsTraceAdapter`,
  `instructions/InstrumentsInstructionsAdapter`, `samples/InstrumentsSamplesAdapter`,
  `heap_snapshot/InstrumentsHeapSnapshotAdapter`, `hardware/InstrumentsHardwareAdapter`,
  `run_counters/InstrumentsRunCountersAdapter`, and the tenth, `on/InstrumentsOnAdapter`, each `pub(crate)`, built by
  its factory and held by the edge as `impl InstrumentsPort` (`impl RunClocksPort` for the run counters and `on`).
- Each tool's measuring code is written once, in the port's crate-private module `tools`
  (`src/outbound/instruments/tools/<tool>/service.rs`: a `pub(crate) struct <Tool>Readings`, the tool's state, and
  `pub(crate) fn enter`, `leave` and `lines`, `outcome` for counts and run counters,
  `clocks` for run counters).
  Each single-tool adapter holds its tool state and calls its module. `InstrumentsOnAdapter`
  holds five tool states and calls those five modules. No adapter holds another (`adapter-owns-no-adapter`); the
  outside crates are named only in the tool modules. No application layer and no type with nine type parameters
  (PATTERN.md rule 3).
- Every adapter implements `Instruments` with `Start = Unmeasured` (its state in `Arc` fields the instance owns: each
  thread's open points in one `Arc<Mutex<HashMap<ThreadId, Vec<..>>>>`, never a `static` or `thread_local!`:
  `stateless-adapters`) and `InstrumentsPort::lines` (METER rows only; the edge prints them).
- What is measured is decided by the adapter an edge passes to `new`: no cargo feature, no runtime tool list (no
  `metered()`, `MeteredKit`, `RYO_INSTRUMENTS`, legacy ryo_profile::instruments::service factories or tool traits).
- The `ryo` binary, the `idiomatic-sh-ryo` package, the SDK, every engine crate and every gate image never name this
  crate (G5 per binary; G6: installing idiomatic-sh-ryo builds and installs `ryo` only and compiles no profiling tool
  crate; `ryo-profile` installs from `idiomatic-sh-ryo-profiler`, built from the repository's tools).
- `InstrumentsRunCountersAdapter` sums build 139's clock keys (`prep read_parse first second project assembly
  admission bound_proofs`) and the new key `worker_cpu` from thread CPU at the owners' points, by the key table of
  spec.md section 9, and answers them as one `CHECK_SESSION clocks` line through `RunClocksPort::clocks`.

## 2. On main (f4ae3bd802)

Main’s benchmark Linux profile_tools port runs jeprof, perf and c++filt
(f4ae3bd802:crates/ryo/crates/benchmark/src/outbound/profile_tools/adapters/linux/adapter.rs:1). Build 139’s
separate benchmark/profile_tools runner invokes Cachegrind; this crate’s Callgrind client toggles its executing
thread.

## 3. On the perf branch (2a207464c)

None of it as a crate. Build 139 reads `cpu_time::ThreadTime` itself in the executor (`thread_cpu`,
2a207464c:crates/ryo/crates/executor/src/bench_support.rs:3-6) for `ScanClocks` (M18) and `jobs::run`'s off-thread CPU
(check_session/jobs.rs:11-15, M33); the SDK sums them into the clock keys of its `CHECK_SESSION live` line
(sdk/src/resources/linter/lint/session/entry.rs:313-316, :360-364; session/measure.rs:58-67). The command line's
`--timings=chrome` writes a Chrome trace with tracing-chrome (cli/src/timings.rs:113-136). Allocation counts are dhat's,
in test binaries only (core/src/outbound/scheduler/fixtures/fake.rs:53-55). `InstrumentsRunCountersAdapter` is the
first read behind the one trait, and the trace tool is the second; the other seven tools are new code.

## 4. What changed between them

Nothing: new crate. No draft of the tool code exists: the nine tools are new code written to spec.md sections 5 and 9,
apart from the build 139 inputs moves.tsv names (bench_support.rs:3-6, session/measure.rs:58-67, entry.rs:313-316 and
:360-364, check_session/replay.rs:222, cli/src/timings.rs:113-124 and :130-136); jobs.rs moves to outbound/scheduler,
and its off-owner rule is read here as the key table's off-owner rows. Placed by the tree rules (profiling.md O10):
`tools/` is unpublished (the plan's tree); an edge never imports an edge (check-graph.py), so the command line could
not depend on it under `edges/`; an outbound crate imports only domain, every edge may import it, and an outside clock
or profiler client is named only beneath a port (`client-at-adapter`). The binaries that pass its adapters live in
their own package in the repository's tools, so the `ryo` package compiles none of it (owner D5; ledger L48, L77).

## 5. The drafted public interface        (explains every line of api.txt; all new)

- PORTS: `InstrumentsPort` (supertrait `instrumentation::Instruments`, `lines` and `finish`), `RunClocksPort` (supertrait
  `InstrumentsPort`, one method `clocks`), `MeterLines`, `MeterLine` and `ClocksLine` (the port's types.rs; derive
  `Clone`, `Debug`, `PartialEq`, `Eq`: plain-port-types).
- FACTORIES: `TraceFile` and the shared controls `PerfControl` and `InstructionControl`; ten factories, `clock()`,
`allocations()`,
  `counts()`, `trace(TraceFile)`, `instructions(InstructionControl)`, `samples(PerfControl)`, `heap_snapshot()`,
  `hardware()` each
  `-> impl InstrumentsPort`, `run_counters()` and `on(TraceFile)` each `-> impl RunClocksPort` (factory-name; the
  adapters stay `pub(crate)`, as the scheduler's, so no adapter impl is a public line).
  Each adapter test drives the implementation directly. Both clock producers check nine ordered fields.
  The two dhat adapters run in dedicated allocator integration tests.
- Every `Start` is `Unmeasured`: an adapter keeps its per-point state per thread inside itself (a per-thread stack
  pushed at `enter`, popped at `leave`), so the start value carries nothing and no adapter type leaks into the engine
  crates' signatures. tests/fit.rs proves a run-counters adapter of this shape in safe Rust (`Clone + Send + Sync + 'static`,
  the owner and nesting rules, the clock line), and a depth switch shared by threads.
- `factory::on(TraceFile)` reads nothing but its file; it runs the five in-process tools. The instructions and samples
  tools are passed alone in a run under Callgrind or perf started with collection off; the allocations and heap
  snapshot tools in `ryo-profile-alloc` (spec.md section 10 rows 5, 8, 9).
- `InstrumentsRunCountersAdapter` reads the calling thread's CPU (`cpu_time::ThreadTime`, as build 139's `thread_cpu`)
  between enter and leave at the points of the key table (execute's open, bind, scan and rule points, project's
  cross-file run and jobs, lint's load, registration (ledger L86) and decode, the scheduler's jobs) and answers the
  clock line (spec.md section 9).
One run-counters kit per live session, cloned by workers. Charge `lint.lint.versions` even for an early continue;
Commit fill read_parse only at check_session.rs:1278 and evaluation only at :1611. Discard unposted deltas on fill
refusal (:1228) and layout return (:1420). Stage off-owner chunk CPU per enclosing delivery until entry.rs:755 after
successful joins. Post assembly only at :818. Receipt and part errors (:739,744) discard pending deltas. Every leave
still records METER. Only terminal `lint.lint.register` with outcome charged feeds
project. Classify each callback by its own caller via scheduler.off_owner_job; charge off-owner spread.job and
decode_chunk only in that callback. Signed admission subtracts six phases from worker_cpu.
On `lint.lint` outcome `epoch_complete`, publish this session’s cumulative bound_proofs by replacement.
The live reporter keeps counters and zero legacy times. Real readings appear in clocks. Off produces no real
readings. Each emitting library supplies its own prefix; only the shared contract uses language.*.

### 5t. Tastemaker (tm-entries.md section 10)

**Files (nu-hex 0.4.1, tm-entries.md 10d; PATTERN.md section 2, nu-hex 0.4.1's port and adapter parts).**

```text
crates/ryo/crates/outbound/idiomatic-sh-ryo-profile/src/
├── lib.rs                  # `pub mod outbound;` only, no re-export
├── outbound.rs             # `pub mod instruments;` only
└── outbound/               # the outbound layer (nu-hex 0.4.1)
    ├── instruments.rs      # mod lines only
    └── instruments/        # the one port: real measuring tools behind the one trait
        ├── interface.rs    # InstrumentsPort (METER rows) and RunClocksPort (the clock line)
        ├── types.rs        # MeterLines, MeterLine, ClocksLine, TraceFile, PerfControl, InstructionControl
        ├── factory.rs      # clock() .. run_counters(), on(TraceFile): one builder per adapter, called only by edges
        ├── tools.rs        # mod lines only
        ├── tools/          # each tool's measuring code once; the only files that name an outside crate
        │   ├── allocations.rs # mod lines only
        │   ├── counts.rs # mod lines only
        │   ├── trace.rs # mod lines only
        │   ├── instructions.rs # mod lines only
        │   ├── samples.rs # mod lines only
        │   ├── heap_snapshot.rs # mod lines only
        │   ├── hardware.rs # mod lines only
        │   ├── run_counters.rs # mod lines only
        │   ├── clock.rs    # `pub(crate) mod service;` (and so for each of the nine tools)
        │   └── clock/      # one folder per tool: clock, allocations, counts, trace, instructions, samples, heap_snapshot, hardware, run_counters
        │       └── service.rs # <Tool>Readings (its state) and enter, leave, lines (counts adds outcome, run counters clocks)
        ├── adapters.rs     # pub(crate) mod lines only, one per tool and on
        └── adapters/       # one thin adapter per tool and `on`, each built by its factory
            ├── allocations.rs # mod lines only
            ├── counts.rs # mod lines only
            ├── trace.rs # mod lines only
            ├── instructions.rs # mod lines only
            ├── samples.rs # mod lines only
            ├── heap_snapshot.rs # mod lines only
            ├── hardware.rs # mod lines only
            ├── run_counters.rs # mod lines only
            ├── on.rs # mod lines only
            ├── clock.rs    # `pub(crate) mod adapter; #[cfg(test)] mod adapter_test;` (allocations.rs, heap_snapshot.rs: adapter only)
            ├── clock/      # InstrumentsClockAdapter: thread CPU and wall, latency histogram
            │   ├── adapter.rs # the adapter: one field, its tool's readings; each method one call into tools
            │   └── adapter_test.rs # checks nested and threaded events on the adapter
            ├── allocations/ # InstrumentsAllocationsAdapter: dhat's blocks and bytes (adapter.rs; tests/allocations.rs)
            ├── counts/     # InstrumentsCountsAdapter: calls, rows in and out, outcomes (adapter.rs, adapter_test.rs)
            ├── trace/      # InstrumentsTraceAdapter: build 139's Chrome trace (adapter.rs, adapter_test.rs)
            ├── instructions/ # InstrumentsInstructionsAdapter: Callgrind on by depth (adapter.rs, adapter_test.rs)
            ├── samples/    # InstrumentsSamplesAdapter: perf enable and disable by depth (adapter.rs, adapter_test.rs)
            ├── heap_snapshot/ # InstrumentsHeapSnapshotAdapter: dhat's live and peak bytes (adapter.rs; tests/heap_snapshot.rs)
            ├── hardware/   # InstrumentsHardwareAdapter: PMU counters or `unsupported` (adapter.rs, adapter_test.rs)
            ├── run_counters/ # InstrumentsRunCountersAdapter: build 139's clock keys (adapter.rs, adapter_test.rs)
            └── on/         # InstrumentsOnAdapter: the five in-process tools at once (adapter.rs, adapter_test.rs)
```

The library integration target `tests/port.rs` verifies that worker clones share the run-counters output.
Measure is the only Ryo dependency across normal and dev builds. The library has no Cargo features.

The heap tool includes `tools/heap_snapshot/service_test.rs` for its private peak-delta calculation.

Beside `src/`: `Cargo.toml` (measure and the tool clients, libc, crabgrind and perf-event2 for Linux only; no Cargo
features), `benches/performance.rs` (each adapter's enter and leave cost at N and 4N points,
except the two dhat tools in benches/allocator.rs), `tests/allocations.rs` and `tests/heap_snapshot.rs`
(the two dhat adapters, each in a process
whose global allocator is `dhat::Alloc`).

The profiler package `idiomatic-sh-ryo-profiler`, `tools/profiler/` (a member of `tools/Cargo.toml`; two `[[bin]]`, no
library, no feature, `publish = false`): `tools/profiler/src/main.rs` (`ryo-profile`: jemalloc; `--tool` picks the
adapter; `run`, then `lines()`, applicable `clocks()` and `finish()`),
`tools/profiler/src/bin/ryo_profile_alloc/composition.rs`
(`ryo-profile-alloc`: `dhat::Alloc`; allocations or heap), and its end-to-end test `tests/profile.rs` (the two binaries
over local inputs matching the README example).

**Entries.** `crate-profile`, `nu-hex-profile` (tm-entries.md 10d), `internal-package-allowlist` (allowed-packages =
["idiomatic-sh-ryo-measure"]).

`instruments-composed-at-edge`: this crate is the one place a real tool type is defined; no engine crate, the SDK, the
command line package and no gate image names it (G5, G6); its opt-in packages are the profiler package
(`tools/profiler/Cargo.toml`) and the lint images. `no-local-timing`: this crate is outside the rule's scope, stated in
the rule's description: it is the one crate whose purpose is to read clocks, as `no-cell-copies` scopes out the table
and the store; the entry's `include` globs name the engine crates and so leave this crate out (tm-entries.md 10b).
`every-tool-has-off` holds in `ryo_measure` (one Off, `InstrumentsOff`, for the one trait).

## 6. Proof it brings

Each adapter test drives its own implementation (enter and
leave balanced over nested and threaded points; and `lines()` parse as METER rows with the tool's name and keys); the
dhat adapters run in dedicated processes. Independent samples adapters share one FIFO session; overlapping
Callgrind workers each collect instructions. Trace writers finalize separate files on reused workers.
`InstrumentsOnAdapter` writes its five tools' rows in tool order and the clock line; the profiler package's binaries
print the rows and the line after a run (tests.tsv, 18 rows).

## 7. Perf gains it carries

None. It is never linked into a default build, so it costs the product nothing (G5, G6).

## 8. Benchmarks that cover it

`benches/performance.rs` (divan): each adapter's enter and leave over N and 4N points through the public factories, so
the cost of each real tool at a point (what a profile run adds) is measured where the crate is measured alone; the two
dhat adapters run in separate allocator benchmark processes under the same P36 rule (brief I6). The
crate's run profile comes from `benchmark-collector profile crate:ryo_profile` over that bench. The `*_metered` images
also exercise the adapters. The cost is not a gate cell: it changes only the measuring images (profiling.md section 9).

Profiling: composes nothing and takes no kit; it is the kit's real tools. No point (a point inside a tool would measure
the measuring).

## 9. Checks

IMPORTS: instrumentation (the one trait `Instruments` its ten adapters implement, and `Unmeasured`)
CROSSED: per point (each adapter's `enter`/`leave`, in a measuring composition only)

- **Directions.** outbound imports domain: measure only. Inside the crate: one layer, outbound; the adapters import the
  port's `tools` modules, no adapter imports another adapter. Outside crates: `cpu-time`, `serde_json`,
  `dhat`, and on Linux `libc`, `crabgrind` and `perf-event2`, each named only in its
  tool module (`tools/<tool>/service.rs`). Imported by: the profiler package `tools/profiler` (outside the tree's
  directions, as `tools/` is), the `*_metered` lint images, and any SDK user who opts in. Never by an engine crate, the
  SDK or the command line package.

## 10. Decisions for the owner              (each: why; what we get; my pick)

1. The crate's place: **`crates/ryo/crates/outbound/idiomatic-sh-ryo-profile`**, by the tree rules (section 4). Recorded
   as the owner's direction (profiling.md O10: "they can turn it on if they want sure but the default must not be
   that"); the folder is my reading of the tree rules.
2. Tools chosen by the adapter passed in (ten adapters, `InstrumentsOnAdapter` among them), no feature and no runtime
   list. **Adapters**. Decided by the owner: "the "feature flags" should be different adapters passed in"; "yes you've
   amde it too comoplex simplify it".
3. Several tools at once without an application service: the tenth adapter `InstrumentsOnAdapter`
   (`factory::on(TraceFile)`) calls the same crate-private `tools::<tool>::service` functions the single-tool adapters
   call. No type with nine type parameters, so PATTERN.md rule 3 ("more than three collaborators") holds with no
   exception; its costs (the outer tools' bookkeeping inside inner windows, one engine copy per `--tool` arm) are
   spec.md section 8's. Settled by the owner: "simplify it"; "No, no exception".
4. Where `ryo-profile` lives: **its own package `idiomatic-sh-ryo-profiler` in `tools/profiler`** (`publish = false`, a
   member of `tools/Cargo.toml`, no library), outside the `ryo` package: installing idiomatic-sh-ryo builds and installs
   `ryo` only and compiles no profiling tool crate; the Linux-only tools sit under a target cfg and answer
   `unsupported` elsewhere. Accepted by the owner: "5. agreed shouldbnt be part of ryo" (D5); `tools/` rather
   than a third edge is the PM's applied default, as no answer came on the place (ledger L77).
5. Where allocation and heap counts come from: **dhat, build 139's counter**, read by the allocations and heap snapshot
   tools in a second binary, `ryo-profile-alloc`, whose global allocator is `dhat::Alloc`; each tool's adapter owns the
   process's one dhat profiler; no hand-written allocator, no tikv-jemalloc-ctl. Accepted by the owner: "6. we
   want maxium instrumentation so we can default make great decisions" (D6); PM ruling R2 (no `unsafe`:
   2a207464c:crates/ryo/Cargo.toml:80-81).
6. One run-counters kit per live session, cloned by workers. Charge `lint.lint.versions` even for an early continue;
   Commit fill read_parse only at check_session.rs:1278 and evaluation only at :1611. Discard unposted deltas on fill
   refusal (:1228) and layout return (:1420). Stage off-owner chunk CPU per enclosing delivery until entry.rs:755
   after successful joins. Post assembly only at :818. Receipt and part errors (:739,744) discard pending deltas.
   Every leave still records METER. Only terminal `lint.lint.register` with outcome charged feeds
   project. Classify each callback by its own caller via scheduler.off_owner_job; charge off-owner spread.job and
   decode_chunk only in that callback. Signed admission subtracts six phases from worker_cpu.
   The `epoch_complete` outcome on `lint.lint` replaces published `bound_proofs` with this session’s cumulative total.
   Decision 6 is Made. Build 139 publishes with the round tally (session/entry.rs:319-336).
7. RunClocksPort::clocks supplies the measured line. The live reporter retains session counters and zero legacy
   times. Off emits no readings. METER rows come from lines(). Made under M2.82.
8. Which tools `InstrumentsOnAdapter` runs: **the five in-process tools** (hardware, trace, counts, run counters,
   clock); instructions and samples (switched for an outside observer) and allocations and heap snapshot (dhat's
   allocator) are passed alone by the run that sets up their observer or allocator. Made: every tool still runs, in the
   run that can read it (D6).
9. With --collect-atstart=no, toggle Callgrind on the executing thread at its outermost enter and final leave. Keep
   depths by ThreadId across every adapter sharing the child’s InstructionControl; outside Valgrind requests do
   nothing. Off Linux report collect=unsupported. The collector creates a distinct FIFO and observer per child and
   passes only its path. The child constructs one PerfControl::new(path), clones it into its samples adapters and
   joins workers before finish. Hold the shared mutex across both depth transition and command. On Linux open
   write-only with
   O_NONBLOCK; write enable\n at 0→1 and disable\n at 1→0 in a single write. Absent reader, full pipe, disconnect,
   short write or other failure marks the session control=unsupported and releases the lock without retry. Off Linux
   report unsupported. Settled under M2.84.
10. Each instance owns a locked Chrome JSON writer for its TraceFile. Write named B/E events with pid, stable
    per-thread tid and monotonic microsecond timestamps on every enter/leave directly to that writer, including on
    reused workers. Escape names with serde_json. After workers join, finish closes the JSON array and flushes exactly
    once even with surviving clones. TraceReadings derives Clone and implements Debug manually without formatting the
    writer. Settled under M2.85.
11. What a METER row holds per tool: **spec.md section 5.2's table** (the tool name, `heap` for the heap snapshot; its
    keys; `<crate>` the emitting library’s static prefix, `ryo` for `sdk`). Made: checks/profiling.py:391-397 (KEYS
    and TWIN_TOOLS).

## 11. Not checked

- Run I4 on nu-hex 0.4.1 and port 0.3.5 for the outbound root, tool placement and FIFO I/O roles.
- Each tool's cost at a point: measured by the bench at the build, no timed run yet.
- crabgrind's build needs Valgrind's headers, or its client requests panic at run time (crabgrind 0.6.0
  build.rs:405-420); only the profiler package's build host needs them, as installing idiomatic-sh-ryo never builds
  crabgrind. crabgrind 0.6.0 and perf-event2 0.7.4 are published on crates.io; neither is in the
  offline cargo cache, so the build fetches them online first.
