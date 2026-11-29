# Build outbound/profile

BEAD: ryo-fmx3.1.13.23.5.28            WORKTREE: /workspaces/ryo-build/profile
CRATE: crates/ryo/crates/outbound/idiomatic-sh-ryo-profile      (package idiomatic-sh-ryo-profile, library ryo_profile)

C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts (evidence repository). Your files: C/outbound/profile/{api.txt, moves.tsv, tests.tsv, sheet.md}.

## What you are building

A new, published crate that holds every real measuring tool, each as one adapter of the one trait `ryo_measure::Instruments`.
It is laid out as every outbound crate is (the scheduler is the model): one outbound port, `instruments`, whose trait
`InstrumentsPort` is an `Instruments` that also answers its METER rows (`lines`), with nine adapters beneath it:
`InstrumentsClockAdapter`, `InstrumentsAllocationsAdapter`, `InstrumentsCountsAdapter`, `InstrumentsTraceAdapter`,
`InstrumentsInstructionsAdapter`, `InstrumentsSamplesAdapter`, `InstrumentsHeapSnapshotAdapter`, `InstrumentsHardwareAdapter`,
`InstrumentsRunCountersAdapter`, and a tenth, `InstrumentsOnAdapter`, which runs all nine at once; each is built by one
function of the port's `factory.rs` (`factory::on()` for the tenth). Each tool's measuring code is written once, in the port's
crate-private module `tools` (`tools/<tool>/service.rs`: `pub(crate)` functions over the tool's `pub(crate)` per-thread state); each
single-tool adapter is a thin wrapper over its tool module and `InstrumentsOnAdapter` calls all nine. No adapter holds another,
and there is no application layer. What is measured is decided only by which
adapter an edge passes to a service's `new`: no tool feature, no runtime tool list. Its callers are the ones who opt in: an
SDK user (`Linter::instrumented`), the command line package's second binary `ryo-profile`, and the `*_metered` images' mains.
The `ryo` binary, the SDK, every engine crate and every gate image never name it. It has no points of its own: a point inside
a tool would measure the measuring.

## Success: the crate passes when every row holds

| Criterion | Measure | Pass | Checked by | When |
|---|---|---|---|---|
| Compiles clean | `RUSTFLAGS=-Dwarnings cargo check --all-targets --all-features` | exits 0, no warning | Builder | item 9 BUILDER |
| Public interface equals api.txt | `cargo public-api --features fixtures` + `checks/listing-diff.py` | prints nothing (18 public lines) | Builder | item 9 BUILDER |
| No feature but `fixtures` | `cargo metadata` | the package's features print `{'fixtures': []}` | Builder | item 9 BUILDER |
| Every tests.tsv test passes | `cargo test` | the 12 rows pass, none ignored | Builder (stub-free ones), Integrator (all) | item 9 |
| Checklist A-N all PASS | item 8 | every line PASS or n/a with its reason | Builder + Integrator | before done |
| Findings identical to build 139 | n/a: no default build links it; it makes no finding | - | - | - |
| G5: no real tool in a default binary | `nm --defined-only` over `tm`, `vec`, `vec_ts`, `vec_rust`, `ryo` | 0 symbols matching `ryo_profile`, `idiomatic_sh_ryo_profile`, `profile_tools`, `InstrumentsOnAdapter`, `InstrumentsPort`, `InstrumentsClockAdapter`, `InstrumentsRunCountersAdapter`, `RecordingInstruments` (gate-nocopy.md:17; gate-outcome.md:35-36) | Integrator | item 9 INTEGRATOR |
| G6: the `ryo` binary links no ryo_profile code | `nm --defined-only target/release/ryo`; the command line package has no profiling feature, its targets are `ryo` and `ryo-profile` | no ryo_profile symbol (gate-nocopy.md:18; gate-outcome.md:36) | Integrator | item 9 INTEGRATOR (the `nm` line) and edges/cli's brief |
| G1 instructions in this crate and the program total | n/a as its own row: no gate image links this crate, so its exclusive Ir there is 0; G5 proves it is absent (gate-outcome.md:30-34) | 0 instructions attributed to `ryo_profile` in the gate traces | Integrator | the gate |
| G3 allocator calls | n/a: absent from every gate image (G5) | - | - | - |
| Bar-table cells | n/a: the `*_metered` images, which pass these adapters, never stand for a bar cell (gate-outcome.md:32-33) | - | - | - |
| Per-step seams | n/a: no point of its own | - | - | - |
| Cost of each real tool at a point | not judged: it changes only the measuring images (sheet.md section 8; profiling.md section 9) | - | - | - |
| Expected improvements | none of its own | - | - | - |

## Before you start

- Read: api.txt (the interface you must produce, 18 public lines), sheet.md section 0 (the design now; its ON-ADAPTER bullet
  first), section 5 (each listed item; where it still speaks of tool traits, an inherent `new()` per adapter,
  `RYO_INSTRUMENTS` or `InstrumentsOnService`, section 0 and the first bullet of section 5 win), section 5t (the file tree),
  section 9 (directions), BUILD.md step 3, and outbound/scheduler's crate as the model of a port with adapters and a factory.
- Your dependencies are the generated stubs (BUILD.md step 3). Ryo crates you import: idiomatic-sh-ryo-measure only.
  Outside crates, each named only in its tool module (`tools/<tool>/service.rs`): cpu-time =1.0.0, tracing =0.1.44 (build 139's lock),
  tikv-jemalloc-ctl =0.6.1 (the release of build 139's locked tikv-jemalloc-sys 0.6.1; 0.7 would add a second jemalloc-sys),
  crabgrind =0.6.0 (the Valgrind client requests; the newest release at least two weeks old), perf-event2 =0.7.4
  (perf_event_open; the newest release). The last three are not in build 139's lock: cargo adds them to your worktree's lock.

1. CREATE THE CRATE
   Cargo.toml: package idiomatic-sh-ryo-profile, lib ryo_profile, published (crates.io: `publish` not false; version and
   metadata as the other published Ryo crates).
   `[dependencies]`: idiomatic-sh-ryo-measure; cpu-time =1.0.0, tracing =0.1.44, tikv-jemalloc-ctl =0.6.1, crabgrind =0.6.0,
   perf-event2 =0.7.4.
   No other Ryo crate. `[dev-dependencies]`: idiomatic-sh-ryo-measure with `features = ["fixtures"]` (the stub has no
   `fixtures`, so leave it off in your worktree, BUILD.md step 3). `[features]`: `fixtures = []` only, test support: it
   gates the port's fake (`#[cfg(any(test, feature = "fixtures"))]`) and selects no tool.
   As its own workspace root in your worktree: an empty `[workspace]` table, build 139's lock beside it.
   The tree to create:
   ```
   idiomatic-sh-ryo-profile/
   ├── Cargo.toml
   └── src/
       ├── lib.rs                      pub mod outbound;
       ├── outbound.rs                 pub mod instruments;
       └── outbound/
           ├── instruments.rs          pub mod interface; pub mod types; pub(crate) mod tools; pub(crate) mod adapters;
           │                           pub mod factory; #[cfg(any(test, feature = "fixtures"))] pub mod fixtures;
           └── instruments/
               ├── interface.rs        InstrumentsPort
               ├── types.rs            MeterLines, MeterLine
               ├── factory.rs          clock() .. run_counters(), on()
               ├── tools.rs            pub(crate) mod clock; .. pub(crate) mod run_counters;
               ├── tools/              <tool>.rs (`pub(crate) mod service;`) and <tool>/service.rs for each of clock,
               │                       allocations, counts, trace, instructions, samples, heap_snapshot, hardware, run_counters
               ├── adapters.rs         pub(crate) mod clock; .. pub(crate) mod run_counters; pub(crate) mod on;
               ├── adapters/
               │   ├── clock.rs            clock/{adapter.rs, adapter_test.rs}
               │   ├── allocations.rs      allocations/{adapter.rs, adapter_test.rs}
               │   ├── counts.rs           counts/{adapter.rs, adapter_test.rs}
               │   ├── trace.rs            trace/{adapter.rs, adapter_test.rs}
               │   ├── instructions.rs     instructions/{adapter.rs, adapter_test.rs}
               │   ├── samples.rs          samples/{adapter.rs, adapter_test.rs}
               │   ├── heap_snapshot.rs    heap_snapshot/{adapter.rs, adapter_test.rs}
               │   ├── hardware.rs         hardware/{adapter.rs, adapter_test.rs}
               │   ├── run_counters.rs     run_counters/{adapter.rs, adapter_test.rs}
               │   └── on.rs               on/{adapter.rs, adapter_test.rs}
               ├── fixtures.rs         pub mod fake; #[cfg(test)] mod contract; #[cfg(test)] mod fake_test;
               └── fixtures/           contract.rs, fake.rs, fake_test.rs
   ```
   Each `adapters/<dir>.rs` holds only `pub(crate) mod adapter;` and `#[cfg(test)] mod adapter_test;`.

2. MOVE THE CODE (moves.tsv, 53 rows)
   Every live row is `new`: no build 139 file moves here. The tools' bodies are the ones drafted 29 Nov for tools/profile_tools
   and the scheduler's `ThreadCpuClock`, written fresh in this crate's `tools/` modules. Count per kind: new 50, dropped 3 (the
   withdrawn `src/application/` files: write none of them); path-only 0, signature 0, rewritten 0, restored-main 0,
   from-branch 0 (sum 53).

   | Concept | Destination (under src/ unless noted) | Kind | What it holds |
   |---|---|---|---|
   | crate | Cargo.toml (crate root) | new | as item 1 |
   | crate | lib.rs, outbound.rs | new | `mod` lines only, no re-export |
   | instruments port | outbound/instruments.rs | new | the port's module file, as the tree |
   | instruments port | outbound/instruments/interface.rs | new | `pub trait InstrumentsPort: ryo_measure::Instruments { fn lines(&self) -> MeterLines; }` |
   | instruments port | outbound/instruments/types.rs | new | `MeterLines(pub Vec<MeterLine>)`, `MeterLine(pub Box<str>)`, each deriving `Clone, Debug, PartialEq, Eq` (moved out of ryo_measure: its trait has no `lines`) |
   | instruments port | outbound/instruments/factory.rs | new | `clock()`, `allocations()`, `counts()`, `trace()`, `instructions()`, `samples()`, `heap_snapshot()`, `hardware()`, `run_counters()`, `on()`, each `-> impl InstrumentsPort`, no parameter |
   | instruments port | outbound/instruments/tools.rs, tools/<tool>/service.rs and tools/<tool>/service.rs (nine each) | new | each tool's measuring code, once: `pub(crate) struct <Tool>Readings` (its per-thread state, a cell the holding adapter owns, derives `Clone, Debug, Default`), `pub(crate) fn enter(&<Tool>Readings, PointName)`, `pub(crate) fn leave(&<Tool>Readings, RowsIn, RowsOut)`, `pub(crate) fn lines(&<Tool>Readings) -> MeterLines`, and for counts `pub(crate) fn outcome(&CountsReadings, PointName, OutcomeName)`; the only files that name an outside crate |
   | instruments port | outbound/instruments/adapters.rs | new | `pub(crate) mod` for the ten adapter directories (the nine tools and `on`) |
   | clock | adapters/clock.rs, adapters/clock/adapter.rs | new | `InstrumentsClockAdapter`: thread CPU and wall at enter and leave, self time, log2 latency histogram (cpu-time) |
   | allocations | adapters/allocations.rs, adapters/allocations/adapter.rs | new | `InstrumentsAllocationsAdapter`: allocator calls and bytes on the calling thread between enter and leave, read from `ryo_measure::CountingAllocator` |
   | counts | adapters/counts.rs, adapters/counts/adapter.rs | new | `InstrumentsCountsAdapter`: calls, rows in, rows out and outcomes per point |
   | trace | adapters/trace.rs, adapters/trace/adapter.rs | new | `InstrumentsTraceAdapter`: one `tracing` span per point |
   | instructions | adapters/instructions.rs, adapters/instructions/adapter.rs | new | `InstrumentsInstructionsAdapter`: Callgrind toggle-collect at enter and leave; a no-op outside Valgrind |
   | samples | adapters/samples.rs, adapters/samples/adapter.rs | new | `InstrumentsSamplesAdapter`: perf `--control fifo:` enable and disable at enter and leave |
   | heap_snapshot | adapters/heap_snapshot.rs, adapters/heap_snapshot/adapter.rs | new | `InstrumentsHeapSnapshotAdapter`: jemalloc `stats.allocated` and `stats.resident` at leave (tikv-jemalloc-ctl) |
   | hardware | adapters/hardware.rs, adapters/hardware/adapter.rs | new | `InstrumentsHardwareAdapter`: cycles, instructions, cache and branch misses through perf_event_open; `unsupported` where the PMU refuses |
   | run_counters | adapters/run_counters.rs, adapters/run_counters/adapter.rs | new | `InstrumentsRunCountersAdapter`: build 139's run clocks: thread CPU (`cpu_time::ThreadTime`, as build 139's `thread_cpu`, executor bench_support.rs:3) between enter and leave at the owners' points, summed under build 139's key names, printed as one `CHECK_SESSION clocks` line |
   | instruments port | outbound/instruments/fixtures.rs, fixtures/contract.rs, fixtures/fake.rs | new | `contract::{CASES, check}` (crate-private, test only): measure's `tool_contract` over the implementation, then its `lines()` parsed as METER rows naming each point entered; `InstrumentsFake`: records each point entered, one METER row per leave |
   | on | adapters/on.rs, adapters/on/adapter.rs | new | `InstrumentsOnAdapter` (derives `Clone, Debug`): holds the nine tools' states (`ClockReadings` .. `RunCountersReadings`), never an adapter; `enter` calls `tools::<tool>::service::enter` in the order hardware, samples, instructions, heap snapshot, trace, counts, allocations, run counters, clock, `leave` the reverse, `outcome` `tools::counts::service::outcome`; `lines()` the nine tools' rows in tool order |

   Every adapter: `pub(crate) struct Instruments<Dir>Adapter`, one per `adapter.rs`, with `impl ryo_measure::Instruments`
   (`Start = Unmeasured`) and `impl InstrumentsPort` (imported as `crate::outbound::instruments::interface::InstrumentsPort`).
   A single-tool adapter is a thin wrapper: one field, its tool's `<Tool>Readings`, and each method one call into
   `crate::outbound::instruments::tools::<tool>::service`; it names no outside crate. Its per-thread state is that field, never a
   `static` or a `thread_local!` declaration. Its
   `adapter_test.rs` calls `crate::outbound::instruments::fixtures::contract::check`. The test files are named by tests.tsv,
   not separate moves rows.

   LEFT BEHIND:
   - build 139's own `cpu_time::ThreadTime` reads in the executor (phase clocks, `jobs::run`'s off-thread CPU): they leave with
     their crates' moves (execute's `ScanClocks`, scheduler's `ChildCpu`, project's `workers_cpu` are removed); the reading
     comes back here as `InstrumentsRunCountersAdapter`.
   - The out-of-process observer runner (heaptrack, perf, Callgrind) stays in `tools/profile_tools`, the harness's library.
   - Withdrawn, not built: `MeteredKit`, `metered()`, the nine tool traits, `RYO_INSTRUMENTS`, an inherent `new()` or `lines()`
     per adapter, a `meter/` concept, a flat re-export, an `application/` layer, `InstrumentsOnService` and any type with
     nine type parameters.

3. MATCH THE PUBLIC INTERFACE (api.txt, 18 lines)
   USE CASES (0 lines): none.
   PORTS (4 lines): `InstrumentsPort` and its `lines`; `MeterLines`, `MeterLine`.
   FACTORIES (14 lines): the ten `factory::<dir>() -> impl InstrumentsPort` (`clock()` .. `run_counters()`, `on()`); under
   `fixtures`, `InstrumentsFake` (derived `Clone`, `Debug`, `Default`), its `impl Instruments` with `Start = Unmeasured` and
   its `impl InstrumentsPort`.
   Must NOT be public (api.txt NO LONGER PUBLIC): the ten adapter types (`pub(crate)`), the `tools` modules and their
   `<Tool>Readings`, the contract, the old `src/<tool>/service.rs` paths, `InstrumentsOnService`, `MeteredKit`, `metered()`,
   anything reading an environment variable.

4. DEPENDENCY INJECTION AND NO FLAGS
   a) Constructors and factories:

   | Constructor / factory | What it is handed | Who calls it |
   |---|---|---|
   | `factory::clock()` .. `factory::run_counters()` (nine) | nothing: each adapter holds only its own tool's per-thread state | `ryo-profile`'s `main` (the factory `--tool <name>` names), the `*_metered` images' mains, an SDK user before `Linter::instrumented(.., adapter, ..)` |
   | `factory::on()` | nothing: `InstrumentsOnAdapter` holds the nine tools' per-thread states, never an adapter | `ryo-profile`'s `main` by default, the `*_metered` images, an SDK user |

   The adapter is then handed by the edge to every service's `new` as `I: Instruments`, generic, never `dyn`.
   b) This crate must NEVER build or reach for: a store, a scheduler, another Ryo crate's service, any engine crate, the SDK,
      a global switch or a static configuration. It never reads an environment variable or a tool list. Per-thread tables live
      inside each adapter instance, as a field (no `static`, no `thread_local!`, no process-global registry other than the counting
      allocator the image installs).
   c) NO CONFIG FLAGS: no cargo feature but the test-only `fixtures` (the port's fake); no environment read (`RYO_INSTRUMENTS` is
      gone); no mode or boolean argument; no cfg switch other than `cfg(test)` and the port module's
      `cfg(any(test, feature = "fixtures"))` lines. `InstrumentsHardwareAdapter` answers `unsupported` where the
      PMU refuses, decided by the host's answer, never by a flag. Build 139 flags this replaces: the lint images' `metered`
      cargo feature and the cli's `profile` feature (flags-audit.md section 4) became adapters passed in; `factory::on()` reads
      nothing. flags-audit.md F1-F17 touch no code of this crate. Swappable parts it offers: each of the ten adapters.
   d) Measuring: this crate is the real adapters; it takes no instruments and has no points. The item below is the form
      checks/profiling.py reads.

   4. PROFILE (item 4 d)
   TAKES INSTRUMENTS: none: this crate is the real adapters; it has no service that does measured work.
   POINTS: none.
   NOT MEASURED AT A POINT: none: a point inside a tool would measure the measuring.
   SWAPPABLE PARTS: none: each adapter is itself what an edge passes.
   OWNS: the printing of build 139's clock keys (`InstrumentsRunCountersAdapter`' `CHECK_SESSION clocks` line), read at the owners'
         points (execute, project, scheduler, lint).
   BENCH: none of its own: it runs only where an edge passes it (the `*_metered` images, the `ryo-profile` binary,
          `benchmark-collector profile`).
   MAY IMPORT: measure (idiomatic-sh-ryo-measure). Outside: cpu-time, tracing, tikv-jemalloc-ctl, crabgrind, perf-event2, each
          in its tool module only. Dev: idiomatic-sh-ryo-measure with features ["fixtures"].
   DONE WHEN:
   cargo test -p idiomatic-sh-ryo-profile   passes the 12 rows of tests.tsv
   python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py static outbound/profile   prints nothing

5. WRITE THE TESTS (tests.tsv, 12 rows)
   carried 0, restated 0, new 12. No build 139 test exists for this crate.

   | Proves | Test | File (under src/outbound/instruments/ unless noted) |
   |---|---|---|
   | each adapter keeps the port's contract: `contract::check` (measure's `tool_contract` balanced over nested and threaded points, then `lines()` parsed as METER rows naming each point entered) | `clock_adapter_passes_tool_contract` | adapters/clock/adapter_test.rs |
   | (same) | `allocations_adapter_passes_tool_contract` | adapters/allocations/adapter_test.rs |
   | (same) | `counts_adapter_passes_tool_contract` | adapters/counts/adapter_test.rs |
   | (same) | `trace_adapter_passes_tool_contract` | adapters/trace/adapter_test.rs |
   | (same) | `instructions_adapter_passes_tool_contract` | adapters/instructions/adapter_test.rs |
   | (same) | `samples_adapter_passes_tool_contract` | adapters/samples/adapter_test.rs |
   | (same) | `heap_snapshot_adapter_passes_tool_contract` | adapters/heap_snapshot/adapter_test.rs |
   | (same) | `hardware_adapter_passes_tool_contract` | adapters/hardware/adapter_test.rs |
   | hardware refused is `unsupported`, never a number (P17; this host refuses `perf stat -e cycles`, O5) | `observer_unsupported_is_recorded_not_numbered` | adapters/hardware/adapter_test.rs |
   | run clocks: contract, and its `CHECK_SESSION clocks` line holds build 139's clock keys (`prep read_parse first second project assembly admission bound_proofs worker_cpu`); `worker_cpu` counts only jobs off the calling thread | `run_counters_adapter_passes_tool_contract` | adapters/run_counters/adapter_test.rs |
   | the fake keeps the contract: one METER row per leave naming its point | `fake_passes_the_contract` | fixtures/fake_test.rs |
   | every tool at once: the contract over `InstrumentsOnAdapter`, and each tool that writes rows writes them in `lines()`, in tool order | `on_adapter_passes_tool_contract` | adapters/on/adapter_test.rs |

6. HOLD THE PERFORMANCE

   | Perf gain it carries | Where it lives in this crate | What in the interface it depends on |
   |---|---|---|
   | none (sheet.md section 7; no perf-gains.tsv row). It costs the product nothing because no default composition links it | the whole crate | every `Start = Unmeasured`, so no adapter type reaches an engine signature; default compositions pass `ryo_measure::InstrumentsOff` |

   Mechanisms it must not change: none of mechanisms.md belongs to it; M46's ledger columns come back as its METER rows.
   How each perf criterion is measured:

   | Criterion | Command and workload | Who |
   |---|---|---|
   | G5, G6 | `nm --defined-only` over the four gate images and `ryo` (item 9) | Integrator |
   | no feature but `fixtures` | `cargo metadata` (item 9) | Builder |

6b. THE BENCHMARKS THAT PROVE IT

   | Benchmark | What it proves for this crate | Command | Pass | Who |
   |---|---|---|---|---|
   | `benches/performance.rs` | n/a: none of its own (sheet.md section 8); the cost of a tool at a point is not judged | - | - | - |
   | the adapters' contract tests | each adapter is a whole `Instruments` and writes parseable METER rows | `cargo test -p idiomatic-sh-ryo-profile` | passes the 12 rows | Builder (stub-free), Integrator |
   | `benchmark-collector profile` over a `*_metered` image | the adapters run where an edge passes them (benchmarks' work order runs it) | benchmarks' brief | as benchmarks' brief | Integrator (with bead .25) |
   | G5/G6 symbol check | absent from every default binary | item 9 `nm` line | prints 0 | Integrator |
   | price-line, allocation tests, bar windows, parity benches, short-check.sh | n/a: absent from every gate image (G5) | - | - | - |

7. TASTEMAKER ENTRIES
   - `crate-profile` (`idiomatic.arch/crate`, distribution crates-io, tm-entries.md:608)
   - `idiomatic.arch/internal-package-allowlist` with `allowed-packages = ["idiomatic-sh-ryo-measure"]` (tm-entries.md:600)
   - `nu-hex-profile` (the `nu-hex` 0.4.0 entry, tm-entries.md 10d): the port `instruments` with its ten adapters, its `tools`
     modules, factory and fixtures, as the tree in item 1; tm-entries.md 10d lists the three spec changes this layout needs
     (the tm-steward's, not yours)
   - `instruments-composed-at-edge`: this crate is the one place a real tool type is defined (excluded from the rule's scope);
     only an edge's binary or a caller of `Linter::instrumented` names it (tm-entries.md:655)
   - `no-local-timing` (`client-at-adapter`): this crate is outside the rule's scope, as its description says: the entry's
     `include` globs name the engine crates only, and this is the one crate whose purpose is to read clocks (tm-entries.md 10b)
   - `test-only-features`: `idiomatic-sh-ryo-profile/fixtures` is listed (tm-entries.md 6a)

8. CHECKLIST: verify every line before you say done
   C = the contracts folder. "Script" lines are run from C.

   | # | Check | How you verify it for this crate | Who |
   |---|---|---|---|
   | A1 | api.txt has USE CASES, PORTS, FACTORIES, NO LONGER PUBLIC | api.txt section headers | Builder |
   | A2 | use cases are traits named for directories | n/a: no use case | - |
   | A3 | each port declared by its user | `InstrumentsPort` is declared here, beside its adapters; its supertrait `ryo_measure::Instruments` is measure's, which every user imports | Builder |
   | A4 | an implementer has everything public | `InstrumentsPort`, `MeterLines`, `MeterLine` and measure's types are public | Builder |
   | A5 | everything else private, reasons listed | api.txt NO LONGER PUBLIC; the `tools` modules and per-thread state private | Builder |
   | A6 | one factory per adapter, only edges call factories | one `factory::<dir>()` per adapter, named for its directory; callers are edges (`ryo-profile`, metered images, SDK user) | Builder |
   | A7 | built API equals api.txt | item 9 BUILDER listing-diff line prints nothing | Builder |
   | B1 | no public `Option` | `python3 checks/check-plain.py` prints nothing for profile | Builder |
   | B2 | no bare primitives | `MeterLine(pub Box<str>)`, `MeterLines(pub Vec<MeterLine>)`; check-plain.py | Builder |
   | B3 | one definition per concept | `MeterLines`/`MeterLine` defined only here; `python3 checks/check-types.py` | Builder |
   | B4 | enums list variants, structs fields | the build compiles against api.txt | Builder |
   | B5 | no layout word in a signature | read api.txt | Builder |
   | C1 | long-lived dependencies through `new` | n/a: no adapter takes a dependency; each holds only its tools' per-thread state | - |
   | C2 | no store in a method | `python3 checks/check-di.py` prints nothing for profile | Builder |
   | C3 | methods take only what they act on | `enter`/`leave`/`outcome` per the trait; `lines(&self)` | Builder |
   | C4 | injected types generic | n/a: nothing is injected into this crate; no type parameter anywhere | - |
   | C5 | `dyn` only where crossed once | no `dyn`: `grep -rn 'dyn ' src` prints nothing | Builder |
   | C6 | only edges name concrete implementations | engine crates never name it (`instruments-composed-at-edge`) | Integrator |
   | C7 | a fixture can implement the trait; a test drives fakes | `InstrumentsFake` implements `InstrumentsPort` and passes the contract (`fake_passes_the_contract`) | Builder |
   | D1 | spec matches namespace | outbound: `nu-hex` 0.4.0 (`nu-hex-profile`, tm-entries.md 10d) | Integrator |
   | D2 | files are concept dir + primitive | `python3 checks/check-files.py C` prints nothing for profile; tree equals item 1 (port: interface, types, factory, tools/<tool>/service.rs, adapters/<dir>/adapter.rs) | Builder |
   | D3 | one trait per concept, implemented in service.rs | the port's one trait `InstrumentsPort` in interface.rs, implemented in each `adapter.rs` and in `fake.rs` | Builder |
   | D4 | no long file, no catch-all name | small files | Builder |
   | D5 | imports only what directions allow | outbound imports domain: measure only; adapters import `tools`, never another adapter; sheet IMPORTS equals MAY IMPORT; `python3 checks/check-graph.py` | Builder |
   | E1 | no open tm-violations.md row | none (new crate) | Integrator |
   | E2 | `crate-profile` and spec entry exist | tm-entries.md:608; `nu-hex-profile` (tm-entries.md 10d) | Integrator |
   | E3 | rules with old paths re-listed | n/a: no old path | - |
   | E4 | new rules drafted | `instruments-composed-at-edge`, `no-local-timing` (tm-entries.md 10b) | Integrator |
   | F1 | each live gain names a listing item | n/a: no perf-gains row | - |
   | F2 | hot data stays in the store | n/a: holds no hot data | - |
   | F3 | allocation and crossing tests | n/a: touches no hot data | - |
   | F4 | PERF names cells, bar-cell rule, G1, improvements | Success table: G5, G6; G1/G3/bar cells n/a with reason; "none of its own" | Builder |
   | G1 | benchmarks reaching it still build | the `*_metered` images compose its adapters (benchmarks' brief) | Integrator |
   | G2 | gate stderr keys still produced | `InstrumentsRunCountersAdapter` prints build 139's clock keys in the measuring images (tests.tsv run_counters row) | Builder |
   | H1 | owns one thing | the real measuring tools | Builder |
   | H2 | each lever changeable here alone | n/a: no lever | - |
   | I1 | no open choice; DONE WHEN lines are commands | `python3 checks/check-workorders.py C` prints nothing for profile | Builder |
   | I2 | moves.tsv covers every file | `python3 checks/coverage.py` 0 failures; all rows new | Builder |
   | I3 | tests carried or explained; contract tests per adapter | no old test; one `contract::check` row per adapter and for the fake | Builder |
   | I4 | DONE WHEN commands run as written | item 9 | Builder |
   | I5 | contracts compile together | `python3 checks/stub-workspace.py` + cargo check 0/0 | Builder |
   | J1 | quoted signatures match | `python3 checks/check-quotes.py` | Builder |
   | J2 | ledger has no trait without a fate | `python3 checks/check-ledger.py` | Builder |
   | J3 | summary matches the listing | summary.md "The public API" against api.txt | Builder |
   | K1 | dataflow.dot nodes match the listing | the port and its ten factory functions in dataflow.dot | Integrator |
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
   | N1-N2 | wall and CPU time | n/a: no bench of its own; out of every default build | - |
   | N3 | phase clocks | `InstrumentsRunCountersAdapter` prints them under build 139's names in the measuring images (OWNS) | Builder (test), Integrator (images) |
   | N4-N5 | start-up, warm and one edit | n/a: owns neither | - |
   | N6 | CPU samples | n/a: absent from the run profile's images | - |
   | N7-N9 | per-point clock rows (off-CPU, call time, latency) | n/a: no point; `InstrumentsClockAdapter` writes these rows for other crates' points | - |
   | N10 | thread utilisation | n/a: runs no workers | - |
   | N11-N15 | start-up IR, instructions, inclusive, cache, branch by crate | n/a: absent from the gate images (G5); N12's `PRICE_BY_CRATE=1` applies only to lint, sdk, cli | - |
   | N16 | hardware counters | `InstrumentsHardwareAdapter` writes cycles and IPC, or `unsupported`; `observer_unsupported_is_recorded_not_numbered` | Builder |
   | N17-N21 | RSS, heap, allocator calls, bytes by crate | n/a: absent from the gate images | - |
   | N22-N24 | allocations vs N, cell crossings, retained bytes | n/a: not on the per-file path, touches no cell, keeps nothing | - |
   | N25-N27 | faults, switches, migrations | n/a: no bench of its own | - |
   | N28-N29 | system calls, file bytes by crate | n/a: absent from the gate images | - |
   | N30-N34 | store size, session, node counters, rows, outcomes | n/a: no point; `InstrumentsCountsAdapter` writes rows and outcomes for other crates | - |
   | N35-N36 | growth, micro-bench | n/a: BENCH none of its own | - |
   | N37 | rule compile times | n/a | - |
   | N38-N39 | binary size, compile time by crate | n/a: in no default image | - |
   | N40-N47 | each tool drives the crate's points | the tool itself lives here: one adapter per tool (clock, allocations, counts, trace, instructions, samples, heap snapshot, hardware), each with its contract test | Builder |
   | N48 | run counters through the trait only | `InstrumentsRunCountersAdapter` is an `Instruments` adapter; product and gate images pass `InstrumentsOff` | Builder |
   | N49 | the kit in every service | n/a: it is the kit's real tools, no service | - |
   | N50-N51 | typed points; no point in a loop | n/a: POINTS none | - |
   | N52 | swappable parts injected | each adapter is itself the swappable part an edge passes | Builder |
   | N53 | only edges pick tools | engine crates and the SDK never name it (`instruments-composed-at-edge`) | Integrator |
   | N54 | zero cost off | item 9 `nm` line (G5, G6) | Integrator |
   | N55 | per-step landing-gate line | n/a: no per-step point | - |
   | N56 | PROFILE item complete | item 4 PROFILE; `profiling.py static outbound/profile` prints nothing | Builder |
   | N57 | IMPORTS names measure | sheet IMPORTS measure; MAY IMPORT measure | Builder |
   | N58 | no withdrawn profiling design | `profiling.py static` | Builder |
   | N59 | appears in every per-crate measure | n/a: in no measured default image | - |

   Grouped rows count each line: N1-N2 (2), N4-N5 (2), N7-N9 (3), N11-N15 (5), N17-N21 (5), N22-N24 (3), N25-N27 (3),
   N28-N29 (2), N30-N34 (5), N35-N36 (2), N38-N39 (2), N40-N47 (8), N50-N51 (2).

9. DONE WHEN (C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts):
   BUILDER (in your worktree, against the generated stubs, BUILD.md step 3; these and only these finish the bead):
      RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-profile --all-targets --all-features --offline   exits 0 with no warning
      cargo public-api -p idiomatic-sh-ryo-profile --features fixtures -sss > /tmp/ryo_profile.api && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_profile /tmp/ryo_profile.api /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/outbound/profile/api.txt   prints nothing
      cargo test -p idiomatic-sh-ryo-profile --no-fail-fast   every test that reaches no generated stub body passes, none ignored; each test that fails panics at a stub's `todo!()` (a path under the stub workspace), and build-notes.md lists it by name as STUB-GAP
      cargo metadata --format-version 1 --no-deps --manifest-path crates/ryo/crates/outbound/idiomatic-sh-ryo-profile/Cargo.toml | python3 -c 'import json,sys; print([p["features"] for p in json.load(sys.stdin)["packages"] if p["name"]=="idiomatic-sh-ryo-profile"][0])'   prints {'fixtures': []} (the test-only feature, nothing else)
   INTEGRATOR (bead .26 runs these when the crate joins; not yours):
      cargo test -p idiomatic-sh-ryo-profile   passes: the 12 rows of tests.tsv, none ignored
      cargo tree -p idiomatic-sh-ryo-profile --edges normal --depth 1 | grep -c 'idiomatic-sh-ryo-' | grep -qx 1   exits 0 (measure is the one Ryo dependency)
      nm --defined-only "$OUTDIR"/tm "$OUTDIR"/vec "$OUTDIR"/vec_ts "$OUTDIR"/vec_rust "$OUTDIR"/ryo | grep -cE 'ryo_profile|idiomatic_sh_ryo_profile|profile_tools|InstrumentsOnAdapter|InstrumentsPort|InstrumentsClockAdapter|InstrumentsRunCountersAdapter|RecordingInstruments'   prints 0 (G5, G6; OUTDIR is the image directory of `one-engine/scripts/build.sh REV OUTDIR`, gate-nocopy.md:26)
      tm check crates/ryo   passes crate-profile, nu-hex-profile (once the three spec changes of tm-entries.md 10d are released), instruments-composed-at-edge, no-local-timing and test-only-features with no new violation
      python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py static outbound/profile   prints nothing

10. DO NOT
   - Depend on any Ryo crate but measure.
   - Add a cargo feature other than the test-only `fixtures`, an environment read or a runtime tool list.
   - Add a point, make an adapter public, let one adapter hold another, add an `application/` layer, or write a tool's
     measuring code twice (it lives once, in `tools/<tool>/service.rs`).
   - Let an engine crate, the SDK or the `ryo` binary depend on this crate.
   - Publish an adapter without its `contract::check` test, or keep per-thread state in a `static` or a `thread_local!`.
   - Put the out-of-process observer runner here (it stays in tools/profile_tools).
   - Touch any file outside this crate's folder and its build-notes.md; never edit a contracts page (write fixes in build-notes.md).

Decided (profiling.md O9, O10; the one-trait design): the product and every gate image pass `InstrumentsOff` and never link this
crate; a caller who wants measuring opts in by passing one of these adapters.
