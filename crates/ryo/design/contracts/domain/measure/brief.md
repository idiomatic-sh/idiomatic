# Build domain/measure

BEAD: ryo-fmx3.1.13.23.5.3            WORKTREE: /workspaces/ryo-build/measure
BRANCH: claude/ryo-tree-measure            PR BASE: claude/ryo-tree
CRATE: crates/ryo/crates/domain/idiomatic-sh-ryo-measure  (library ryo_measure)

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.5.3 | this build (the BEAD line above) | open |
| ryo-fmx3.1.13.23.4.171.4 | the spec this build follows (spec.md section 0) | open |
| none yet | any follow-up found while building (one per item in build-notes.md) | none |

## 1. Inputs

A new crate at the bottom of the domain layer that holds the contract of measuring at points, and nothing else: one
trait, `Instruments` (`enter`, `leave`, `outcome`; `Clone + Send + Sync + 'static`), its newtypes (`PointName`,
`RowsIn`, `RowsOut`, `OutcomeName`, `Unmeasured`) and one Off, `InstrumentsOff` (zero-sized, inline enter returns
Unmeasured and inline leave/outcome return unit, the
default every composition passes: the product, every plain gate image, `Linter::new`, the `ryo` binary). Every measuring
service in every other crate takes `I: Instruments` through its `new`; every real tool is an adapter of the same trait
in `ryo_profile` (outbound/profile), passed in by an edge. The crate holds no allocator
(allocation tests count with `dhat`, as build 139) and no `unsafe`. It imports nothing, not even an outside crate. It
has no points of its own.

Paths used below: C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts.

| File | What it gives you |
|---|---|
| spec.md | what the crate is: contract, requirements, behaviour, decisions |
| api.txt | the exact public interface (32 public lines) your built crate must equal |
| moves.tsv | manifest, README, source and bench inventory (22 rows); tests.tsv adds tests/listing.rs and tests/contract.rs |
| tests.tsv | every test that must pass (13 rows) |
| sheet.md | the evidence: section 0 (the design), section 8 (benchmarks), section 9 (checks) |
| fit.rs | the compile probes of the listing (the stub compile runs them) |
| ../../BUILD.md | the shared rules, the stubs (section 3 step 3), the lint settings, the PR stack |

| Dependency kind | Crates |
|---|---|
| Ryo crates imported | none |
| Outside crates | none (Tastemaker `measure-is-pure`) |
| Dev | divan =0.1.21 (build 139's workspace version) |

The crate is its own workspace root in your worktree: an empty `[workspace]` table and build 139's lock beside it
(BUILD.md step 3). Measure has no Ryo dependencies of either kind.

Decisions in force (spec.md section 10): the tools are injected through every measuring service's `new`; the injected
thing is one adapter of the one trait `Instruments`, picked by the edge; there is no kit and no feature flag; the trait
carries `'static` (decision 10); tests are private to measure (decision 11); allocation counts are `dhat`'s
(decision 4).

## 2. Success criteria

| ID | Criterion | Pass | Command | Who |
|---|---|---|---|---|
| S1 | compiles clean | exit 0, 0 warnings | `RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-measure --all-targets --all-features --offline` | Builder |
| S2 | public interface equals api.txt | empty listing diff and passing listing test (32 public lines) | `cargo public-api` and `listing-diff.py ryo_measure` and real-crate listing tests (B2) | Builder |
| S3 | every tests.tsv test passes | the 13 rows pass, none ignored | `cargo test -p idiomatic-sh-ryo-measure` (in the crate: `cargo test`) | Builder, Integrator |
| S4 | checklist A to N | every line PASS or `n/a` with its reason | section 4 | Builder, Integrator |
| S5 | findings identical to build 139 | n/a: the crate makes no finding; with `InstrumentsOff` every caller runs build 139's code path | n/a | n/a |
| S6 | G1 instructions in every crate, `InstrumentsOff` composed | no non-std crate of at least 1% of build 139's total, and no program total, more than +0.2% against build 139 on fastapi, dagster, hono, ripgrep, root (gate-nocopy.md:13; gate-outcome.md:30-31); this is the crate's whole purpose | `PRICE_BY_CRATE=1 price-root-split.py`, median of 3 passes (section 5) | Integrator |
| S7 | G3 allocator calls (program total) | no workload more than build 139's count +0.5% (gate-nocopy.md:15; gate-outcome.md:62); `InstrumentsOff` allocates nothing | `price-malloc-calls.py` (section 5) | Integrator |
| S8 | G4 and G5: no test-only code and no real tool in a release image | successful extraction and zero matches of both complete patterns on their respective binaries (gate-nocopy.md §§8.4–8.5) in `tm`, `vec`, `vec_ts`, `vec_rust` and the release `ryo` (gate-nocopy.md:16-17; gate-outcome.md:35-36) | `nm --defined-only` (section 5) | Integrator |
| S9 | bar-table cells | Judged relative cells: candidate median <= reference median × (1 + relative floor). Store: candidate median <= reference median + floor in bytes. Report informational cells. Use three paired passes in the same window. Every plain gate image composes `InstrumentsOff` | `gate-window.py`, `gate-compare.py` | Integrator (gate .27) |
| S10 | the Off costs what nothing costs | `off_probe`'s Callgrind instructions equal `bare_probe`'s (sheet.md section 8) | I11 (section 5) | Integrator |
| S11 | per-step seams | n/a: no point of its own, so no landing-gate line | n/a | n/a |
| S12 | expected improvements | n/a: none of its own (gate-outcome.md: it must not cost) | n/a | n/a |

## 3. Steps

1. CREATE THE CRATE

   Cargo.toml (package `idiomatic-sh-ryo-measure`, library `ryo_measure`):
   - no `[dependencies]` at all (Tastemaker `measure-is-pure`);
   - `[dev-dependencies]`: divan =0.1.21 and `idiomatic-sh-ryo-measure-test` (its own checks crate, run from
     tests/contract.rs; spec 5.5);
   - no Cargo features;
   - `[[bench]] name = "performance", harness = false`.

   Use the crate-readme template (name, purpose, usage, runnable Off span, instruments concept).
   In lib.rs set `#![doc = include_str!("../README.md")]` and declare the test-only cases module.

   Source tree:

   ```text
   idiomatic-sh-ryo-measure/
   ├── README.md                               # crate docs and runnable example
   ├── Cargo.toml                              # manifest: no dependencies (measure-is-pure); divan for benchmarks
   ├── benches/                                # benchmarks only, never in the product
   │   └── performance.rs                      # bare loop, Off span and Off outcome at N and 4N
   ├── tests/                                  # tests that need the built crate
   │   ├── contract.rs                         # ryo_measure_test::instruments_cases!(InstrumentsOff::new())
   │   └── listing.rs                          # the built public API equals api.txt
   └── src/                                    # the crate's code, one concept
       ├── cases.rs                            # shared test-only CASES runner support
       ├── lib.rs                              # mod line and the explicit crate-root exports in api.txt
       ├── instruments.rs                      # mod lines of instruments/
       └── instruments/                        # the measuring contract
           ├── point_name.rs  # mod value; #[cfg(test)] mod value_test;
           ├── point_name/{value.rs,value_test.rs}  # opaque value and cases
           ├── rows_in.rs  # mod value; #[cfg(test)] mod value_test;
           ├── rows_in/{value.rs,value_test.rs}  # opaque value and cases
           ├── rows_out.rs  # mod value; #[cfg(test)] mod value_test;
           ├── rows_out/{value.rs,value_test.rs}  # opaque value and cases
           ├── outcome_name.rs  # mod value; #[cfg(test)] mod value_test;
           ├── outcome_name/{value.rs,value_test.rs}  # opaque value and cases
           ├── interface.rs                    # the trait Instruments
           ├── service.rs                      # InstrumentsService, exported as InstrumentsOff; the one Off
           ├── service_test.rs                 # the Off is zero-sized and keeps the tool contract
           └── types.rs                        # PointName, RowsIn, RowsOut, OutcomeName, Unmeasured
   ```

2. MOVE THE CODE (moves.tsv, 22 rows)

   Every row is `new`: no build 139 file moves into this crate. Counts by kind: new 22; path-only 0, signature 0,
   rewritten 0, restored-main 0, from-branch 0.

   | Source (rev:path:lines) | Destination | Change | What changes |
   |---|---|---|---|
   | new | Cargo.toml | new | as item 1; `[lints] workspace = true` (`unsafe_code` forbid holds: no `unsafe` here) |
   | new | src/lib.rs | new | `pub mod instruments;` and the explicit crate-root exports in api.txt (`ryo_measure::Instruments`, ..) |
   | new | src/instruments.rs | new | `pub mod interface; pub mod service; pub mod types;` and `#[cfg(test)] mod service_test;` |
   | new | src/instruments/interface.rs | new | `pub trait Instruments: Clone + Send + Sync + 'static { type Start; fn enter(&self, PointName) -> Self::Start; fn leave(&self, Self::Start, RowsIn, RowsOut); fn outcome(&self, PointName, OutcomeName); }` |
   | new | src/instruments/service.rs | new | `InstrumentsService` aliased as `InstrumentsOff`: zero-sized, `impl Instruments`, inline enter returns Unmeasured and inline leave/outcome return unit, `const fn new` |
   | new | src/instruments/types.rs | new | `PointName`, `RowsIn`, `RowsOut`, `OutcomeName`, `Unmeasured` |
   | new | src/instruments/service_test.rs | new | `InstrumentsOff` zero-sized and a local mock's nested batch |
   | new | benches/performance.rs | new | divan: `bare_probe`, `off_probe`, `off_outcome` at N and 4N |

   The remaining moves rows place each opaque value and its round-trip cases in its own value directory.
   The test module `src/cases.rs` supplies the template Case, Word and run for CASES tables.
   Create `tests/listing.rs` and `tests/contract.rs` from their tests.tsv rows.

   Left behind:

   | File or range | Why |
   |---|---|
   | 2a207464c `crates/ryo/crates/values/src/profile.rs` (the step ledger `ryo_values::profile`) | its `configure` is called nowhere at build 139, so it never runs; it is dropped (mechanisms.md M46); its columns come back as METER rows of `ryo_profile`'s adapters; its 46 enter/leave call lines are where the crates' first points go; domain/operators leaves it behind |
   | the per-tool kit design | not built: no `src/instruments/kit*`, no `src/{clock, counts, trace, instructions, samples, heap, hardware, run_counters}/`, no `src/allocations/`, no counting allocator (allocation tests use `dhat`), no root `src/fixtures/`, no `ticking_run_counters` |

3. MATCH THE INTERFACE (api.txt, 32 lines)

   | Group | Count | What |
   |---|---|---|
   | USE CASES | 26 lines | the trait `Instruments` (`Clone + Send + Sync + 'static`; `Start`, `enter`, `leave`, `outcome`); `PointName`, `RowsIn`, `RowsOut`, `OutcomeName`, `Unmeasured` with their derived impls |
   | PORTS | 0 lines | none: `Instruments` is the one contract; `ryo_profile`'s adapters implement it |
   | FACTORIES | 6 lines | public Off service, alias and constructor, its Instruments implementation and Start |

   InstrumentsService is exported as InstrumentsOff here and at root; inline enter returns Unmeasured and inline
   leave/outcome return unit; `InstrumentsOff` has no field. Must not be
   public (api.txt `# NO LONGER PUBLIC`): the nine tool traits and their Offs, `Kit`, `KitStart`, `AllOff`, the
   `with_<tool>` builders, the per-tool getters on `Instruments`, `lines`/`MeterLines`/`MeterLine` (`ryo_profile`'s),
   `ThreadCpu`, `RecordingCounts`, `RecordingKit`, `TickingRunCounters`. The generated listing must equal api.txt.

4. WIRE ITS DEPENDENCIES

   | Constructor | Takes | Composed by |
   |---|---|---|
   | `InstrumentsOff::new()` | nothing (zero-sized) | every default composition: the edges (`Linter::new`, the `ryo` binary, every plain gate image's `main`), plain engine benches and tests |

   `Instruments` is generic everywhere: its `Clone` supertrait (which requires `Sized`) makes it not object-safe, so
   `dyn Instruments` cannot be named. Do not make it object-safe. It is `'static`, so no caller writes `I: 'static`.

   Never built by the crate itself: a clock, a profiler client, a tracing span, a thread CPU read, a file, an
   environment variable, a global or static, an allocator, any Ryo crate, any outside crate. Real tools are
   `ryo_profile` adapters, composed only by an edge; allocation counts are `dhat`'s, in each allocation test's binary.

   No cargo features, environment reads or mode arguments. Private test modules use cfg(test). What is measured is
   the adapter an edge passes to `new`. Build 139 switches this replaces: the ledger's `configure` file switch
   (`ryo_values::profile`, dormant); main's node counters switched on by a listening subscriber (`count_nodes`), by the
   counts adapter at operators' points; the sdk's `bench-hooks` feature, by the run-counters adapter in the measuring
   images; `VEC_STEP_TIME`, by the clock adapter at `operators.kernel.<word>` (spec.md section 9). The swappable parts
   it offers are every `Instruments` adapter (`InstrumentsOff`, `ryo_profile`'s ten).

   The public factories in `ryo_profile::outbound::instruments::factory` build the real tools. In `tools/profiler`,
   `ryo-profile` can pass `factory::on(trace_file)` for clock, counts, trace, hardware and run counters. Instructions
   and samples use their individual factories with external observers. Hardware reads the PMU or reports unsupported.
   The sibling binary `ryo-profile-alloc` selects `factory::allocations()` or `factory::heap_snapshot()`.
   The edge prints the rows returned by `lines()` and the separate clock record returned by `clocks()` on a run-clock
   adapter. The live session report belongs to lint. See outbound/profile/spec.md section 10 for the package and tools.

   Measuring: this crate defines the trait and its Off; it has no service that does measured work, so it takes no
   instruments and has no points. Nothing here runs per cell, row, element or token.

5. WRITE THE TESTS (tests.tsv, 13 rows): carried 0, restated 0, new 13. No build 139 test exists for this crate.

   The two Off rows are named CASES entries in one succeeds runner calling run with Word::Succeeds.
   The four value_test.rs files each run their named round-trip case from tests.tsv.

   | Test | Proves | carried / restated / new |
   |---|---|---|
   | `succeeds [zero_sized]` (src/instruments/service_test.rs) | `size_of::<InstrumentsOff>() == 0` and `size_of::<Unmeasured>() == 0` | new |
   | `nested_points_close_innermost_first_on_each_worker`, `enter_returns_its_start_without_failing`, `leave_accepts_zero_rows`, `outcome_counts_one_answer_at_a_point`, `a_clone_measures_on_another_thread` (the checks crate's src/lib.rs, spec 5.5) | the trait's promises, checked on any implementation | new |
   | `off_passes_the_instruments_cases` (tests/contract.rs) | `ryo_measure_test::instruments_cases!(InstrumentsOff::new())` passes | new |
   | succeeds [local_nested_batch] | a private mock sees the nested worker counts, outcomes and one enter per batch at N and 4N | new |
   | `listing_matches` (tests/listing.rs) | the built paths, signatures and bounds match (B2) | new |

   Build the checks crate beside this one (spec 5.5): `crates/ryo/crates/domain/idiomatic-sh-ryo-measure-test`,
   package idiomatic-sh-ryo-measure-test, library `ryo_measure_test`, `publish = false`, `[dependencies]`
   idiomatic-sh-ryo-measure only, no features. It exports one `pub fn` per promise of the table in spec 5.5, generic
   over `I: Instruments`, and the macro `ryo_measure_test::instruments_cases!(<make>)`, which expands to one `#[test]`
   per check. It exports no fake, mock or recorder and checks promises only. Measure runs it on its own Off from
   tests/contract.rs; `ryo_profile` runs it on each adapter.

6. PROFILE
   TAKES INSTRUMENTS: none: this crate defines the trait and its Off; it has no service that does measured work.
   POINTS: none.
   NOT MEASURED AT A POINT: none.
   SWAPPABLE PARTS: none.
   OWNS: none.
   BENCH: benches/performance.rs runs bare_probe, off_probe and off_outcome at N and 4N.
   Print ns-per-element, ns-per-element-4n and growth-percent.
   I11 checks equal bare and Off span instructions.
   Construct Off through its public new.
   Before Divan starts, `--ir-probe` selects the bare or Off step function. Both modes call the same non-inlined
   probe_region once. It takes a black-boxed step pointer and identical input, runs 4096 iterations and consumes
   each result identically. The two steps perform identical work; the Off step also enters and leaves the point.
   LANDING GATE: none (no per-step point).
   MAY IMPORT: none (no Ryo crate, no outside crate; dev: divan).
   DONE WHEN: I8, I9, I10, I11, I12

7. HOLD THE PERFORMANCE

   | Perf gain | Where | Depends on |
   |---|---|---|
   | none of its own (spec.md section 8; no perf-gains.tsv row); it must cost nothing: `InstrumentsOff` compiles away | src/instruments/service.rs | `InstrumentsOff` zero-sized, `Start = Unmeasured` zero-sized, inline enter returns Unmeasured and inline leave/outcome return unit; callers generic over `I: Instruments`, never `dyn` |

   Mechanisms it must not change: none of mechanisms.md belongs to it; M46 (the ledger) is dropped, not moved.

   | Benchmark | Proves | Command | Who |
   |---|---|---|---|
   | `benches/performance.rs` (divan; Asymptote `performance/measure`) | `off_probe`, `off_outcome` cost what `bare_probe` costs; all three operations at both sizes | `cargo bench -p idiomatic-sh-ryo-measure --bench performance -- --sample-count 3` (exits 0, prints the three growth measures) | Integrator |
   | price-line instructions by crate | `InstrumentsOff` meets G1 on these workloads | item 9's `price-line-run.py` and `price-root-split.py` lines (TOTAL and eligible non-std crates within +0.2%, no BREACH; gate-nocopy.md:13, :32-60) | Integrator |
   | allocator calls | the Off allocates nothing | `price-malloc-calls.py <tag> <project>` on the five workloads, item 9's line (no BREACH; gate-nocopy.md:15, :94) | Integrator |
   | Callgrind pair | `off_probe`'s instructions equal `bare_probe`'s | I11 (section 5) | Integrator |
   | bar-table windows (window-nine, quiet-nine, startup-nine, window-warm) | each judged cell meets S9 with `InstrumentsOff` in every plain gate image | `gate-window.py`, `gate-compare.py` (gate-outcome.md:76-79; exit 0, gate-outcome.md:40-44) | Integrator (gate .27) |
   | linter parity benches, short-check.sh | n/a: the crate affects no finding | n/a | n/a |

8. TASTEMAKER

   | Entry | What it holds |
   |---|---|
   | `crate-measure` (`idiomatic.arch/crate`, tm-entries.md §5.5 and §5.8) | the crate's identity |
   | `domain-measure` (`idiomatic.arch/domain`, tm-entries.md §5.5 and §5.8) | the domain-layer file roles; `ordinary concept with private service tests` |
   | `idiomatic.arch/internal-package-allowlist` (tm-entries.md §5.5 and §5.8) | `allowed-packages = []`; the checks crate is its one dev-dependency |
   | `measure-is-pure` (tm-entries.md §10b) | no-normal-dependencies reports every normal declaration, including renamed, workspace-inherited and target-specific dependencies; dev dependencies are available to tests |
   | workspace rules `service-takes-instruments` (does not apply to this crate), `instruments-composed-at-edge`, `no-local-timing` (tm-entries.md §5.5 and §5.8) | every other crate's use of this trait |
   | `every-tool-has-off` (tm-entries.md §5.5 and §5.8) | retired (one Off for the one trait): no check runs it |

## 4. Checklist

C = the contracts folder; "script" lines are run from C. The reasons come from REVIEW-CHECKLIST.md, read with the
one-trait design.

| Line | This crate's pass condition | How to verify | Who |
|---|---|---|---|
| A1 | api.txt has USE CASES, PORTS, FACTORIES, NO LONGER PUBLIC | api.txt section headers | Builder |
| A2 | each use case one trait named for its directory | `Instruments` in `instruments/` | Builder |
| A3 | each port declared by its user | n/a: no port | n/a |
| A4 | an implementer has everything public | `ryo_profile`'s adapters need only `Instruments`, `PointName`, `RowsIn`, `RowsOut`, `OutcomeName` (all listed) | Builder |
| A5 | everything else private, reasons listed | api.txt NO LONGER PUBLIC | Builder |
| A6 | one factory per adapter, only edges call factories | `InstrumentsOff::new` the one factory; edges and tests call it | Builder |
| A7 | built API equals api.txt | item 9 BUILDER B2 exact paths and normalized diff pass; listing_matches compiles the bounds and derives | Builder |
| B1 | no public `Option` | `leave` takes rows, no `Option`; `python3 checks/check-plain.py` prints nothing for measure | Builder |
| B2 | no bare primitives | every number and text a newtype (`RowsIn(u64)`, `PointName(&'static str)`); check-plain.py | Builder |
| B3 | one definition per concept | `python3 checks/check-types.py` prints nothing for measure | Builder |
| B4 | enums list variants, structs fields | the build compiles against api.txt | Builder |
| B5 | no layout word in a signature | read api.txt | Builder |
| C1 | long-lived dependencies through `new` | n/a: no service with collaborators | n/a |
| C2 | no store in a method | `python3 checks/check-di.py` prints nothing for measure | Builder |
| C3 | methods take only what they act on | `enter`/`leave`/`outcome` take the point and the rows | Builder |
| C4 | injected types generic, one environment trait past three | n/a: no service holds dependencies | n/a |
| C5 | `dyn` only where crossed once | no `dyn` anywhere: `grep -rn 'dyn ' src` prints nothing | Builder |
| C6 | only edges name concrete implementations | names no real tool | Builder |
| C7 | a fixture implements the use case in a few lines | local Instruments implementation in service_test.rs | Builder |
| D1 | spec matches namespace | `domain-measure` uses `idiomatic.arch/domain` (tm-entries.md §5.5 and §5.8) | Integrator |
| D2 | files are concept dir + primitive | `python3 checks/check-files.py .` prints nothing for measure; your tree equals item 1 | Builder |
| D3 | one trait per concept in interface.rs, no I/O | `instruments/interface.rs`, Off in `service.rs`, no I/O | Builder |
| D4 | no long file, no catch-all name | small files, none named common/utils/shared/helpers | Builder |
| D5 | imports only what directions allow | no `[dependencies]`; sheet IMPORTS none equals MAY IMPORT none; `python3 checks/check-graph.py` | Builder |
| E1 | no open tm-entries.md section 5.15 row | none (a new crate) | Integrator |
| E2 | `crate-measure` and spec entry exist | tm-entries.md §5.5 and §5.8 | Integrator |
| E3 | rules with old paths re-listed | n/a: no old path | n/a |
| E4 | new rules drafted | `measure-is-pure`, `service-takes-instruments`, `instruments-composed-at-edge`, `no-local-timing` (tm-entries.md §5.4) | Integrator |
| F1 | each live gain names a listing item | n/a: no perf-gains row | n/a |
| F2 | hot data stays in the store | n/a: holds no hot data | n/a |
| F3 | allocation and crossing tests where hot data | n/a: touches no hot data | n/a |
| F4 | PERF names gate cells, bar-cell rule, G1, improvements | section 2 (S6 to S12) and item 7 | Builder |
| G1 | benchmarks reaching it still build | scheduler and corpus bench callers pass Off (benchmarks/sheet.md:424-425) | Integrator |
| G2 | gate stderr keys still produced | n/a: produces no key; `InstrumentsRunCountersAdapter` supplies the clock record that the edge prints | n/a |
| H1 | owns one thing | the contract of measuring at points | Builder |
| H2 | each lever changeable here alone | n/a: no lever | n/a |
| H3 | tests are self-contained | local mock; the one Ryo dev-dependency is its own checks crate; no exported test API but that crate's, no Cargo features | Builder |
| H4 | each export has a caller or belongs to a used signature | sheet section 9 inventory; B2 exact paths | Builder |
| I1 | no open choice; DONE WHEN lines are commands | `python3 checks/check-workorders.py .` prints nothing for measure | Builder |
| I2 | moves.tsv and tests.tsv cover every file | `python3 checks/coverage.py` 0 failures; all rows new | Builder |
| I3 | tests carried or explained | all 13 rows are new; the checks crate and private tests call Off and exercise the interface | Builder |
| I4 | DONE WHEN commands run as written | item 9 commands and required source receipts | Builder |
| I5 | contracts compile together | `python3 checks/stub-workspace.py` + cargo check (with `fit.rs`), 0 errors 0 warnings | Builder |
| J1 | quoted signatures match | `python3 checks/check-quotes.py` | Builder |
| J2 | ledger has no trait without a fate | `python3 checks/check-ledger.py` | Builder |
| J3 | spec matches the listing | spec.md section 5 against api.txt; compare profiler and image entry points in sheet section 5 | Builder |
| K1 | dataflow.dot nodes match the listing | `InstrumentsOff::new` has `builds` edges from the edges (dataflow.dot) | Integrator |
| K2 | dataflow.py passes | `python3 checks/dataflow.py` 0 failures | Integrator |
| K3 | composition probe type-checks | `cargo check -p idiomatic-sh-ryo-probe` 0/0 | Integrator |
| K4 | concrete fit probes | compile fit.rs with warnings denied; I1 runs the actual adapter cases | Builder |
| L1 | no language concept | point names are `<crate>.<point>`; `python3 checks/leaks.py` | Builder |
| L2 | no rule or linter concept | leaks.py | Builder |
| L3 | engine names nothing a language should declare | leaks.py | Builder |
| L4 | benchmark packs not read | leaks.py; no dependency | Builder |
| M1 | new semantic relations need no contract change | a semantic phase is a new point of its own crate | Builder |
| M2 | nothing assumes the parser fills relations | n/a: nothing about relations | n/a |
| M3 | repository-wide answers reachable | n/a: nothing per file | n/a |
| M4 | an earlier phase could be added | points are per call, file, job or step, any phase | Builder |
| M5 | nothing semantic folded | n/a: nothing semantic | n/a |
| N1 | wall time | the crate's profile reports `P1-wall` (I9/I10 crate bench capture) | Integrator |
| N2 | CPU time | `P2-cpu`, as N1 | Integrator |
| N3 | phase clocks | n/a: produces no phase clock | n/a |
| N4 | start-up | n/a: owns no start-up | n/a |
| N5 | warm and one edit | n/a | n/a |
| N6 | CPU samples | finite positive P6-samples attributed to ryo_measure on the exercising metered lint image, with stacks | Integrator |
| N7 | off-CPU per point | n/a: no point | n/a |
| N8 | call time per point | n/a: no point | n/a |
| N9 | latency per point | n/a: no point | n/a |
| N10 | thread utilisation | n/a: runs no workers | n/a |
| N11 | start-up by crate | P12-startup-ir from zero-file plain lint image; retain verified zero for inlined Off | Integrator |
| N12 | instructions, G1 | workload P13-instructions for ryo_measure; item 9 `PRICE_BY_CRATE=1` loop | Integrator |
| N13 | inclusive instructions | `P14-inclusive` in the profile | Integrator |
| N14 | cache misses | P15 I1, D1 and LL counts | Integrator |
| N15 | branch mispredictions | `P16-branch-misses` | Integrator |
| N16 | hardware counters | raw cycles, instructions, cache misses and branch misses; derive IPC with positive cycles, verify unsupported against host probe | Integrator |
| N17 | peak RSS | `P18-peak-rss` | Integrator |
| N18 | peak heap | `P19-peak-heap` | Integrator |
| N19 | heap at peak by crate | `P20-heap-at-peak` | Integrator |
| N20 | allocator calls, G3 | `P21-alloc-calls`; item 9 price-malloc-calls line | Integrator |
| N21 | allocated bytes | `P22-alloc-bytes` | Integrator |
| N22 | allocations independent of N | n/a: not on the per-file path | n/a |
| N23 | cell crossings | n/a: touches no cell | n/a |
| N24 | retained bytes | n/a: keeps nothing | n/a |
| N25 | page faults | the profile reports minor and major faults | Integrator |
| N26 | context switches | voluntary and involuntary | Integrator |
| N27 | CPU migrations | migrations | Integrator |
| N28 | system calls by crate | `P29-syscalls`: 0 (no I/O) | Integrator |
| N29 | file bytes by crate | `P30-io-bytes`: 0 | Integrator |
| N30 | kept-store size | n/a | n/a |
| N31 | session counters | n/a: feeds no counter | n/a |
| N32 | node counters | n/a | n/a |
| N33 | rows in and out per point | n/a: no point; `leave` carries rows for every crate | n/a |
| N34 | outcomes | n/a: no point; `outcome` is how every crate counts answers | n/a |
| N35 | growth N and 4N | the bench prints the three growth measures; `profiling.py static domain/measure` | Integrator |
| N36 | micro-bench covers every method | `off_probe` (enter/leave), `off_outcome`, `bare_probe` | Builder writes, Integrator runs |
| N37 | rule compile times | n/a: compiles no rules | n/a |
| N38 | binary size by crate | P39-binary-bytes for every linked image, reconciled to its linked symbols | Integrator |
| N39 | compile time by crate | P40-compile-s for the actual Cargo unit, reconciled to its build timing | Integrator |
| N40-N47 | each tool drives the crate's points (clock, allocations, counts, trace, instructions, samples, heap, hardware) | n/a: no point; each tool is a `ryo_profile` adapter of this trait | n/a |
| N48 | run counters through the trait only | n/a here: `InstrumentsRunCountersAdapter` is a `ryo_profile` adapter; this crate offers the trait | n/a |
| N49 | the instruments in every service | n/a: defines the trait (`service-takes-instruments` does not apply to it) | n/a |
| N50 | typed points | n/a: POINTS none | n/a |
| N51 | no point per cell/row/element/token | n/a: no point | n/a |
| N52 | swappable parts injected | the adapters are the swappable parts; SWAPPABLE PARTS none here | Builder |
| N53 | only edges pick tools | names no real tool; tests define private mocks | Builder |
| N54 | zero cost off | item 9 `nm` line (G4, G5) and `PRICE_BY_CRATE=1` loop (G1) | Integrator |
| N55 | per-step landing-gate line | n/a: no per-step point | n/a |
| N56 | PROFILE item complete | item 6 PROFILE; `profiling.py static domain/measure` prints nothing | Builder |
| N57 | IMPORTS names measure | n/a: it is measure; IMPORTS none (profiling.py static) | n/a |
| N58 | no withdrawn profiling design | `profiling.py static` | Builder |
| N59 | appears in every per-crate measure | I10 joins the four original captures for ryo_measure, exits zero | Integrator |

## 5. Done when

9. DONE WHEN:

### Builder checks (in your worktree, against the stubs; these finish the bead)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| B1 | the crate compiles with every warning as an error | `RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-measure --all-targets --all-features --offline` | exits 0 with no warning |
| B2 | the public interface equals api.txt | see B2 below | listing diff empty; listing test exits 0 |
| B3 | every test that reaches no stub body passes | `cargo test -p idiomatic-sh-ryo-measure --no-fail-fast` | exit 0, all 13 rows pass, zero ignored; measure imports no stub |

```bash
# B2: list the built crate's public items and compare them with api.txt.
cargo public-api -p idiomatic-sh-ryo-measure -sss > /tmp/ryo_measure.api && \
  python3 $C/checks/listing-diff.py ryo_measure /tmp/ryo_measure.api && \
  cargo test -p idiomatic-sh-ryo-measure --test listing
```

In listing.rs, pass I from a generic witness bounded only by I: Instruments to a Clone + Send + Sync + 'static
requirement. Exercise this witness on Off and the local mock. Compile each explicitly listed path to the constructors
and values. Assert
`I: Instruments<Start = Unmeasured>` for both service aliases, `Start = PointName` for the local mock, and each
listed Clone, Copy, Debug, Default, PartialEq, Eq and Hash bound on its specified type. Use const declarations
for Off::new and the two name literals. Check conversion round trips with real bodies.
For export coverage listing.rs runs cargo +nightly rustdoc in the crate with --lib and --offline
and --target-dir pointing to a fresh temporary directory. Pass -Z unstable-options and --output-format json after
the argument separator. Require exit zero and read doc/ryo_measure.json in that target. Follow public modules and
re-exports from the root. Compare both path sets including explicit aliases, flat exports and public module
prefixes. Compare inherent methods and variants under each reachable spelling. Exclude standard blanket and
derive-generated trait methods from the path set; the normalized diff and bound assertions cover the implementations.

Use Bash with the BUILD.md §1 bindings. Run integrator commands from the candidate repository root.
For I4 use the priced image bundle and its matching release CLI.
For I5–I7 set OUTDIR to that priced bundle, PRICE_BASE_IMAGES to the verified build 139 reference,
and use the matched shard receipts from gate-outcome.md §8.1. Record the measured shard count beside each
trace as shards. Refuse an absent receipt or any arm/pass with more than one shard.
Run I9–I10 in one shell. Compare both N and 4N timings with their keyed performance/measure references using
identical inputs, collector and workers. Verify P39 on every linked image and P40 against Cargo unit timings.
I10 must reject wrong targets or units, missing components, duplicate rows, empty raw files or any diagnostic.

I9 profiles the real combined kit on the lint workload. Retain the original meter.txt, finished trace and raw
observer evidence. Require positive attributed P6 samples. I10 checks P15 I1/D1/LL, P26 minor/major and P27
voluntary/involuntary.
Verify P17 against the independent host PMU probe.
Require finite nonnegative component counts and matching native units. Require both P30 read and written bytes
and all P29 syscall counts attributed to measure to equal zero.

### Integrator checks (bead .26, when the crate joins the integration branch; not yours)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| I1 | every tests.tsv row passes | `cargo test --manifest-path crates/ryo/Cargo.toml -p idiomatic-sh-ryo-measure` | the 13 rows of tests.tsv pass, none ignored |
| I2 | the crate depends on nothing | see I2 below | prints 0 |
| I3 | Tastemaker passes on the crate | `(cd crates/ryo && tm check)` | exit 0 with zero findings on measure |
| I4 | no test-only code and no real tool in a release image (G4, G5) | see I4 below | exits 0 with no matches |
| I5 | the price-line traces exist for the gate workloads | see I5 below | exits 0 and writes one-engine/runs/price-line/<tag>/<project>/{old,entry}/trace.cg (gate-nocopy.md:32) |
| I6 | instructions within +0.2% of build 139 with `InstrumentsOff` composed (G1) | see I6 below | TOTAL and each non-std crate at or above 1% within +0.2% of build 139 and no BREACH line |
| I7 | allocator calls within +0.5% of build 139 (G3) | see I7 below | no BREACH line |
| I8 | each of three operations runs at N and 4N | `cargo bench --manifest-path crates/ryo/Cargo.toml -p idiomatic-sh-ryo-measure --bench performance -- --sample-count 3` | exits 0 and prints positive ns-per-element at N and 4N and their growth-percent for each operation |
| I9 | collect four source profiles | see I9 below | exit 0 and four nonempty by-crate.json files |
| I10 | the PROFILE item holds and no per-crate measure is missing | see I10 below | exits 0 without diagnostics; original raw files match every applicable row |
| I11 | the Off costs what nothing costs (S10, REQ-MEASURE-2) | see I11 below | both isolated Ir totals exist, are positive and equal |
| I12 | matrix refusal controls | see I12 below | good captures pass I10; every single-field corruption exits nonzero |
| I13 | judged bar cells on matched windows | `grep -Fx "GATE-COMPARE PASS" "$OUTDIR/G2.log"` | exits 0 after the priced revision produces the matching G2 receipt under gate-nocopy section 8 |
| I14 | `instruments_cases!` passes for every implementer named in spec 5.5 | `cargo test -p idiomatic-sh-ryo-measure --test contract` here; the profile brief runs the ten adapters | exits 0 with the generated tests passing, none ignored |

```bash
# I2: count the crate's normal dependencies (measure-is-pure: none).
cargo tree --manifest-path crates/ryo/Cargo.toml -p idiomatic-sh-ryo-measure --edges normal --depth 1 > /tmp/ryo_measure.tree || exit 1
awk 'NR > 1 { n++ } END { print n+0; exit (NR != 1) }' /tmp/ryo_measure.tree
# I4: no real tool or test-only type in the release images (OUTDIR is the image directory of
# `one-engine/scripts/build.sh REV OUTDIR`, gate-nocopy.md:26).
test -d "$OUTDIR" || exit 1
g4='Crossings|CountingStore|dhat'
g5='ryo_profile|idiomatic_sh_ryo_profile|profile_tools|InstrumentsOnAdapter|InstrumentsClockAdapter'
g5="$g5|InstrumentsRunCountersAdapter|RecordingInstruments"
for image in tm vec vec_ts vec_rust ryo; do
  binary="$OUTDIR/$image"
  if [ "$image" = ryo ]; then binary=target/release/ryo; fi
  nm --defined-only "$binary" > /tmp/ryo_measure.symbols || exit 1
  test -s /tmp/ryo_measure.symbols || exit 1
  pattern=$g5
  if [ "$image" != ryo ]; then pattern="$g4|$g5"; fi
  awk -v pat="$pattern" '$0 ~ pat { print; bad=1 } END { exit bad }' /tmp/ryo_measure.symbols || exit 1
done
# Verify the integrator's G2 and G4-G6 runs (gate-nocopy.md §8) for this revision, including the positive profiler control.
awk -F '\t' -v rev="$(git rev-parse HEAD)" '$1 ~ /^G[2456]$/ {
  if ($2 != 0 || $3 != rev || seen[$1]++) exit 1
} END { if (length(seen) != 4) exit 1 }' "$OUTDIR/nocopy.tsv" || exit 1
# I5: match the reference and candidate on CPU 4 across all three passes.
test -d "$OUTDIR" || exit 1
set -eu
export GATE_CONFIG=/workspaces/ryo-poc-evidence/next/build/join-split/gate-paths-1cpu.conf
export PRICE_CPUS=4 PRICE_PASSES=3 PRICE_ARMS=old,entry PRICE_CRATE_BY=files
tag=$(git rev-parse --short=9 HEAD)
# Trace the five gate workloads for this tag.
env PRICE_BASE_IMAGES="${PRICE_BASE_IMAGES:?verified build 139 bundle required}" PRICE_COMPARE_TAG="$(git rev-parse --short=9 HEAD)" python3 $S/price-line-run.py \
  "$(git rev-parse --short=9 HEAD)" "$OUTDIR" cg fastapi dagster hono ripgrep root
for p in fastapi dagster hono ripgrep root; do
  for arm in old entry; do
    for pass in "" /pass-2 /pass-3; do
      dir="$S/../runs/price-line/$tag/$p/$arm$pass"
      test "$(cat "$dir/cpus")" = 4
      test "$(cat "$dir/shards")" = 1
      test -s "$dir/cg.verified"
      test -s "$dir/trace.cg"
    done
  done
done
# I6: regenerate the source-line map before pricing TOTAL and eligible crates.
python3 "$C/checks/crate-map-from-moves.py" || exit 1
for p in fastapi dagster hono ripgrep root; do
  PRICE_MAP_CHECK=1 MECH_PROJECT=$p python3 "$S/price-root-split.py" "$tag" || exit 1
  PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 $S/price-root-split.py "$(git rev-parse --short=9 HEAD)" || exit 1
done
# I7: allocator calls on each gate workload, compared with build 139.
for p in fastapi dagster hono ripgrep root; do
  python3 $S/price-malloc-calls.py "$(git rev-parse --short=9 HEAD)" $p || exit 1
done
# I9: run from integration with the built collector on PATH and the zero-file request registered.
test -d "$C" || exit 1
set -eu
CAP=$(mktemp -d)
benchmark-collector build-profile --out "$CAP/build"
benchmark-collector profile crate:ryo_measure --by-crate --observers all --out "$CAP/bench"
benchmark-collector profile image:vec_metered fastapi --by-crate --observers all --out "$CAP/work"
benchmark-collector profile image:vec zero-file --by-crate --observers all --out "$CAP/zero"
for role in build bench work zero; do test -s "$CAP/$role/by-crate.json"; done
# I10: check the brief, then join the original artifacts and meter.txt by workload, library and measure.
python3 "$C/checks/profiling.py" static domain/measure
python3 "$C/benchmarks/verify.py" matrix-set "$CAP/build" "$CAP/bench" "$CAP/work" "$CAP/zero" ryo_measure
# I11: select a fixed-work entry before starting Divan; collect only inside its named probe function.
bash -eu <<'MEASURE_IR'
work=$(mktemp -d)
cargo bench --manifest-path crates/ryo/Cargo.toml -p idiomatic-sh-ryo-measure --bench performance --no-run --message-format=json > "$work/build"
bench=$(python3 -c 'import json,sys
print(next(x["executable"] for x in map(json.loads,sys.stdin)
           if x.get("executable") and x["target"]["name"]=="performance"))' < "$work/build")
for b in bare_probe off_probe; do
  valgrind --tool=callgrind --collect-atstart=no --toggle-collect="*::probe_region" \
    --callgrind-out-file="$work/$b.cg" "$bench" --ir-probe "$b"
  awk '/^events:/ {ir=($0=="events: Ir")} /^summary:/ {n++; v=$2}
END {if (!ir || n!=1 || v !~ /^[0-9]+$/ || v+0<=0) exit 1; print v}' "$work/$b.cg" > "$work/$b.ir"
done
cmp "$work/bare_probe.ir" "$work/off_probe.ir"
MEASURE_IR
# I12: use the original four roles. Patch one JSON field at a time in an isolated copy of its role.
python3 - "$C" "$CAP" <<'PROFILE_CONTROLS'
import json
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

contracts, cap = map(Path, sys.argv[1:])
roles = [cap / role for role in ("build", "bench", "work", "zero")]
controls = {"P6-samples": ("work", ["value"]), "P15-cache-misses": ("bench", ["I1", "D1", "LL"]),
            "P26-faults": ("bench", ["minor", "major"]), "P27-switches": ("bench", ["voluntary", "involuntary"]),
            "P17-hardware": ("bench", ["cycles", "instructions", "cache_misses", "branch_misses"])}
for kind, (role, fields) in controls.items():
    for field in fields:
        with tempfile.TemporaryDirectory(dir=cap) as tmp:
            source = cap / role
            copy = Path(tmp) / role
            shutil.copytree(source, copy)
            path = copy / "by-crate.json"
            data = json.loads(path.read_bytes())
            row = data["kinds"][kind]["ryo_measure"]
            if field == "value":
                row[field] = 0
            else:
                del row["components"][field]
            path.write_text(json.dumps(data))
            args = [copy if p == source else p for p in roles]
            check = subprocess.run([sys.executable, contracts / "benchmarks/verify.py", "matrix-set", *args,
                                    "ryo_measure"], capture_output=True)
            if check.returncode == 0:
                raise SystemExit(f"accepted invalid {kind}/{field}")
PROFILE_CONTROLS
```

## 6. If the work order is wrong

1. Stop on that item only.
2. Write the exact fix (file, line, replacement text) in `build-notes.md` beside this brief.
3. Carry on with the rest. The PM folds the fix into the contracts; never edit them yourself.

## 7. Do not

10. DO NOT:

| Rule |
|---|
| add anything that is not on the sheet; remove no contract |
| use `Option` in a public signature, a bare primitive, or any `#[allow]`, `#[expect]` or allowlist entry |
| read a clock, an environment variable or a cargo feature to change behaviour |
| touch another crate, the workspace manifest or lock, `main`, CI, or the contracts; write fixes in build-notes.md |
| add a normal dependency (Ryo crate or outside crate) |
| put a real tool (a clock, a profiler client, a thread CPU read) in this crate, including in test helpers |
| give the Off state or runtime work |
| add a second trait, a tool type or a kit |
| add a Cargo feature, an environment read or a mode argument |
| make `Instruments` object-safe for `dyn` |
