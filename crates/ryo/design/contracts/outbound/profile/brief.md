# Build outbound/profile

BEAD: ryo-fmx3.1.13.23.5.28            WORKTREE: /workspaces/ryo-build/profile
BRANCH: claude/ryo-tree-profile            PR BASE: claude/ryo-tree-scheduler
CRATE: crates/ryo/crates/outbound/idiomatic-sh-ryo-profile  (library ryo_profile); and the profiler package
   tools/profiler (package idiomatic-sh-ryo-profiler, binaries ryo-profile and ryo-profile-alloc)

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.5.28 | this build (the BEAD line above) | open |
| ryo-fmx3.1.13.23.4.171.21 | the spec this build follows (spec.md section 0) | open |
| none yet | any follow-up found while building (one per item in build-notes.md) | none |

## 1. Inputs

A new, published crate that holds every real measuring tool, each as one adapter of the one trait
`ryo_measure::Instruments`. It is laid out as every outbound crate is (the scheduler is the model): one outbound port,
`instruments`, whose trait `InstrumentsPort` is an `Instruments` that also answers its METER rows (`lines`), and whose
trait `RunClocksPort` is an `InstrumentsPort` that also answers build 139's clock keys as one line (`clocks`). Nine
adapters sit beneath it: `InstrumentsClockAdapter`, `InstrumentsAllocationsAdapter`, `InstrumentsCountsAdapter`,
`InstrumentsTraceAdapter`, `InstrumentsInstructionsAdapter`, `InstrumentsSamplesAdapter`,
`InstrumentsHeapSnapshotAdapter`, `InstrumentsHardwareAdapter`, `InstrumentsRunCountersAdapter`, and a tenth,
`InstrumentsOnAdapter`, which runs the five in-process tools (hardware, trace, counts, run counters, clock) at once;
each is built by one function of the port's `factory.rs`. Each tool's measuring code is written once, in the port's
crate-private module `tools` (`tools/<tool>/service.rs`); each single-tool adapter is a thin wrapper over its tool
module and `InstrumentsOnAdapter` calls five. No adapter holds another, and there is no application layer. What is
measured is decided only by which adapter an edge passes to a service's `new`: no tool feature, no runtime tool list.
It has no points of its own: a point inside a tool would measure the measuring.

You also build the profiler package `tools/profiler` (item 1), the two binaries that pass these adapters to the command
line: `ryo-profile` (jemalloc) and `ryo-profile-alloc` (`dhat::Alloc`). It is its own package in the repository's
tools, so installing `idiomatic-sh-ryo` builds and installs `ryo` only and compiles no profiling tool crate (owner D5).
The `ryo` binary, the `idiomatic-sh-ryo` package, the SDK, every engine crate and every gate image never name this
crate.

Paths used below: $C as BUILD.md "Paths" defines it (/workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts, the
evidence repository). "Script" lines are run from $C.

| File | What it gives you |
|---|---|
| spec.md | what the crate is: contract, the METER keys per tool (5.2), the profiler package (4), the run counters' key table (9), decisions |
| api.txt | the exact public interface (26 public lines: 0 USE CASES, 8 PORTS, 18 FACTORIES) |
| moves.tsv | every file to write (65 rows: the crate, its build 139 inputs, the profiler package) |
| tests.tsv | every test that must pass (17 rows) |
| sheet.md | the evidence: section 1 (the design), section 5 (each listed item), section 5t (the file tree), section 9 (directions) |
| fit.rs | compile probes: a run-counters adapter and a depth switch of the shapes below, written in safe Rust against the listing |
| ../../BUILD.md | the shared rules, the stubs (section 3 step 3), the lint settings, the PR stack; outbound/scheduler's crate is the model of a port with adapters and a factory |

Your dependencies are the generated stubs (BUILD.md section 3 step 3); the crate is its own workspace root in your
worktree (an empty `[workspace]` table, build 139's lock beside it). The profiler package builds against the same
stubs (the command line library's stub included), in a second workspace root of its own.

| Dependency kind | Crates |
|---|---|
| Ryo crates imported (1) | idiomatic-sh-ryo-measure only |
| Outside crates, each named only in its tool module (`tools/<tool>/service.rs`) | cpu-time =1.0.0, serde_json =1.0.151, dhat =0.3.3 (all at build 139's lock); on Linux only (`[target.'cfg(target_os = "linux")'.dependencies]`) libc =0.2.190 from the lock, plus crabgrind =0.6.0 and perf-event2 =0.7.4; the latter two are not in build 139's lock nor in this machine's cache: fetch them online once (step 1) |
| Dev | idiomatic-sh-ryo-measure with `features = ["fixtures"]` (the stubs carry the feature: checks/stub-workspace.py:39-41), divan =0.1.21 |
| The profiler package | idiomatic-sh-ryo (the command line library: `ryo_cli::resources::run` and `CommandLine` only), idiomatic-sh-ryo-profile, idiomatic-sh-ryo-measure, idiomatic-sh-ryo-language (`RootPath`), idiomatic-sh-ryo-scheduler (`WorkerCount`), dhat =0.3.3, tikv-jemallocator and mimalloc as build 139's cli (2a207464c:crates/ryo/cli/Cargo.toml:48-52) |

Decisions in force (spec.md section 10): the crate lives at `crates/ryo/crates/outbound/idiomatic-sh-ryo-profile`;
tools are chosen by the adapter passed in; several tools at once is the tenth adapter, with no application service;
`ryo-profile` lives in its own package in `tools/profiler` (owner: "5. agreed shouldbnt be part of ryo"); allocation
and heap counts are dhat's, in `ryo-profile-alloc` (owner: "6. we want maxium instrumentation so we can default make
great decisions"; PM ruling R2); the run counters follow the key table of spec.md section 9; the clock line comes out
through RunClocksPort::clocks. Default on runs hardware, trace, counts, run counters and clock. Callgrind switches
per thread; perf shares one locked FIFO session. The trace writer belongs to the adapter instance.

## 2. Success criteria

| ID | Criterion | Pass | Command | Who |
|---|---|---|---|---|
| S1 | compiles clean | exits 0, no warning | `RUSTFLAGS=-Dwarnings cargo check --all-targets --all-features` (section 5 BUILDER) | Builder |
| S2 | public interface equals api.txt | prints nothing (26 public lines) | `cargo public-api --features fixtures` + `checks/listing-diff.py` | Builder |
| S3 | no feature but `fixtures` | the package's features print `{'fixtures': []}` | `cargo metadata` (section 5) | Builder |
| S4 | every tests.tsv test passes | the 17 rows pass, none ignored | the test lines of section 5 | Builder (stub-free ones), Integrator (all) |
| S5 | checklist A-N | every line PASS or n/a with its reason | section 4 | Builder, Integrator |
| S6 | G5: no real tool in a default binary | 0 symbols matching `ryo_profile`, `idiomatic_sh_ryo_profile`, `profile_tools`, `InstrumentsOnAdapter`, `InstrumentsClockAdapter`, `InstrumentsRunCountersAdapter`, `RecordingInstruments` in `tm`, `vec`, `vec_ts`, `vec_rust`, `ryo` (gate-nocopy.md REQ-NOCOPY-05) | `nm --defined-only` (section 5 INTEGRATOR) | Integrator |
| S7 | G6: an install of idiomatic-sh-ryo compiles no profiling tool crate | G6 checks the installed binary set and normal dependencies; a separate profiler build produces metered output. | I3 of section 5 | Integrator |
| S8 | G1 instructions in this crate and the program total | 0 instructions attributed to `ryo_profile` in the gate traces: no gate image links this crate; G5 proves it is absent (gate-outcome.md:30-34) | the gate | Integrator |
| S9 | findings identical to build 139 | n/a: no default build links it; it makes no finding | n/a | n/a |
| S10 | G3 allocator calls | n/a: absent from every gate image (G5) | n/a | n/a |
| S11 | bar-table cells | n/a: the `*_metered` images, which pass these adapters, never stand for a bar cell (gate-outcome.md:32-33) | n/a | n/a |
| S12 | per-step seams | n/a: no point of its own | n/a | n/a |
| S13 | cost of each real tool at a point (what a profile run adds) | Each tool has a paired N/4N point benchmark including isolated allocator processes. | I6, I7, I8 | Integrator |
| S14 | expected improvements | none of its own | n/a | n/a |

## 3. Steps

1. CREATE THE CRATE

   Before anything else, once and online, run `cargo fetch` in your worktree after writing Cargo.toml, so crabgrind
   0.6.0 and perf-event2 0.7.4 (absent from build 139's lock and this machine's cache) are in the lock; every later
   command runs `--offline`.
   crabgrind's build compiles Valgrind's headers (`valgrind/valgrind.h`); install the host's Valgrind development
   package first, or its client requests panic at run time (crabgrind 0.6.0 build.rs:405-420).

   Cargo.toml: package idiomatic-sh-ryo-profile, lib ryo_profile, published (crates.io: `publish` not false; version and
   metadata as the other published Ryo crates).
   - `[dependencies]`: idiomatic-sh-ryo-measure, cpu-time =1.0.0, serde_json =1.0.151, dhat =0.3.3.
   - `[target.'cfg(target_os = "linux")'.dependencies]`: libc =0.2.190, crabgrind =0.6.0, perf-event2 =0.7.4.
   - `[dev-dependencies]`: idiomatic-sh-ryo-measure with `features = ["fixtures"]`, `divan =0.1.21`.
   - `[[bench]] name = "performance"`, `harness = false`.
   - `[[bench]] name = "allocator"`, `harness = false`, dhat global allocator, one tool per invocation.
   - `[features]`: `fixtures = []` only, test support: it gates the port's fake (`#[cfg(any(test, feature =
     "fixtures"))]`) and selects no tool.

   The tree to create:

   ```text
   idiomatic-sh-ryo-profile/
   ├── Cargo.toml                      # manifest: measure and the tool clients; one feature, fixtures (test support)
   ├── benches/                        # benchmarks only; never built into the product
   │   ├── performance.rs              # each adapter's own enter and leave cost at N and 4N points, but the two dhat ones
   │   └── allocator.rs                # paired point loops for allocations and heap in dedicated processes
   ├── tests/                          # the two dhat adapters, each in a process whose global allocator is dhat::Alloc
   │   ├── allocations.rs              # the contract and real counts over factory::allocations()
   │   └── heap_snapshot.rs            # the contract and real peaks over factory::heap_snapshot()
   └── src/                            # the crate's code: one outbound port, nothing else
       ├── lib.rs                      # `pub mod outbound;` only, no re-export
       ├── outbound.rs                 # `pub mod instruments;` only
       └── outbound/                   # the outbound layer (nu-hex 0.4.0)
           ├── instruments.rs          # module file: interface, types, factory public; tools, adapters crate-private; fixtures gated
           └── instruments/            # the one port: real measuring tools behind the one trait
               ├── interface.rs        # InstrumentsPort (METER rows) and RunClocksPort (the clock line)
               ├── types.rs            # MeterLines, MeterLine, ClocksLine, TraceFile, PerfControl
               ├── factory.rs          # clock() .. run_counters(), on(TraceFile): one builder per adapter, called only by edges
               ├── tools.rs            # pub(crate) mod lines only, one per tool, clock to run_counters
               ├── tools/              # each tool's measuring code once; the only files that name an outside crate
               │   ├── clock.rs        # `pub(crate) mod service;` (and so for each of the nine tools)
               │   └── clock/          # one folder per tool: clock, allocations, counts, trace, instructions, samples, heap_snapshot, hardware, run_counters
               │       └── service.rs  # <Tool>Readings (its state) and enter, leave, lines (counts and run counters take outcomes)
               ├── adapters.rs         # pub(crate) mod lines only, one per tool and on
               ├── adapters/           # one thin adapter per tool and `on`, each built by its factory
               │   ├── clock.rs        # `pub(crate) mod adapter; #[cfg(test)] mod adapter_test;` (allocations.rs, heap_snapshot.rs: adapter only)
               │   ├── clock/          # InstrumentsClockAdapter: thread CPU and wall, latency histogram
               │   │   ├── adapter.rs  # the adapter: one field, its tool's readings; each method one call into tools
               │   │   └── adapter_test.rs # runs the port's contract over the adapter
               │   ├── allocations/    # InstrumentsAllocationsAdapter: dhat's blocks and bytes (adapter.rs; tests/allocations.rs)
               │   ├── counts/         # InstrumentsCountsAdapter: calls, rows in and out, outcomes (adapter.rs, adapter_test.rs)
               │   ├── trace/          # InstrumentsTraceAdapter: build 139's Chrome trace (adapter.rs, adapter_test.rs)
               │   ├── instructions/   # InstrumentsInstructionsAdapter: Callgrind on by depth (adapter.rs, adapter_test.rs)
               │   ├── samples/        # InstrumentsSamplesAdapter: perf enable and disable by depth (adapter.rs, adapter_test.rs)
               │   ├── heap_snapshot/  # InstrumentsHeapSnapshotAdapter: dhat's live and peak bytes (adapter.rs; tests/heap_snapshot.rs)
               │   ├── hardware/       # InstrumentsHardwareAdapter: PMU counters or `unsupported` (adapter.rs, adapter_test.rs)
               │   ├── run_counters/   # InstrumentsRunCountersAdapter: build 139's clock keys (adapter.rs, adapter_test.rs)
               │   └── on/             # InstrumentsOnAdapter: the five in-process tools at once (adapter.rs, adapter_test.rs)
               ├── fixtures.rs         # module file: `pub mod fake; #[cfg(test)] pub(crate) mod contract; #[cfg(test)] mod fake_test;`
               └── fixtures/           # test support behind `fixtures`
                   ├── contract.rs     # CASES, check: measure's tool_contract, then lines() parsed as METER rows
                   ├── fake.rs         # InstrumentsFake: one METER row per entered point with accumulated calls, for other crates' tests
                   └── fake_test.rs    # runs the contract over the fake
   ```

   The profiler package (spec.md section 4; ledger L48, L77), a second workspace root in your worktree against the
   stubs, joined to `tools/Cargo.toml` by the integrator:

   ```text
   tools/profiler/                     # package idiomatic-sh-ryo-profiler, publish = false, no library, no feature
   ├── Cargo.toml                      # autobins = false; [[bin]] ryo-profile (src/main.rs), [[bin]] ryo-profile-alloc (its composition.rs)
   ├── src/                            # the two binaries' mains
   │   ├── main.rs                     # ryo-profile: jemalloc; --tool picks the adapter; run, then lines() and clocks()
   │   └── bin/                        # the second binary
   │       └── ryo_profile_alloc/      # its folder, as cargo names a binary's folder
   │           └── composition.rs      # ryo-profile-alloc: dhat::Alloc; allocations (the default) or heap
   └── tests/                          # the binaries' end-to-end tests
       └── profile.rs                  # the two binaries over a pinned README fixture
   ```

2. MOVE THE CODE (moves.tsv, 65 rows)

   No draft of the tool code exists: the nine tools are new code written to this item and spec.md sections 5.2 and 9.
   Count per kind: new 55, rewritten 7 (build 139's run-counters inputs and the Chrome trace), dropped 3 (the
   `src/application/` files: write none of them); path-only 0, signature 0, restored-main 0, from-branch 0 (sum 65).

   | Source (rev:path:lines) | Destination (under src/ unless noted) | Change | What changes |
   |---|---|---|---|
   | - | Cargo.toml (crate root) | new | as item 1 |
   | - | benches/performance.rs (crate root) | new | the divan bench of item 6 (BENCH), eight regular adapters; benches/allocator.rs covers both dhat tools |
   | - | lib.rs, outbound.rs | new | `mod` lines only, no re-export |
   | - | outbound/instruments.rs | new | the port's module file, as the tree |
   | - | outbound/instruments/interface.rs | new | `pub trait InstrumentsPort: ryo_measure::Instruments { fn lines(&self) -> MeterLines; fn finish(&self); }` and `pub trait RunClocksPort: InstrumentsPort { fn clocks(&self) -> ClocksLine; }` |
   | - | outbound/instruments/types.rs | new | MeterLines, MeterLine, ClocksLine and TraceFile derive Clone, Debug, Eq, PartialEq; opaque Clone, Debug PerfControl::new(PathBuf) shares the FIFO session. |
   | - | outbound/instruments/factory.rs | new | `clock()`, `allocations()`, `counts()`, `trace(TraceFile)`, `instructions()`, `samples(PerfControl)`, `heap_snapshot()`, `hardware()` each `-> impl InstrumentsPort`; `run_counters()`, `on(TraceFile)` each `-> impl RunClocksPort` |
   | - | outbound/instruments/tools.rs, tools/<tool>.rs and tools/<tool>/service.rs (nine each) | new | each tool's measuring code, once, as the tool table below; `pub(crate) fn enter(&<Tool>Readings, PointName)`, `leave(&<Tool>Readings, RowsIn, RowsOut)`, `lines(&<Tool>Readings) -> MeterLines`, `outcome` for counts and run counters, run counters' `clocks(&RunCountersReadings) -> ClocksLine`; the only files that name an outside crate |
   | - | outbound/instruments/adapters.rs, adapters/<dir>.rs, adapters/<dir>/adapter.rs (ten) | new | `pub(crate) struct Instruments<Dir>Adapter`, one field (its tool's readings), each method one call into its tool module; `InstrumentsOnAdapter` holds the five in-process tools' readings |
   | - | outbound/instruments/fixtures.rs, fixtures/contract.rs, fixtures/fake.rs | new | `contract::{CASES, check}` (crate-private, test only): measure's `tool_contract`, then `lines()` parsed as METER rows with the tool's name and keys (spec.md 5.2); `InstrumentsFake`: one private `Arc<Mutex<..>>`, one METER row per entered point with accumulated calls, the clock line with every key `0.000000` |
   | 2a207464c:crates/ryo/crates/executor/src/bench_support.rs:3-6 | outbound/instruments/tools/run_counters/service.rs | rewritten | `thread_cpu()`, read at enter and leave as a `Duration` (no `thread_local!`) |
   | - (restates 2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/measure.rs:58-67, moved by inbound/lint) | the same | rewritten | the clock keys and `admission` = `worker_cpu` less the six parts, `{:.6}`, in the `CHECK_SESSION clocks` line |
   | - (restates 2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:313-316, :360-364, moved by inbound/lint) | the same | rewritten | `child_cpu` (`scheduler.off_owner_job`) and `phase_totals` (`project`, `assembly` with their workers) |
   | 2a207464c:crates/ryo/crates/executor/src/check_session/replay.rs:222 | the same | rewritten | the replay line's `admission`: recorded, not printed (spec.md section 9) |
   | 2a207464c:crates/ryo/cli/src/timings.rs:113-124 | outbound/instruments/tools/trace/service.rs | rewritten | Chrome events through the instance-owned writer |
   | - | tools/profiler/Cargo.toml (repository root) | new | as item 1 and spec.md section 4 |
   | 2a207464c:crates/ryo/cli/src/timings.rs:130-136 | tools/profiler/src/main.rs | rewritten | the trace file's path, said on stderr, handed in as a `TraceFile` |
   | - | tools/profiler/src/main.rs, src/bin/ryo_profile_alloc/composition.rs | new | the two mains, as item 4 |

   What each tool's `service.rs` does (the METER keys are spec.md section 5.2's table; every state is `Arc` fields
   shared by the clones, each thread's open points in one `Arc<Mutex<HashMap<ThreadId, Vec<..>>>>` holding
   `Duration`s, counts and point names, never `cpu_time::ThreadTime` or an entered-span guard, never a `static` or
   `thread_local!`):

   | Tool | Its state is made by | What it does |
   |---|---|---|
   | clock | `ClockReadings::default()` | At leave retain exact max_ns and log2 wall-ns bucket counts. For p50/p90/p99 return the lower edge of the first bucket reaching ceil(p*N); zero has its own bucket. Emit no row for an unentered point. Retain inclusive/thread-self CPU and wall less CPU. |
   | allocations | `AllocationsReadings::new()` | starts the process's one `dhat::Profiler` (`dhat::Profiler::builder().testing().build()`, R2 testing setup) and keeps it in an `Arc`; reads `dhat::HeapStats::get()`'s `total_blocks` and `total_bytes` at enter and leave (process-wide: exact for a point when one worker runs) |
   | counts | `CountsReadings::default()` | calls, rows in, rows out; `outcome` counts each outcome per point |
   | trace | `TraceReadings::new(TraceFile)` | Each instance owns a locked Chrome JSON writer for its TraceFile. Write named B/E events with pid, stable per-thread tid and monotonic microsecond timestamps on every enter/leave directly to that writer, including on reused workers. Escape names with serde_json. After workers join, finish closes the JSON array and flushes exactly once even with surviving clones. TraceReadings derives Clone and implements Debug manually without formatting the writer. |
   | instructions | `InstructionsReadings::default()` | With --collect-atstart=no, toggle Callgrind on the executing thread at its outermost enter and final leave. Keep depths by ThreadId across clones; outside Valgrind requests do nothing. Off Linux report collect=unsupported. |
   | samples | `SamplesReadings::new(PerfControl)` | The collector constructs one PerfControl::new(path) per controlled FIFO and hands clones to independently constructed samples adapters. Hold the shared mutex across both depth transition and command. On Linux open write-only with O_NONBLOCK; write enable\n at 0→1 and disable\n at 1→0 in a single write. Absent reader, full pipe, disconnect, short write or other failure marks the session control=unsupported and releases the lock without retry. Off Linux report unsupported. |
   | heap_snapshot | `HeapSnapshotReadings::new()` | starts the one dhat profiler as allocations does; keeps `max_bytes` at enter; reads `curr_bytes`, `curr_blocks`, `max_bytes` at leave |
   | hardware | `HardwareReadings::default()` | one perf-event2 counter group per thread (cycles, instructions, cache misses, branch misses), opened at the thread's first enter under `#[cfg(target_os = "linux")]`; a crate-private `decide` takes the open's result, so a refusal gives `unsupported` rows; elsewhere `unsupported` |
   | run_counters | `RunCountersReadings::default()` | One run-counters kit per live session, cloned by workers. Charge `lint.lint.versions` even for an early continue; `lint.lint.decode` includes the completed-report clone. Only terminal `lint.lint.register` with outcome charged feeds project. Classify each callback by its own caller via scheduler.off_owner_job; charge off-owner spread.job and decode_chunk only in that callback. Signed admission subtracts six phases from worker_cpu. At RoundTally publication once per completed nonempty epoch, consume `epoch_complete` on `lint.lint` and replace published bound_proofs with the session cumulative proof CPU. |

   Every adapter: `pub(crate) struct Instruments<Dir>Adapter`, one per `adapter.rs`, with `impl ryo_measure::Instruments`
   (`Start = Unmeasured`) and `impl InstrumentsPort` (imported as
   `crate::outbound::instruments::interface::InstrumentsPort`), and for the run counters and `on` `impl RunClocksPort`.
   A single-tool adapter is a thin wrapper: one field, its tool's `<Tool>Readings`, and each method one call into
   `crate::outbound::instruments::tools::<tool>::service`; it names no outside crate. `InstrumentsOnAdapter` (derives
   `Clone, Debug`) holds `HardwareReadings`, `TraceReadings`, `CountsReadings`, `RunCountersReadings`, `ClockReadings`;
   `enter` calls them in that order (the clock innermost), `leave` in reverse.
   Send `outcome` to counts and run counters. `lines()`
   the five tools' rows in tool order (clock, counts, trace, hardware, run_counters); `clocks()` the run counters'.
   Its `adapter_test.rs` calls `crate::outbound::instruments::fixtures::contract::check`; the two dhat adapters are
   tested in `tests/allocations.rs` and `tests/heap_snapshot.rs` (each with `#[global_allocator] static ALLOC:
   dhat::Alloc = dhat::Alloc;` and measure's public `tool_contract`). The test files are named by tests.tsv, not
   separate moves rows.

   Left behind:

   | File or range | Why |
   |---|---|
   | build 139's own `cpu_time::ThreadTime` reads in the executor (phase clocks, `jobs::run`'s off-thread CPU) | they leave with their crates' moves (execute's `ScanClocks`, scheduler's `ChildCpu`, project's `workers_cpu` are removed); the reading comes back here as `InstrumentsRunCountersAdapter` |
   | the out-of-process observer runner (heaptrack, perf, Cachegrind) | stays in `tools/profile_tools`, the harness's library |
   | `MeteredKit`, `metered()`, tool traits, `RYO_INSTRUMENTS`, an inherent `new()` or `lines()` per adapter, a `meter/` concept, a flat re-export, an `application/` layer, `InstrumentsOnService`, any type with nine type parameters, tikv-jemalloc-ctl, a hand-written counting allocator | not built: the adapters of the one trait and dhat replace them |

3. MATCH THE INTERFACE (api.txt, 26 lines)

   | Kind | Items |
   |---|---|
   | USE CASES (0) | none |
   | PORTS (8) | `InstrumentsPort` and its `lines` and `finish`; `RunClocksPort` and its `clocks`; `MeterLines`, `MeterLine`, `ClocksLine` |
   | FACTORIES (18) | `TraceFile`, `PerfControl` and its new; the ten factories (`clock()` .. `hardware()`, `run_counters()`, `on(TraceFile)`); under `fixtures`, `InstrumentsFake { .. }` (derived `Clone`, `Debug`, `Default`), its `impl Instruments` with `Start = Unmeasured`, its `impl InstrumentsPort` and its `impl RunClocksPort` |

   Must not be public (api.txt NO LONGER PUBLIC): the ten adapter types (`pub(crate)`), the `tools` modules and their
   `<Tool>Readings`, the contract, the `src/<tool>/service.rs` paths, `InstrumentsOnService`, `MeteredKit`, `metered()`,
   anything reading an environment variable.

4. WIRE ITS DEPENDENCIES

   | Constructor | Takes | Composed by |
   |---|---|---|
   | `factory::clock()`, `counts()`, `instructions()`, `hardware()`, `run_counters()` | nothing: each adapter holds only its own tool's state | `ryo-profile`'s `main` (the factory `--tool <name>` names), the `*_metered` images' mains, an SDK user before `Linter::instrumented(.., adapter, ..)` |
   | `factory::trace(TraceFile)`, `factory::on(TraceFile)` | the trace file the edge names | `ryo-profile`'s `main` (`--tool trace`, or no `--tool`), the `*_metered` images, an SDK user |
   | `factory::samples(PerfControl)` | perf's control FIFO, made by the collector | `ryo-profile --tool samples --perf-control <fifo>` |
   | `factory::allocations()`, `factory::heap_snapshot()` | nothing; each starts the process's one dhat profiler | `ryo-profile-alloc`'s `main`, one per process |

   The adapter is then handed by the edge to every service's `new` as `I: Instruments`, generic, never `dyn`.

   The profiler package's two mains (moves.tsv's `tools/profiler/src/**` rows):
   - `ryo-profile` (`src/main.rs`): the global allocator as `ryo`'s main installs it (jemalloc; mimalloc on Windows,
     2a207464c:crates/ryo/cli/src/main.rs:3-22); takes `--tool <name>` and, with `--tool samples`,
     `--perf-control <fifo>` out of `std::env::args_os()`, keeping the program name and the rest as
     `ryo_cli::resources::CommandLine`; reads the root (`ryo_language::RootPath`) and the machine
     (`ryo_scheduler::WorkerCount`) as `ryo`'s main does; then one arm per tool, each `let adapter = <factory>;` then
     `let code = ryo_cli::resources::run(here, machine, CommandLine(rest), adapter.clone());`, then each of
     `adapter.lines()` to stderr, then for `run_counters` and no `--tool` `adapter.clocks()` to stderr.
     Call `adapter.finish()` before returning `code`. No
     `--tool`: `factory::on(trace_file)`; `trace`: `factory::trace(trace_file)` (the file as build 139's
     `trace_file`, said on stderr); `allocations` and `heap`: exit 2 with a line naming `ryo-profile-alloc`; any other
     unknown name: exit 2 listing the names.
   - `ryo-profile-alloc` (`src/bin/ryo_profile_alloc/composition.rs`): `#[global_allocator] static ALLOC: dhat::Alloc =
     dhat::Alloc;`; the same argument handling; no `--tool` or `allocations`: `factory::allocations()`; `heap`:
     `factory::heap_snapshot()`; any other name: exit 2 with a line naming `ryo-profile`.

   Never built or reached for inside the crate: a store, a scheduler, another Ryo crate's service, any engine crate,
   the SDK, a global switch or a static configuration. It never reads an environment variable or a tool list. Per-thread
   tables live inside each adapter instance, as `Arc` fields (no `static`, no `thread_local!`, no process-global
   registry other than dhat's, which its adapter owns and the binary's `dhat::Alloc` feeds).

   No flags: no cargo feature but the test-only `fixtures` (the port's fake); no environment read; no mode or boolean
   argument; no cfg switch other than `cfg(test)`, the port module's `cfg(any(test, feature = "fixtures"))` lines and
   `cfg(target_os = "linux")` on the libc, crabgrind and perf-event2 calls and dependencies.
   `InstrumentsHardwareAdapter` answers `unsupported` where the PMU refuses, decided by the host's answer, never by a
   flag.

   | Build 139 flag or switch | What replaces it |
   |---|---|
   | `--timings tree\|chrome\|phases` (2a207464c:crates/ryo/cli/src/timings.rs:21-33, :102-126) | `ryo-profile --tool clock`, `--tool trace` (or no `--tool`), `--tool run_counters` |
   | the `phase-diagnostic` cargo feature (cli/Cargo.toml:87-88) | `ryo-profile --tool run_counters` |
   | the SDK's `bench-hooks` feature (sdk/Cargo.toml:49-50) | the run-counters adapter's clock line in the measuring images; the counter keys are inbound/lint's session report |
   | `VEC_STEP_TIME` (executor/src/finish.rs:33-39) | the clock adapter at `operators.kernel.<word>` |

   Swappable parts it offers: each of the ten adapters. Measuring: this crate is the real adapters; it takes no
   instruments and has no points (item 6).

5. WRITE THE TESTS (tests.tsv, 17 rows: carried 0, restated 0, new 17; no build 139 test exists for this crate)

   | Test | Proves | carried / restated / new |
   |---|---|---|
   | `clock_adapter_passes_tool_contract` (adapters/clock/adapter_test.rs) | the port's contract (`contract::check`: measure's `tool_contract`, then `lines()` as METER rows with the tool's name and keys); a nested point's CPU is left out of its parent's `self_cpu_ns` | new |
   | `allocations_adapter_passes_tool_contract` (tests/allocations.rs) | in a process whose allocator is `dhat::Alloc`: the contract, and a point that allocates reports its blocks and bytes | new |
   | `counts_adapter_passes_tool_contract` (adapters/counts/adapter_test.rs) | the contract; rows summed as left; `outcome.<name>` rows | new |
   | `trace_adapter_passes_tool_contract` (adapters/trace/adapter_test.rs) | independent files, reused worker, idempotent finish with surviving clones | new |
   | `instructions_adapter_passes_tool_contract` (adapters/instructions/adapter_test.rs) | overlapping workers each record nonzero Callgrind instructions | new |
   | `samples_adapter_passes_tool_contract` (adapters/samples/adapter_test.rs) | adjacent and overlapping windows through two adapters share FIFO ordering; full, disconnected or absent reader returns unsupported | new |
   | `heap_snapshot_adapter_passes_tool_contract` (tests/heap_snapshot.rs) | controlled process peaks give exact deltas, including live growth below a prior peak | new |
   | `hardware_adapter_passes_tool_contract` (adapters/hardware/adapter_test.rs) | the contract; each counter a number or `unsupported` | new |
   | `observer_unsupported_is_recorded_not_numbered` (adapters/hardware/adapter_test.rs) | `decide` handed a refused open gives `unsupported`, never a number (P17), on any host | new |
   | `run_counters_adapter_passes_tool_contract` (adapters/run_counters/adapter_test.rs) | the contract; `clocks()` is one `CHECK_SESSION clocks` line with the nine keys in order, six decimals each | new |
   | `run_counters_sums_build_139_keys` (adapters/run_counters/adapter_test.rs) | phase deltas, signed derived admission and per-session proof replacement; tests.tsv lists windows and rounding tolerance | new |
   | `spread_counts_only_the_cpu_of_jobs_off_the_calling_thread` (adapters/run_counters/adapter_test.rs) | two interleaved batches attribute each callback relative to its caller | new |
   | `on_adapter_passes_tool_contract` (adapters/on/adapter_test.rs) | the contract over the five tools; rows in tool order; `clocks()` the run counters' line | new |
   | `fake_passes_the_contract` (fixtures/fake_test.rs) | the fake keeps the contract: one METER row per entered point with accumulated calls naming its point, from every clone; `clocks()` the nine keys, each `0.000000` | new |
   | `ryo_profile_binary_prints_meter_rows` (tools/profiler/tests/profile.rs) | Pinned build 139 README first query run example, exact args and golden stdout in tests.tsv; all three tests compare plain and profiled stdout/status before checking diagnostics | new |
   | `ryo_profile_prints_the_clock_line` (tools/profiler/tests/profile.rs) | `--tool run_counters` writes one `CHECK_SESSION clocks` line; `--tool clock` none | new |
   | `ryo_profile_alloc_prints_allocation_rows` (tools/profiler/tests/profile.rs) | `ryo-profile-alloc` writes `allocations` rows with `allocs` above 0, `--tool heap` `heap` rows; `ryo-profile --tool allocations` exits 2 | new |

6. PROFILE
   TAKES INSTRUMENTS: none: this crate is the real adapters; it has no service that does measured work.
   POINTS: none.
   NOT MEASURED AT A POINT: none: a point inside a tool would measure the measuring.
   SWAPPABLE PARTS: none: each adapter is itself what an edge passes.
   OWNS: build 139's clock keys `prep read_parse first second project assembly admission bound_proofs` and the new key
      `worker_cpu` (`InstrumentsRunCountersAdapter`'s `CHECK_SESSION clocks` line), read at the owners' points by the key
      table of spec.md section 9 (execute, project, lint, scheduler).
   BENCH: benches/performance.rs (divan, harness = false) through the public factories (`clock()`, `counts()`,
      `trace(..)`, `instructions()`, `samples(..)`, `hardware()`, `run_counters()`, `on(..)`): each adapter's enter and
      leave over N and 4N points. benches/allocator.rs times each dhat tool in its own process under the same P36 rule.
   LANDING GATE: none (no per-step point).
   MAY IMPORT: measure (idiomatic-sh-ryo-measure). Outside: cpu-time, serde_json, dhat,
      and on Linux libc, crabgrind and perf-event2, each in its tool module only. Dev: idiomatic-sh-ryo-measure with features
      ["fixtures"].
   DONE WHEN: B3, B5, I6, I7, I8

7. HOLD THE PERFORMANCE

   | Perf gain | Where | Depends on |
   |---|---|---|
   | none (sheet.md section 7; no perf-gains.tsv row). It costs the product nothing because no default composition links it | the whole crate | every `Start = Unmeasured`, so no adapter type reaches an engine signature; default compositions pass `ryo_measure::InstrumentsOff` |

   Mechanisms it must not change: none of mechanisms.md belongs to it; M46's ledger columns come back as its METER rows.

   How each perf criterion is measured:

   | Criterion | Command and workload | Who |
   |---|---|---|
   | G5, G6 | `nm --defined-only` over the four gate images, `ryo` and `ryo-profile`, and `cargo tree -p idiomatic-sh-ryo` (section 5) | Integrator |
   | no feature but `fixtures` | `cargo metadata` (section 5) | Builder |

   The benchmarks that prove it:

   | Benchmark | Proves | Command | Who |
   |---|---|---|---|
   | `benches/performance.rs` (divan) | Time identical balanced enter/outcome/leave loops at N=4096 and 4N, fixed worker, release build, median of three paired samples. Record same-loop InstrumentsOff baseline at each size and both absolute ns/point costs. Fail if growth-percent=100*((t4N/(4*N))/(tN/N)-1) exceeds 10 for any tool. Run allocations and heap separately as fresh processes of the dedicated dhat allocator bench, with the baseline in the same allocator environment. | I6 of section 5 | Builder compiles (`cargo check --all-targets`), Integrator runs |
   | `benchmark-collector profile crate:ryo_profile` over the crate's bench | the crate in every per-crate measure (N59) | I7, I8 of section 5 | Integrator |
   | the adapters' contract tests | each adapter is a whole `Instruments` and writes parseable METER rows; passes the 17 rows | the test lines of section 5 | Builder (stub-free), Integrator |
   | `benchmark-collector profile` over a `*_metered` image and over `ryo-profile-alloc` | the adapters run where an edge passes them (benchmarks' work order runs it) | benchmarks' brief | Integrator (with bead .25) |
   | G5/G6 symbol and tree checks | absent from every default binary and from an install of idiomatic-sh-ryo | section 5 I3 | Integrator |
   | price-line, allocation tests, bar windows, parity benches, short-check.sh | n/a: absent from every gate image (G5) | n/a | n/a |

8. TASTEMAKER

   | Entry | What it holds |
   |---|---|
   | `crate-profile` | `idiomatic.arch/crate`, distribution crates-io (tm-entries.md, `crate-profile`) |
   | `idiomatic.arch/internal-package-allowlist` | `allowed-packages = ["idiomatic-sh-ryo-measure"]` (tm-entries.md, the profile Cargo.toml line) |
   | `nu-hex-profile` | the `nu-hex` 0.4.0 entry (tm-entries.md 10d): the port `instruments` with its ten adapters, its `tools` modules, factory and fixtures, as the tree in item 1; tm-entries.md 10d lists the three spec changes this layout needs (the tm-steward's, not yours) |
   | `instruments-composed-at-edge` | this crate is the one place a real tool type is defined (outside the rule's scope); only the profiler package (`tools/profiler/Cargo.toml`), the lint images and a caller of `Linter::instrumented` name it |
   | `no-local-timing` (`client-at-adapter`) | this crate is outside the rule's scope, as its description says: the entry's `include` globs name the engine crates only, and this is the one crate whose purpose is to read clocks (tm-entries.md 10b) |
   | `test-only-features` | `idiomatic-sh-ryo-profile/fixtures` is listed (tm-entries.md 6a) |

## 4. Checklist

| Line | Check | Pass condition and how to verify | Who |
|---|---|---|---|
| A1 | api.txt has USE CASES, PORTS, FACTORIES, NO LONGER PUBLIC | api.txt section headers | Builder |
| A2 | use cases are traits named for directories | n/a: no use case | - |
| A3 | each port declared by its user | `InstrumentsPort` and `RunClocksPort` are declared here, beside their adapters; the supertrait `ryo_measure::Instruments` is measure's, which every user imports | Builder |
| A4 | an implementer has everything public | `InstrumentsPort`, `RunClocksPort`, `MeterLines`, `MeterLine`, `ClocksLine` and measure's types are public | Builder |
| A5 | everything else private, reasons listed | api.txt NO LONGER PUBLIC; the `tools` modules and their state private | Builder |
| A6 | one factory per adapter, only edges call factories | one `factory::<dir>(..)` per adapter, named for its directory; callers are edges (the profiler package, metered images, SDK user) | Builder |
| A7 | built API equals api.txt | section 5 BUILDER listing-diff line prints nothing | Builder |
| B1 | no public `Option` | `python3 checks/check-plain.py` prints nothing for profile | Builder |
| B2 | no bare primitives | `MeterLine(pub Box<str>)`, `ClocksLine(pub Box<str>)`, `TraceFile(pub PathBuf)`, `PerfControl::new(PathBuf)`, `MeterLines(pub Vec<MeterLine>)`; check-plain.py | Builder |
| B3 | one definition per concept | `MeterLines`, `MeterLine`, `ClocksLine`, `TraceFile`, `PerfControl` defined only here; `python3 checks/check-types.py` | Builder |
| B4 | enums list variants, structs fields | the build compiles against api.txt | Builder |
| B5 | no layout word in a signature | read api.txt | Builder |
| C1 | long-lived dependencies through `new` | the trace file and perf's FIFO through their factories; no adapter takes a service | Builder |
| C2 | no store in a method | `python3 checks/check-di.py` prints nothing for profile | Builder |
| C3 | methods take only what they act on | `enter`/`leave`/`outcome` per the trait; `lines(&self)`, `clocks(&self)` | Builder |
| C4 | injected types generic | n/a: nothing is injected into this crate; no type parameter anywhere | - |
| C5 | `dyn` only where crossed once | static tool calls: `grep -rn 'dyn ' src` prints nothing | Builder |
| C6 | only edges name concrete implementations | engine crates never name it (`instruments-composed-at-edge`) | Integrator |
| C7 | a fixture can implement the trait; a test drives fakes | `InstrumentsFake` implements `InstrumentsPort` and passes the contract (`fake_passes_the_contract`); fit.rs implements both ports for a local run-counters adapter | Builder |
| D1 | spec matches namespace | outbound: `nu-hex` 0.4.0 (`nu-hex-profile`, tm-entries.md 10d) | Integrator |
| D2 | files are concept dir + primitive | `python3 checks/check-files.py C` prints nothing for profile; tree equals section 3 item 1 | Builder |
| D3 | one trait per concept, implemented in service.rs | the port's traits `InstrumentsPort` and its extension `RunClocksPort` in interface.rs, implemented in each `adapter.rs` and in `fake.rs` | Builder |
| D4 | no long file, no catch-all name | small files | Builder |
| D5 | imports only what directions allow | outbound imports domain: measure only; adapters import `tools`, never another adapter; sheet IMPORTS equals MAY IMPORT; `python3 checks/check-graph.py` | Builder |
| E1 | no open tm-entries.md section 5.15 row | none (new crate) | Integrator |
| E2 | `crate-profile` and spec entry exist | `crate-profile`; `nu-hex-profile` (tm-entries.md 10d) | Integrator |
| E3 | rules with old paths re-listed | n/a: no old path | - |
| E4 | new rules drafted | `instruments-composed-at-edge`, `no-local-timing` (tm-entries.md 10b) | Integrator |
| F1 | each live gain names a listing item | n/a: no perf-gains row | - |
| F2 | hot data stays in the store | n/a: holds no hot data | - |
| F3 | allocation and crossing tests | n/a: touches no hot data | - |
| F4 | PERF names cells, bar-cell rule, G1, improvements | Success table: G5, G6; G1/G3/bar cells n/a with reason; "none of its own" | Builder |
| G1 | benchmarks reaching it still build | the `*_metered` images compose its adapters (benchmarks' brief) | Integrator |
| G2 | gate stderr keys still produced | `InstrumentsRunCountersAdapter` prints build 139's clock keys in the measuring images (tests.tsv run_counters rows) | Builder |
| H1 | owns one thing | the real measuring tools | Builder |
| H2 | each lever changeable here alone | L18: reduce the cost of a point read inside its tool adapter. | Builder |
| I1 | no open choice; DONE WHEN lines are commands | `python3 checks/check-workorders.py C` prints nothing for profile | Builder |
| I2 | moves.tsv covers every file | `python3 checks/coverage.py` 0 failures | Builder |
| I3 | tests carried or explained; contract tests per adapter | no old test; one contract row per adapter and for the fake | Builder |
| I4 | DONE WHEN commands run as written | section 5 | Builder |
| I5 | contracts compile together | `python3 checks/stub-workspace.py` + cargo check 0/0, `fit.rs` included | Builder |
| J1 | quoted signatures match | `python3 checks/check-quotes.py` | Builder |
| J2 | ledger has no trait without a fate | `python3 checks/check-ledger.py` | Builder |
| J3 | spec matches the listing | spec.md section 5 against api.txt | Builder |
| K1 | dataflow.dot nodes match the listing | the ports and their ten factory functions in dataflow.dot | Integrator |
| K2 | dataflow.py passes | `python3 checks/dataflow.py` 0 failures | Integrator |
| K3 | composition probe type-checks | `cargo check -p idiomatic-sh-ryo-probe` 0/0 | Integrator |
| L1 | no language concept | `python3 checks/leaks.py` | Builder |
| L2 | no rule or linter concept | leaks.py | Builder |
| L3 | engine names nothing a language should declare | leaks.py | Builder |
| L4 | benchmark packs not read | leaks.py | Builder |
| M1 | new semantic relations need no contract change | n/a: no relation | - |
| M2 | nothing assumes the parser fills relations | n/a | - |
| M3 | repository-wide answers reachable | n/a | - |
| M4 | an earlier phase could be added | adapters measure any point of any phase | Builder |
| M5 | nothing semantic folded | n/a | - |
| N1-N2 | wall and CPU time | outputs `P1-wall`, `P2-cpu` of the crate's run profile (I7, I8) | Integrator |
| N3 | phase clocks | `InstrumentsRunCountersAdapter` answers them under build 139's names (OWNS; spec.md section 9) | Builder (test), Integrator (images) |
| N4-N5 | start-up, warm and one edit | n/a: owns neither | - |
| N6 | CPU samples | outputs `P6` of the crate's run profile (I7, I8) | Integrator |
| N7-N9 | per-point clock rows (off-CPU, call time, latency) | n/a: no point; `InstrumentsClockAdapter` writes these rows for other crates' points | - |
| N10 | thread utilisation | n/a: runs no workers | - |
| N11-N15 | start-up IR, instructions, inclusive, cache, branch by crate | outputs `P12` to `P16` of the crate's run profile (I7, I8) | Integrator |
| N16 | hardware counters | PMU rows give cycles, instructions, cache_misses and branch_misses or unsupported; P17 reader derives IPC only for supported nonzero cycles. | Builder |
| N17-N21 | RSS, heap, allocator calls, bytes by crate | outputs `P18` to `P22` of the crate's run profile (I7, I8) | Integrator |
| N22-N24 | allocations vs N, cell crossings, retained bytes | n/a: not on the per-file path, touches no cell, keeps nothing | - |
| N25-N27 | faults, switches, migrations | outputs of the crate's run profile (I7, I8) | Integrator |
| N28-N29 | system calls, file bytes by crate | outputs `P29`, `P30` of the crate's run profile (I7, I8) | Integrator |
| N30-N34 | store size, session, node counters, rows, outcomes | n/a: no point; `InstrumentsCountsAdapter` writes rows and outcomes for other crates | - |
| N35-N36 | growth, micro-bench | I6 runs performance and both isolated allocator bench processes using P36 lock family performance/ryo_profile. | Integrator |
| N37 | rule compile times | n/a | - |
| N38-N39 | binary size, compile time by crate | outputs `P39-binary-bytes` and `P40` over `ryo-profile` (profiling.md M5, the build profile) | Integrator |
| N40-N47 | each tool drives the crate's points | the tool itself lives here: one adapter per tool (clock, allocations, counts, trace, instructions, samples, heap snapshot, hardware), each with its contract test | Builder |
| N48 | run counters through the trait only | `InstrumentsRunCountersAdapter` is an `Instruments` adapter; product and gate images pass `InstrumentsOff` | Builder |
| N49 | the kit in every service | n/a: it is the kit's real tools, no service | - |
| N50-N51 | typed points; no point in a loop | n/a: POINTS none | - |
| N52 | swappable parts injected | each adapter is itself the swappable part an edge passes | Builder |
| N53 | only edges pick tools | engine crates, the SDK and the command line package never name it (`instruments-composed-at-edge`) | Integrator |
| N54 | zero cost off | section 5 I3 (G5, G6) | Integrator |
| N55 | per-step landing-gate line | n/a: no per-step point | - |
| N56 | PROFILE item complete | section 3 item 6 PROFILE; `profiling.py static outbound/profile` prints nothing | Builder |
| N57 | IMPORTS names measure | sheet IMPORTS measure; MAY IMPORT measure | Builder |
| N58 | no withdrawn profiling design | `profiling.py static` | Builder |
| N59 | appears in every per-crate measure | `profiling.py outputs /tmp/ryo_profile-profile --crate ryo_profile` prints no `MISSING` line (I8; profiling.md 8.3's `prof` column) | Integrator |

Grouped rows count each line: N1-N2 (2), N4-N5 (2), N7-N9 (3), N11-N15 (5), N17-N21 (5), N22-N24 (3), N25-N27 (3),
N28-N29 (2), N30-N34 (5), N35-N36 (2), N38-N39 (2), N40-N47 (8), N50-N51 (2).

## 5. Done when

9. DONE WHEN:

### Builder checks (in your worktree, against the generated stubs, BUILD.md section 3 step 3; these finish the bead)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| B0 | the two Linux tool crates are in the lock (once, online) | `cargo fetch --manifest-path crates/ryo/crates/outbound/idiomatic-sh-ryo-profile/Cargo.toml` | exits 0 |
| B1 | the crate compiles with every warning as an error | `RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-profile --all-targets --all-features --offline` | exits 0 with no warning |
| B2 | the public interface equals api.txt | see B2 below | prints nothing |
| B3 | every test that reaches no stub body passes | `cargo test -p idiomatic-sh-ryo-profile --no-fail-fast` | none ignored; each failing test panics at a stub's `todo!()` (a path under the stub workspace), and build-notes.md lists it by name as STUB-GAP |
| B4 | the crate has no feature but the test-only `fixtures` | see B4 below | prints {'fixtures': []}; inspect the crate source for environment reads and tool/mode dispatch |
| B5 | the PROFILE item and the listing agree | `python3 $C/checks/profiling.py static outbound/profile` | prints nothing |
| B6 | the profiler package compiles with every warning as an error | `RUSTFLAGS=-Dwarnings cargo check --manifest-path tools/profiler/Cargo.toml --all-targets --offline` | exits 0 with no warning in the assembled tools workspace |

```bash
# B2: list the built crate's public items (with the test-only fixtures feature) and compare them with api.txt.
cargo public-api -p idiomatic-sh-ryo-profile --features fixtures -sss > /tmp/ryo_profile.api && \
  python3 $C/checks/listing-diff.py ryo_profile /tmp/ryo_profile.api $C/outbound/profile/api.txt
# B4: the package's features, from cargo metadata.
cargo metadata --format-version 1 --no-deps --manifest-path crates/ryo/crates/outbound/idiomatic-sh-ryo-profile/Cargo.toml | \
  python3 -c 'import json,sys; print([p["features"] for p in json.load(sys.stdin).get("packages") if p["name"]=="idiomatic-sh-ryo-profile"][0])'
```

### Integrator checks (bead .26, when the crate joins the integration branch; not yours)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| I1 | every tests.tsv row passes against the real crates | `cargo test -p idiomatic-sh-ryo-profile` and `cargo test --manifest-path tools/Cargo.toml -p idiomatic-sh-ryo-profiler` | passes: the 17 rows of tests.tsv, none ignored |
| I2 | measure is the one Ryo dependency | see I2 below | exits 0 |
| I3 | no tool in a default binary or an install of idiomatic-sh-ryo (G5, G6) | see I3 below | default install contains only ryo; profiler normal tree includes the adapter and the README process test passes |
| I4 | the Tastemaker entries hold | `tm check crates/ryo` | passes crate-profile, nu-hex-profile (once the three spec changes of tm-entries.md 10d are released), instruments-composed-at-edge, no-local-timing and test-only-features with no new violation |
| I5 | the PROFILE item and the listing still agree | `python3 $C/checks/profiling.py static outbound/profile` | prints nothing |
| I6 | each adapter's own cost grows linearly from N to 4N points | `cargo bench -p idiomatic-sh-ryo-profile --bench performance`; run `cargo bench -p idiomatic-sh-ryo-profile --bench allocator -- TOOL` separately for TOOL allocations and heap | All three commands enforce N=4096 and 4N, with growth-percent at most 10 for each tool. |
| I7 | the run profile covers the crate, through its own bench target | `cargo build --manifest-path tools/Cargo.toml --release --bin benchmark-collector --target-dir tools/target && tools/target/release/benchmark-collector profile crate:ryo_profile --by-crate --observers all --out /tmp/ryo_profile-run` | writes /tmp/ryo_profile-run/by-crate.json |
| I8 | every per-crate measure names the crate | see I8 below | Combined run and build measures pass profiling.py outputs by library. |

```bash
# I2: exactly one idiomatic-sh-ryo- crate among the direct dependencies (the root line dropped).
cargo tree -p idiomatic-sh-ryo-profile --edges normal --depth 1 --prefix none | tail -n +2 | grep -c '^idiomatic-sh-ryo-' | grep -qx 1
# I3: no symbol of this crate or a real tool in the five default binaries; no profiling crate in an install of
# idiomatic-sh-ryo; the profiler normal tree and the process test supply the positive control.
bash -euo pipefail -s -- "$OUTDIR" <<'PROFILE_I3'
g6_work=$(mktemp -d)
for bin in tm vec vec_ts vec_rust ryo; do
  nm --defined-only "$1/$bin" > "$g6_work/$bin.symbols"
  test -s "$g6_work/$bin.symbols"
done
if grep -hE 'ryo_profile|idiomatic_sh_ryo_profile|profile_tools|InstrumentsOnAdapter|InstrumentsClockAdapter|InstrumentsRunCountersAdapter|RecordingInstruments' "$g6_work"/*.symbols; then exit 1; fi
cargo tree -p idiomatic-sh-ryo --edges normal --prefix none > "$g6_work/product.tree"
if grep -E '^(idiomatic-sh-ryo-profile|crabgrind|perf-event2|tracing-chrome|dhat) ' "$g6_work/product.tree"; then exit 1; fi
if grep -rlE 'ryo_profile|idiomatic-sh-ryo-profile' crates/ryo/crates/edges/idiomatic-sh-ryo/src crates/ryo/crates/edges/idiomatic-sh-ryo/Cargo.toml; then exit 1; fi
cargo tree --manifest-path tools/Cargo.toml -p idiomatic-sh-ryo-profiler --edges normal --prefix none | grep '^idiomatic-sh-ryo-profile '
cargo build --manifest-path tools/Cargo.toml -p idiomatic-sh-ryo-profiler --release --bins
cargo test --manifest-path tools/Cargo.toml -p idiomatic-sh-ryo-profiler --release --test profile
install_root=$(mktemp -d)
cargo install --path crates/ryo/crates/edges/idiomatic-sh-ryo --root "$install_root" --locked --offline
test "$(ls "$install_root/bin")" = ryo
PROFILE_I3
# I8: take build-only kinds from the build profile; keep the run evidence for all other kinds.
cargo run --manifest-path tools/Cargo.toml --bin benchmark-collector -- build-profile --out /tmp/ryo_profile-build
mkdir -p /tmp/ryo_profile-profile
jq -s '.[1].kinds as $build | .[0] | .kinds |= (with_entries(select(.key | test("^P(39|40)-") | not)) + ($build | with_entries(select(.key | test("^P(39|40)-")))) )' \
  /tmp/ryo_profile-run/by-crate.json /tmp/ryo_profile-build/by-crate.json > /tmp/ryo_profile-profile/by-crate.json
python3 $C/checks/profiling.py outputs /tmp/ryo_profile-profile --crate ryo_profile
```

## 6. If the work order is wrong

1. Stop on that item only.
2. Write the exact fix (file, line, replacement text) in `build-notes.md` beside this brief.
3. Carry on with the rest. The PM folds the fix into the contracts; never edit them yourself.

## 7. Do not

10. DO NOT:

| Rule |
|---|
| depend on any Ryo crate but measure (the profiler package: only the crates item 1 names) |
| add a cargo feature other than the test-only `fixtures`, an environment read or a runtime tool list |
| add a point, make an adapter public, let one adapter hold another, add an `application/` layer, or write a tool's measuring code twice (it lives once, in `tools/<tool>/service.rs`) |
| let an engine crate, the SDK, the `idiomatic-sh-ryo` package or the `ryo` binary depend on this crate |
| publish an adapter without its contract test, or keep per-thread state in a `static` or a `thread_local!` |
| write `unsafe`, a hand-written allocator, or a second dhat profiler in one process |
| put the out-of-process observer runner here (it stays in tools/profile_tools) |
| use `Option` in a public signature, a bare primitive, or any allowance (`#[allow]`, `#[expect]`, allowlist) |
| touch any file outside this crate's folder, `tools/profiler` and its build-notes.md; never edit a contracts page (write fixes in build-notes.md) |
