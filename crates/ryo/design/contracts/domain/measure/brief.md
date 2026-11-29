# Build domain/measure

BEAD: ryo-fmx3.1.13.23.5.3            WORKTREE: /workspaces/ryo-build/measure
CRATE: crates/ryo/crates/domain/idiomatic-sh-ryo-measure      (package idiomatic-sh-ryo-measure, library ryo_measure)

C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts (evidence repository). Your files: C/domain/measure/{api.txt, moves.tsv, tests.tsv, sheet.md}.

## What you are building

A new crate at the bottom of the domain layer that holds the contract of measuring at points, and nothing else.
It has one trait, `Instruments` (`enter`, `leave`, `outcome`), its newtypes (`PointName`, `RowsIn`, `RowsOut`, `OutcomeName`,
`Unmeasured`) and one Off, `InstrumentsOff`: zero-sized, every method empty, the default every composition passes (the product,
every gate image, `Linter::new`, the `ryo` binary). Every measuring service in every other crate takes `I: Instruments` through
its `new`; every real tool is an adapter of the same trait in `ryo_profile` (outbound/profile), passed in by an edge.
It also holds the one std-only counting allocator (every crate's allocation tests and the metered images install it) and,
behind the test-only `fixtures` feature, the test double `RecordingInstruments` and the contract checks.
It imports nothing, not even an outside crate. It has no points of its own.

## Success: the crate passes when every row holds

| Criterion | Measure | Pass | Checked by | When |
|---|---|---|---|---|
| Compiles clean | `RUSTFLAGS=-Dwarnings cargo check --all-targets --all-features` | exits 0, no warning | Builder | item 9 BUILDER |
| Public interface equals api.txt | `cargo public-api` + `checks/listing-diff.py` | prints nothing (84 public lines) | Builder | item 9 BUILDER |
| Every tests.tsv test passes | `cargo test --features fixtures` | the 10 rows pass, none ignored | Builder (stub-free ones), Integrator (all) | item 9 |
| Checklist A-N all PASS | item 8 | every line PASS or n/a with its reason | Builder + Integrator | before done |
| Findings identical to build 139 | n/a: the crate makes no finding; with `InstrumentsOff` every caller runs build 139's code path | - | - | - |
| G1 instructions in every crate, with `InstrumentsOff` composed | Callgrind exclusive Ir per crate, `PRICE_BY_CRATE=1 price-root-split.py`, median of 3 passes | no crate of at least 1% of build 139's total, and no program total, more than **+0.2%** against build 139, on fastapi, dagster, hono, ripgrep, root (gate-nocopy.md:13; gate-outcome.md:30-31). This is the crate's whole purpose: Off costs nothing | Integrator | item 9 INTEGRATOR |
| G3 allocator calls (program total) | `price-malloc-calls.py` | no workload more than build 139's count **+0.5%** (gate-nocopy.md:15; gate-outcome.md:62). `InstrumentsOff` allocates nothing | Integrator | item 9 INTEGRATOR |
| G4 and G5: no test-only code and no real tool in a release image | `nm --defined-only` over `tm`, `vec`, `vec_ts`, `vec_rust` and the release `ryo` | 0 symbols matching `profile_tools`, `ryo_profile`, `RunCounterInstruments`, `RecordingInstruments`, `CountingAllocator` (gate-nocopy.md:16-17; gate-outcome.md:35-36) | Integrator | item 9 INTEGRATOR |
| Bar-table cells | every cell of gate-outcome.md's table (gate-outcome.md:167-232), each gate image composing `InstrumentsOff` | no cell worse than build 139 beyond that cell's measured noise floor: `median(new) <= median(b139) x (1 + NF)`, build 139 re-measured in the same window, medians of three passes, NF from nf139 (gate-outcome.md:40-44, :45-56) | Integrator (bead .27, the gate) | gate |
| Off costs what nothing costs | `benches/performance.rs` | `off_probe` equals `bare_probe` (under Callgrind, Ir equal; sheet.md:193-197) | Integrator | item 9 INTEGRATOR |
| Per-step seams | n/a: no point of its own, so no landing-gate line | - | - | - |
| Expected improvements | none of its own (gate-outcome.md: it must not cost) | - | - | - |

## Before you start

- Read: api.txt (the interface you must produce, 84 public lines), sheet.md section 0 (the design now), section 5 (each listed
  item), section 8 (benchmarks) and section 9 (checks), BUILD.md step 3.
- Your dependencies are the generated stubs (BUILD.md step 3), but this crate imports no Ryo crate and no outside crate.
  Dev-dependencies: divan =0.1.21 (build 139's workspace version), the crate itself with `fixtures`.

1. CREATE THE CRATE
   Cargo.toml: package idiomatic-sh-ryo-measure, lib ryo_measure. No `[dependencies]` at all (Tastemaker `measure-is-pure`).
   `[dev-dependencies]`: divan =0.1.21, idiomatic-sh-ryo-measure with `features = ["fixtures"]`.
   `[features]`: `fixtures = []` (test-only), nothing else. `[[bench]] name = "performance", harness = false`.
   As its own workspace root in your worktree: an empty `[workspace]` table, build 139's lock beside it (BUILD.md step 3).
   The tree to create:
   ```
   idiomatic-sh-ryo-measure/
   ├── Cargo.toml
   ├── benches/performance.rs
   ├── tests/
   │   ├── allocation.rs
   │   ├── listing.rs
   │   └── tastemaker.rs
   └── src/
       ├── lib.rs
       ├── instruments.rs
       ├── instruments/
       │   ├── interface.rs
       │   ├── service.rs
       │   ├── service_test.rs
       │   └── types.rs
       ├── allocations.rs
       ├── allocations/
       │   ├── types.rs
       │   ├── counting_allocator.rs
       │   └── counting_allocator/
       │       ├── value.rs
       │       └── value_test.rs
       ├── fixtures.rs
       └── fixtures/
           ├── contract.rs
           ├── recording_instruments.rs
           └── recording_instruments/
               ├── service.rs
               ├── service_test.rs
               └── types.rs
   ```

2. MOVE THE CODE (moves.tsv, 18 rows)
   Every row is `new`: no build 139 file moves into this crate. Count per kind: new 18; path-only 0, signature 0, rewritten 0,
   restored-main 0, from-branch 0 (sum 18).

   | Concept | Destination (under the crate) | Kind | What it holds |
   |---|---|---|---|
   | crate | Cargo.toml | new | as item 1 |
   | crate | src/lib.rs | new | mod lines (instruments, allocations, fixtures behind `fixtures`) and flat re-exports of every listed item (`ryo_measure::Instruments`, ..) |
   | instruments | src/instruments.rs | new | `pub mod interface; pub mod service; pub mod types;` and `#[cfg(test)] mod service_test;` |
   | instruments | src/instruments/interface.rs | new | `pub trait Instruments: Clone + Send + Sync { type Start; fn enter(&self, PointName) -> Self::Start; fn leave(&self, Self::Start, RowsIn, RowsOut); fn outcome(&self, PointName, OutcomeName); }` |
   | instruments | src/instruments/service.rs | new | `InstrumentsOff`: zero-sized, `impl Instruments`, every method an empty `#[inline]` fn, `const fn new` |
   | instruments | src/instruments/types.rs | new | `PointName`, `RowsIn`, `RowsOut`, `OutcomeName`, `Unmeasured` |
   | instruments | src/instruments/service_test.rs | new | `InstrumentsOff` zero-sized, passes `tool_contract`; the contract checks over `RecordingInstruments` |
   | allocations | src/allocations.rs | new | `pub mod types; pub mod counting_allocator;` |
   | allocations | src/allocations/types.rs | new | `AllocationCounts`, `AllocationCalls`, `AllocationBytes` |
   | allocations | src/allocations/counting_allocator.rs | new | mod lines: value, value_test |
   | allocations | src/allocations/counting_allocator/value.rs | new | `CountingAllocator`: the crate's one `unsafe impl GlobalAlloc`, std only |
   | allocations | src/allocations/counting_allocator/value_test.rs | new | the allocator value's unit test (`counting_allocator_counts_direct_calls`) |
   | fixtures | src/fixtures.rs | new | mod lines behind `fixtures`: recording_instruments, contract |
   | fixtures | src/fixtures/recording_instruments.rs | new | mod lines: service, types (and `#[cfg(test)] mod service_test;`) |
   | fixtures | src/fixtures/recording_instruments/service.rs | new | `RecordingInstruments`: records every enter, leave and outcome; `enters` counts a point's enters |
   | fixtures | src/fixtures/recording_instruments/types.rs | new | `RecordedEvents`, `RecordedEvent`, `EnterCount` |
   | fixtures | src/fixtures/contract.rs | new | `reports_every_point`, `tool_contract` |
   | bench | benches/performance.rs | new | divan: `bare_probe`, `off_probe`, `off_outcome`, `recording_probe` at N and 4N |

   Also create (named by tests.tsv, not separate moves rows): `src/fixtures/recording_instruments/service_test.rs`,
   `tests/allocation.rs`, `tests/listing.rs`, `tests/tastemaker.rs`.

   LEFT BEHIND:
   - build 139's dormant step ledger `ryo_values::profile` (`values/src/profile.rs`): not moved here. Its `configure` is called
     nowhere at build 139, so it never ran; it is dropped (mechanisms.md M46), its columns come back as METER rows of
     `ryo_profile`'s adapters, its 48 call sites are where the crates' first points go. domain/operators leaves it behind.
   - The per-tool design is not built: no `src/instruments/kit*`, no `src/{clock, counts, trace, instructions, samples, heap,
     hardware, run_counters}/`, no `src/allocations/{interface,service}.rs`, no `src/fixtures/ticking_run_counters*`.

3. MATCH THE PUBLIC INTERFACE (api.txt, 84 lines)
   USE CASES (36 lines): the trait `Instruments` (`Start`, `enter`, `leave`, `outcome`); `PointName`, `RowsIn`, `RowsOut`,
   `OutcomeName`, `Unmeasured` with their derived impls.
   PORTS (0 lines): none. `Instruments` is the one contract; `ryo_profile`'s adapters implement it.
   FACTORIES (48 lines): `InstrumentsOff` (unit struct, `[derives: Clone, Copy, Debug, Default]`, `const fn new`, its
   `impl Instruments` with `Start = Unmeasured`); `CountingAllocator<A>` (`new(A)` const where `A: Copy`, `counts`, its
   `unsafe impl GlobalAlloc`) with `AllocationCounts`, `AllocationCalls`, `AllocationBytes`; behind `fixtures`:
   `RecordingInstruments` (`new`, `events`, `enters`, `impl Instruments` with `Start = PointName`), `RecordedEvents`,
   `RecordedEvent::{Entered, Left, Answered}`, `EnterCount`, `reports_every_point`, `tool_contract`.
   `enter`, `leave`, `outcome` of `InstrumentsOff` are `#[inline]` and empty; `InstrumentsOff` has no field.
   Must NOT be public (api.txt NO LONGER PUBLIC): the nine tool traits and their Offs, `Kit`, `KitStart`, `AllOff`, the
   `with_<tool>` builders, the per-tool getters on `Instruments`, `lines`/`MeterLines`/`MeterLine` (ryo_profile's now),
   `ThreadCpu`, `RecordingCounts`, `RecordingKit`, `TickingRunCounters`. The generated listing must equal api.txt.

4. DEPENDENCY INJECTION AND NO FLAGS
   a) Constructors and factories:

   | Constructor / factory | What it is handed | Who calls it |
   |---|---|---|
   | `InstrumentsOff::new()` | nothing (zero-sized) | every default composition: the edges (`Linter::new`, the `ryo` binary, every gate image's `main`), every crate's bench (`new(.., InstrumentsOff::new())`) and tests |
   | `CountingAllocator::new(System)` | the inner allocator `A: GlobalAlloc + Copy` | a `#[global_allocator]` static in the `*_metered` images and in every engine crate's allocation test |
   | `RecordingInstruments::new()` (fixtures) | nothing | tests only: every crate's `<crate>_enters_every_point` |

   `Instruments` is generic everywhere: its `Start` is an associated type, so `dyn Instruments` cannot be named. Do not make
   it object-safe.
   b) This crate must NEVER build or reach for: a clock, a profiler client, a tracing span, a thread CPU read, a file, an
      environment variable, a global or static other than the user's own `#[global_allocator]` static of `CountingAllocator`,
      any Ryo crate, any outside crate. Real tools are `ryo_profile` adapters, composed only by an edge.
   c) NO CONFIG FLAGS: no cargo feature except the test-only `fixtures`; no environment read; no mode or boolean argument;
      no cfg switch except `cfg(test)` module lines and `cfg(feature = "fixtures")` on the fixtures module. What is measured is
      decided only by which adapter an edge passes to `new`. Build 139 flags this replaces: the ledger's `configure` file
      switch (`ryo_values::profile`, dormant), operators' `profile` cargo feature (gone), the `RYO_INSTRUMENTS` tool list (gone);
      flags-audit.md F1-F17 touch no measure code (flags-audit.md section 3 keeps `fixtures`: a test double, no behaviour).
      Swappable parts it offers: every `Instruments` adapter (`InstrumentsOff`, `RecordingInstruments`, ryo_profile's ten).
   d) Measuring: this crate defines the trait and its Off; it has no service that does measured work, so it takes no
      instruments and has no points. Nothing here runs per cell, row, element or token. The item below is the form
      checks/profiling.py reads.

   4. PROFILE (item 4 d)
   TAKES INSTRUMENTS: none: this crate defines the trait and its Off; it has no service that does measured work.
   POINTS: none.
   NOT MEASURED AT A POINT: none.
   SWAPPABLE PARTS: none.
   OWNS: none.
   BENCH: benches/performance.rs (divan, harness = false): bare_probe, off_probe, off_outcome, recording_probe at N and 4N,
          printing ns-per-element, ns-per-element-4n, growth-percent; off_probe must equal bare_probe.
   MAY IMPORT: none (no Ryo crate, no outside crate; dev: divan, the crate itself with `fixtures`).
   DONE WHEN:
   cargo bench -p idiomatic-sh-ryo-measure --bench performance -- --sample-count 3   exits 0 and prints the three growth measures
   benchmark-collector profile crate:ryo_measure --by-crate --observers all --out /tmp/ryo_measure-profile   exits 0 and writes /tmp/ryo_measure-profile/by-crate.json
   python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py static domain/measure && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py outputs /tmp/ryo_measure-profile --crate ryo_measure   prints nothing

5. WRITE THE TESTS (tests.tsv, 10 rows)
   carried 0, restated 0, new 10. No build 139 test exists for this crate.

   | Proves | Test | File |
   |---|---|---|
   | Off is free | `instruments_off_is_zero_sized`: `size_of::<InstrumentsOff>() == 0` and `size_of::<Unmeasured>() == 0` | src/instruments/service_test.rs |
   | Off keeps the contract | `instruments_off_passes_the_tool_contract`: `tool_contract(InstrumentsOff::new())`, enter and leave balanced over nested and threaded points, `outcome` accepted anywhere | src/instruments/service_test.rs |
   | The recorder | `recording_instruments_records_in_order`: every enter, leave (with rows) and outcome in call order, across clones | src/fixtures/recording_instruments/service_test.rs |
   | The recorder | `recording_instruments_counts_enters_per_point`: `enters(point)` answers the count | src/fixtures/recording_instruments/service_test.rs |
   | The contract checks fail where they must | `reports_every_point_fails_on_an_unentered_point` | src/fixtures/recording_instruments/service_test.rs |
   | The contract checks fail where they must | `reports_every_point_fails_on_an_unbalanced_enter` | src/fixtures/recording_instruments/service_test.rs |
   | The allocator counts | `counting_allocator_counts_calls_and_bytes`: installed as `#[global_allocator]`, one `Vec::with_capacity(64)` counts one call and 64 bytes on the calling thread | tests/allocation.rs |
   | The allocator counts | `counting_allocator_counts_direct_calls`: called directly, one `alloc` of 64 bytes counts one call and 64 bytes; `dealloc` leaves the counts | src/allocations/counting_allocator/value_test.rs |
   | The listing | `listing_matches`: the built public API equals api.txt (listing-diff.py) | tests/listing.rs |
   | Tastemaker | `tastemaker_rules_hold`: `crate-measure`, `domain-measure`, `measure-is-pure` hold; planted: a `cpu-time` dependency is a `measure-is-pure` finding. (tests.tsv also names `every-tool-has-off`; that rule is retired, so its planted case is not written) | tests/tastemaker.rs |

6. HOLD THE PERFORMANCE

   | Perf gain it carries | Where it lives in this crate | What in the interface it depends on |
   |---|---|---|
   | none (sheet.md section 7; no perf-gains.tsv row). It must cost nothing: `InstrumentsOff` compiles away | src/instruments/service.rs | `InstrumentsOff` zero-sized, `Start = Unmeasured` zero-sized, methods `#[inline]` and empty; callers generic over `I: Instruments`, never `dyn` |

   Mechanisms it must not change: none of mechanisms.md belongs to it. M46 (the ledger) is SUPERSEDED: dropped, not moved.
   How each perf criterion is measured:

   | Criterion | Command and workload | Who |
   |---|---|---|
   | G1 per crate and total | price-line-run.py then `PRICE_BY_CRATE=1 price-root-split.py` on fastapi, dagster, hono, ripgrep, root (item 9) | Integrator |
   | G3 allocator calls | `price-malloc-calls.py <tag> <project>` on the same five (item 9) | Integrator |
   | G4, G5 | `nm --defined-only` over the four gate images and `ryo` (item 9) | Integrator |
   | Bar cells | gate-window.py and gate-compare.py (gate-outcome.md:76-79) | Integrator (bead .27) |
   | Off equals bare | `cargo bench --bench performance` (item 4 PROFILE) | Integrator |

6b. THE BENCHMARKS THAT PROVE IT

   | Benchmark | What it proves for this crate | Command | Pass | Who |
   |---|---|---|---|---|
   | `benches/performance.rs` (divan; Asymptote `performance/measure`) | `off_probe`, `off_outcome` cost what `bare_probe` costs; `recording_probe` growth at N and 4N | `cargo bench -p idiomatic-sh-ryo-measure --bench performance -- --sample-count 3` | exits 0, prints ns-per-element, ns-per-element-4n, growth-percent; `off_probe` equals `bare_probe` (sheet.md:193-197) | Integrator |
   | price-line instructions by crate | `InstrumentsOff` adds no instruction in any crate | item 9 price-line-run.py and price-root-split.py lines | every `CRATE` line within +0.2%, no BREACH (gate-nocopy.md:13, :32-60) | Integrator |
   | allocator calls | Off allocates nothing | item 9 price-malloc-calls.py line | exit 0 on each (gate-nocopy.md:15, :94) | Integrator |
   | allocation tests | the counting allocator counts | `cargo test -p idiomatic-sh-ryo-measure --features fixtures` (`counting_allocator_*`) | passes | Builder |
   | bar-table windows (window-nine, quiet-nine, startup-nine, window-warm) | every cell holds with `InstrumentsOff` in every gate image | gate-window.py gate, gate-compare.py (gate-outcome.md:76-79) | exit 0 (gate-outcome.md:40-44) | Integrator (bead .27) |
   | linter parity benches, short-check.sh | n/a: the crate affects no finding | - | - | - |

7. TASTEMAKER ENTRIES
   - `crate-measure` (`idiomatic.arch/crate`, tm-entries.md:646)
   - `domain-measure` (`idiomatic.arch/domain`, tm-entries.md:647)
   - `idiomatic.arch/internal-package-allowlist` with `allowed-packages = []` (tm-entries.md:648)
   - workspace rule `measure-is-pure` (tm-entries.md:656)
   - `test-only-features` lists `idiomatic-sh-ryo-measure/fixtures` (tm-entries.md:391)
   - `every-tool-has-off` is retired (one Off for the one trait): no check runs it
   - the workspace rules `service-takes-instruments` (excludes this crate), `instruments-composed-at-edge`, `no-local-timing` keep their meaning (tm-entries.md:654-658)

8. CHECKLIST: verify every line before you say done
   C = the contracts folder. "Script" lines are run from C. Reasons from recheck/domain-measure.md, read with the one-trait design.

   | # | Check | How you verify it for this crate | Who |
   |---|---|---|---|
   | A1 | api.txt has USE CASES, PORTS, FACTORIES, NO LONGER PUBLIC | api.txt section headers | Builder |
   | A2 | each use case one trait named for its directory | `Instruments` in `instruments/` | Builder |
   | A3 | each port declared by its user | n/a: no port | - |
   | A4 | an implementer has everything public | `ryo_profile`'s adapters need only `Instruments`, `PointName`, `RowsIn`, `RowsOut`, `OutcomeName` (all listed) | Builder |
   | A5 | everything else private, reasons listed | api.txt NO LONGER PUBLIC | Builder |
   | A6 | one factory per adapter, only edges call factories | `InstrumentsOff::new` the one factory; edges and tests call it | Builder |
   | A7 | built API equals api.txt | item 9 BUILDER listing-diff line prints nothing | Builder |
   | B1 | no public `Option` | `leave` takes rows, no `Option`; `python3 checks/check-plain.py` prints nothing for measure | Builder |
   | B2 | no bare primitives | every number and text a newtype (`RowsIn(pub u64)`, `PointName(pub &'static str)`); check-plain.py | Builder |
   | B3 | one definition per concept | `python3 checks/check-types.py` prints nothing for measure | Builder |
   | B4 | enums list variants, structs fields | the build compiles against api.txt | Builder |
   | B5 | no layout word in a signature | read api.txt | Builder |
   | C1 | long-lived dependencies through `new` | n/a: no service with collaborators | - |
   | C2 | no store in a method | `python3 checks/check-di.py` prints nothing for measure | Builder |
   | C3 | methods take only what they act on | `enter`/`leave`/`outcome` take the point and the rows | Builder |
   | C4 | injected types generic, one environment trait past three | n/a: no service holds dependencies | - |
   | C5 | `dyn` only where crossed once | no `dyn` anywhere: `grep -rn 'dyn ' src` prints nothing | Builder |
   | C6 | only edges name concrete implementations | names no real tool | Builder |
   | C7 | a fixture implements the use case in a few lines | `RecordingInstruments`; tests.tsv rows 3-6 | Builder |
   | D1 | spec matches namespace | `domain-measure` uses `idiomatic.arch/domain` (tm-entries.md:647) | Integrator |
   | D2 | files are concept dir + primitive | `python3 checks/check-files.py C` prints nothing for measure; your tree equals item 1 | Builder |
   | D3 | one trait per concept in interface.rs, no I/O | `instruments/interface.rs`, Off in `service.rs`, no I/O | Builder |
   | D4 | no long file, no catch-all name | small files, none named common/utils/shared/helpers | Builder |
   | D5 | imports only what directions allow | no `[dependencies]`; sheet IMPORTS none equals MAY IMPORT none; `python3 checks/check-graph.py` | Builder |
   | E1 | no open tm-violations.md row | none (a new crate) | Integrator |
   | E2 | `crate-measure` and spec entry exist | tm-entries.md:646-647 | Integrator |
   | E3 | rules with old paths re-listed | n/a: no old path | - |
   | E4 | new rules drafted | `measure-is-pure`, `service-takes-instruments`, `instruments-composed-at-edge`, `no-local-timing` (tm-entries.md 10b) | Integrator |
   | F1 | each live gain names a listing item | n/a: no perf-gains row | - |
   | F2 | hot data stays in the store | n/a: holds no hot data | - |
   | F3 | allocation and crossing tests where hot data | n/a: touches no hot data | - |
   | F4 | PERF names gate cells, bar-cell rule, G1, improvements | the Success table and item 6 (G1, G3, G4, G5, bar cells, "none of its own") | Builder |
   | G1 | benchmarks reaching it still build | every bench passes `InstrumentsOff::new()` (benchmarks/sheet.md:358-359) | Integrator |
   | G2 | gate stderr keys still produced | n/a: produces no key; `RunCounterInstruments` in ryo_profile prints the clock keys | - |
   | H1 | owns one thing | the contract of measuring at points | Builder |
   | H2 | each lever changeable here alone | n/a: no lever | - |
   | I1 | no open choice; DONE WHEN lines are commands | `python3 checks/check-workorders.py C` prints nothing for measure | Builder |
   | I2 | moves.tsv covers every file | `python3 checks/coverage.py` 0 failures; all rows new | Builder |
   | I3 | tests carried or explained | no old test; `instruments_off_passes_the_tool_contract` runs the contract | Builder |
   | I4 | DONE WHEN commands run as written | item 9: each command with its result after it | Builder |
   | I5 | contracts compile together | `python3 checks/stub-workspace.py` + cargo check, 0 errors 0 warnings | Builder |
   | J1 | quoted signatures match | `python3 checks/check-quotes.py` | Builder |
   | J2 | ledger has no trait without a fate | `python3 checks/check-ledger.py` | Builder |
   | J3 | summary matches the listing | summary.md "The public API" against api.txt | Builder |
   | K1 | dataflow.dot nodes match the listing | `InstrumentsOff::new` has `builds` edges from the edges (dataflow.dot) | Integrator |
   | K2 | dataflow.py passes | `python3 checks/dataflow.py` 0 failures | Integrator |
   | K3 | composition probe type-checks | `cargo check -p idiomatic-sh-ryo-probe` 0/0 | Integrator |
   | L1 | no language concept | point names are `<crate>.<concept>.<point>`; `python3 checks/leaks.py` | Builder |
   | L2 | no rule or linter concept | leaks.py | Builder |
   | L3 | engine names nothing a language should declare | leaks.py | Builder |
   | L4 | benchmark packs not read | leaks.py; no dependency | Builder |
   | M1 | new semantic relations need no contract change | a semantic phase is a new point of its own crate | Builder |
   | M2 | nothing assumes the parser fills relations | n/a: nothing about relations | - |
   | M3 | repository-wide answers reachable | n/a: nothing per file | - |
   | M4 | an earlier phase could be added | points are per call, file, job or step, any phase | Builder |
   | M5 | nothing semantic folded | n/a: nothing semantic | - |
   | N1 | wall time | crate's profile reports `P1-wall` (item 4 PROFILE `outputs` line) | Integrator |
   | N2 | CPU time | `P2-cpu`, as N1 | Integrator |
   | N3 | phase clocks | n/a: produces no phase clock | - |
   | N4 | start-up | n/a: owns no start-up | - |
   | N5 | warm and one edit | n/a | - |
   | N6 | CPU samples | `P6-samples` in the crate's profile | Integrator |
   | N7 | off-CPU per point | n/a: no point | - |
   | N8 | call time per point | n/a: no point | - |
   | N9 | latency per point | n/a: no point | - |
   | N10 | thread utilisation | n/a: runs no workers | - |
   | N11 | start-up by crate | `P12-startup-ir` in the profile | Integrator |
   | N12 | instructions, G1 | item 9 `PRICE_BY_CRATE=1` loop | Integrator |
   | N13 | inclusive instructions | `P14-inclusive` in the profile | Integrator |
   | N14 | cache misses | `P15-cache-misses` | Integrator |
   | N15 | branch mispredictions | `P16-branch-misses` | Integrator |
   | N16 | hardware counters | cycles and IPC, or `unsupported` | Integrator |
   | N17 | peak RSS | `P18-peak-rss` | Integrator |
   | N18 | peak heap | `P19-peak-heap` | Integrator |
   | N19 | heap at peak by crate | `P20-heap-at-peak` | Integrator |
   | N20 | allocator calls, G3 | `P21-alloc-calls`; item 9 price-malloc-calls line | Integrator |
   | N21 | allocated bytes | `P22-alloc-bytes` | Integrator |
   | N22 | allocations independent of N | n/a: not on the per-file path | - |
   | N23 | cell crossings | n/a: touches no cell | - |
   | N24 | retained bytes | n/a: keeps nothing | - |
   | N25 | page faults | the profile reports minor and major faults | Integrator |
   | N26 | context switches | voluntary and involuntary | Integrator |
   | N27 | CPU migrations | migrations | Integrator |
   | N28 | system calls by crate | `P29-syscalls`: 0 (no I/O) | Integrator |
   | N29 | file bytes by crate | `P30-io-bytes`: 0 | Integrator |
   | N30 | kept-store size | n/a | - |
   | N31 | session counters | n/a: feeds no counter | - |
   | N32 | node counters | n/a | - |
   | N33 | rows in and out per point | n/a: no point; `leave` carries rows for every crate | - |
   | N34 | outcomes | n/a: no point; `outcome` is how every crate counts answers | - |
   | N35 | growth N and 4N | bench prints the three growth measures; `profiling.py static domain/measure` | Integrator |
   | N36 | micro-bench covers every method | `off_probe` (enter/leave), `off_outcome`, `recording_probe`, `bare_probe` | Builder writes, Integrator runs |
   | N37 | rule compile times | n/a: compiles no rules | - |
   | N38 | binary size by crate | `P39-binary-bytes` | Integrator |
   | N39 | compile time by crate | `P40-compile-s` | Integrator |
   | N40-N47 | each tool drives the crate's points | n/a: no point; each tool is a `ryo_profile` adapter of this trait | - |
   | N48 | run counters through the trait only | n/a here: `RunCounterInstruments` is a ryo_profile adapter; this crate offers the trait | - |
   | N49 | the kit in every service | n/a: defines the kit (excluded from `service-takes-instruments`) | - |
   | N50 | typed points | n/a: POINTS none | - |
   | N51 | no point per cell/row/element/token | n/a: no point | - |
   | N52 | swappable parts injected | the adapters are the swappable parts; SWAPPABLE PARTS none here | Builder |
   | N53 | only edges pick tools | names no real tool; recorder only under `fixtures` | Builder |
   | N54 | zero cost off | item 9 `nm` line (G4, G5) and `PRICE_BY_CRATE=1` loop (G1) | Integrator |
   | N55 | per-step landing-gate line | n/a: no per-step point | - |
   | N56 | PROFILE item complete | item 4 PROFILE; `profiling.py static domain/measure` prints nothing | Builder |
   | N57 | IMPORTS names measure | n/a: it is measure; IMPORTS none (profiling.py static) | - |
   | N58 | no withdrawn profiling design | `profiling.py static` | Builder |
   | N59 | appears in every per-crate measure | `profiling.py outputs /tmp/ryo_measure-profile --crate ryo_measure` prints nothing | Integrator |

   N40-N47 are eight lines (clock, allocations, counts, trace, instructions, samples, heap, hardware), each n/a for the same reason.

9. DONE WHEN (C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts):
   BUILDER (in your worktree, against the generated stubs, BUILD.md step 3; these and only these finish the bead):
      RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-measure --all-targets --all-features --offline   exits 0 with no warning
      cargo public-api -p idiomatic-sh-ryo-measure --features fixtures -sss > /tmp/ryo_measure.api && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_measure /tmp/ryo_measure.api   prints nothing
      cargo test -p idiomatic-sh-ryo-measure --features fixtures --no-fail-fast   every test that reaches no generated stub body passes, none ignored; each test that fails panics at a stub's `todo!()` (a path under the stub workspace), and build-notes.md lists it by name as STUB-GAP
   INTEGRATOR (bead .26 runs these when the crate joins; not yours):
      cargo test -p idiomatic-sh-ryo-measure --features fixtures   passes: the 10 rows of tests.tsv, none ignored
      cargo tree -p idiomatic-sh-ryo-measure --edges normal --depth 1 | grep -c -v '^idiomatic-sh-ryo-measure'   prints 0 (no dependency at all)
      tm check crates/ryo   passes crate-measure, domain-measure, measure-is-pure with no new violation
      nm --defined-only "$OUTDIR"/tm "$OUTDIR"/vec "$OUTDIR"/vec_ts "$OUTDIR"/vec_rust "$OUTDIR"/ryo | grep -cE 'profile_tools|ryo_profile|RunCounterInstruments|RecordingInstruments|CountingAllocator'   prints 0 (G4, G5; OUTDIR is the image directory of `one-engine/scripts/build.sh REV OUTDIR`, gate-nocopy.md:26)
      env PRICE_COMPARE_TAG="$(git rev-parse --short=9 HEAD)" python3 /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price-line-run.py "$(git rev-parse --short=9 HEAD)" "$OUTDIR" cg fastapi dagster hono ripgrep root   exits 0 and writes one-engine/runs/price-line/<tag>/<project>/{old,entry}/trace.cg (gate-nocopy.md:32)
      for p in fastapi dagster hono ripgrep root; do PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price-root-split.py "$(git rev-parse --short=9 HEAD)" || echo "BREACH $p"; done   prints every `CRATE <lib>` line within +0.2% of build 139 (G1 with `InstrumentsOff` composed) and no BREACH line
      for p in fastapi dagster hono ripgrep root; do python3 /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price-malloc-calls.py "$(git rev-parse --short=9 HEAD)" $p || echo "BREACH $p"; done   prints no BREACH line (G3, allocator calls no more than +0.5%)
      cargo bench -p idiomatic-sh-ryo-measure --bench performance -- --sample-count 3   exits 0 and prints the three growth measures
      benchmark-collector profile crate:ryo_measure --by-crate --observers all --out /tmp/ryo_measure-profile   exits 0 and writes /tmp/ryo_measure-profile/by-crate.json
      python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py static domain/measure && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py outputs /tmp/ryo_measure-profile --crate ryo_measure   prints nothing

10. DO NOT
   - Add a dependency of any kind (Ryo crate or outside crate).
   - Put a real tool (a clock, a profiler client, a thread CPU read) in this crate, inside or outside `fixtures`.
   - Give an Off a field or a body.
   - Add a second trait, a tool type or a kit.
   - Add an `Option` to `leave` or anywhere public.
   - Add a feature other than `fixtures`, an environment read or a mode argument.
   - Make `Instruments` object-safe for `dyn`.
   - Touch any file outside this crate's folder and its build-notes.md; never edit a contracts page (write fixes in build-notes.md).

Decided (DECISIONS.md 24.1, 24.2 as simplified): the tools are injected through every measuring service's `new`; the injected
thing is one adapter of the one trait `Instruments`, chosen by the edge; no nine-slot kit, no feature flag.
