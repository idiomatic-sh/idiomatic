# Build outbound/corpus

BEAD: ryo-fmx3.1.13.23.5.18            WORKTREE: /workspaces/ryo-build/corpus
CRATE: crates/ryo/crates/outbound/idiomatic-sh-ryo-corpus      (package idiomatic-sh-ryo-corpus, library ryo_corpus)

C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts. NEW_IMAGES = the new tree's images.sh folder. TAG = the
PRICE_COMPARE_TAG the integrator gave price-line-run.py.

## What you are building

The corpus owns the files a request covers, as the disk or the caller has them: it lists them, reads one, and says
whether a path is there. It is the one place the engine touches source files. It declares one port, `CorpusPort`
(`inventory`, `read`, `stat`, `observe_entry`, `observed`), which lint, the SDK and the command line hold directly as
`Box<dyn CorpusPort>`. An edge builds one corpus value per root per call through `factory::ignore` (the disk: root, files
given beside it, skipped directories) or `factory::memory` (files given as text and the given project inventory), each
also handed the measuring adapter `I: Instruments`. The code is main's corpus port, its disk adapter from build 139 and
main's memory adapter and fake restored; the disk reads build 139's executor makes itself move behind the port. Picking
files by path glob is lint's, not this crate's.

## Success: the crate passes when every row holds

Bar rule for every cell below (gate-outcome.md "The rule"; BUILD.md Success): `median(new) <= median(build 139) x (1 + NF)`,
build 139 re-measured in the same quiet window, medians of three passes, NF from nf139; never a flat "+0.5%".

| Criterion | Measure | Pass | Checked by | When |
|---|---|---|---|---|
| Compiles clean | `cargo check --all-targets --all-features` with `-D warnings` | exits 0, no warning | Builder | item 9 BUILDER |
| Public interface | `cargo public-api --features fixtures` against api.txt | `listing-diff.py ryo_corpus` prints nothing (66 public lines) | Builder | item 9 BUILDER |
| Tests | tests.tsv, 30 rows | 27 in-crate test rows and the bench pass by name, none ignored; the SDK's `walk_test` and the Tastemaker rule pass when they join | Builder (stub-free), Integrator | item 9 |
| Checklist | REVIEW-CHECKLIST.md A1-N59 | every applicable line PASS (item 8) | Builder, Integrator | item 8 |
| Same findings | 12 workloads of short-check.sh; the strace price runs | identical to build 139 | Integrator, gate | per layer, gate |
| Stat-family syscalls (perf row 51) | `strace -f -c` over the fastapi, hono and ripgrep linter runs, one worker, both arms in the same run | `total` calls of the new arm at or below build 139's | Integrator | item 9 |
| G1 instructions, this crate | Callgrind exclusive Ir of `ryo_corpus` (gate-nocopy.md:13) | +0.2% or less against build 139 (a crate under 1% of the total is judged inside the total) on fastapi, dagster, hono, ripgrep, root | Integrator | item 9 |
| G1 instructions, program total | total Ir (gate-nocopy.md:13) | +0.2% or less on the same five | Integrator, gate | item 9 |
| G3 allocator calls | Callgrind malloc calls (gate-nocopy.md:15) | +0.5% or less on the same five | Integrator | item 9 |
| G4 test-only symbols | `nm` over `tm`, `vec`, `vec_ts`, `vec_rust` | 0 `CorpusFake`, `Crossings`, `CountingStore`, `CountingAllocator` symbols | Integrator | item 9 |
| Bar cells: CPU one worker and peak one worker (the Ruff, Oxlint, Clippy benches) | gate-window.py, table below | each cell `<= b139 x (1 + NF)` | gate | gate |
| Tastemaker one-worker CPU | the replay image's cell (gate-outcome.md:117-126) | at build 139 within its floor once that floor is measured; floor only | gate | gate |
| Landing-gate lines (per-step points) | `corpus.read`, `corpus.observe_entry`, `corpus.stat` | +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff (item 4 d); for `read` the stat count unchanged, for `stat` the warm cells hold | Integrator | item 9 |
| Expected improvements | gate-outcome.md | none of its own | - | - |

Bar cells the read path answers for (gate-outcome.md:171-222; build 139 = nf139 median; NF = noise floor):

| Bench | CPU one worker b139 / NF | Peak heap one worker b139 / NF |
|---|---|---|
| dagster | 18.167 CPU-s / 0.75% (:171) | 419.3 MiB / 0.00% (:173) |
| Django | 8.195 CPU-s / 1.30% (:178) | 386.1 MiB / 0.00% (:180) |
| pandas | 10.260 CPU-s / 1.85% (:185) | 361.3 MiB / 0.00% (:187) |
| fastapi | 1.990 CPU-s / 1.67% (:192) | 240.0 MiB / 0.00% (:194) |
| hono | 0.749 CPU-s / 1.55% (:199) | 94.2 MiB / 0.00% (:201) |
| vite | 1.327 CPU-s / 0.49% (:206) | 97.6 MiB / 0.00% (:208) |
| ripgrep | 0.394 CPU-s / 1.64% (:213) | 95.5 MiB / 0.00% (:215) |
| clap | 0.462 CPU-s / 2.34% (:220) | 67.9 MiB / 0.00% (:222) |

## Before you start

- Read: api.txt (the interface you must produce, 66 public lines); sheet.md sections 5b (the port), 5d (how it is built),
  5f (no Option), 5e (what stops being public), 5t (files), 6 (proof), 7 (perf), 8 (benchmarks), 9 (checks), FIXES 29 Nov
  (the port, not a use case), PROFILING; BUILD.md step 3.
- Your dependencies are the generated stubs (BUILD.md step 3):
  `git -C /workspaces/idiomatic-public-benchmark show 2a207464c:crates/ryo/Cargo.lock > <scratch>/Cargo.lock`, then
  `STUB_LOCK=<scratch>/Cargo.lock python3 $C/checks/stub-workspace.py $C <out>`. The crate is its own workspace root (empty
  `[workspace]`), Ryo dependencies as absolute paths into `<out>`, build 139's lock beside it, resolved offline.
- Ryo crates imported: `idiomatic-sh-ryo-language` (`FilePath`, `RootPath`, `SourcePath`, `EntryObservation`,
  `ObservedEntryState`, `GivenProjectInventory`, `ByteSlice`, `Bytes`) and `idiomatic-sh-ryo-measure` (`Instruments`).
  Outside crates (build 139's versions): `ignore =0.4.33`, `thiserror =2.0.20`. Not rayon, not globset. Dev: `tempfile
  =3.27.0`, `divan =0.1.21`, `idiomatic-sh-ryo-measure` (stubs have no `fixtures` feature, so leave it off against the
  stubs; bead .26 adds `features = ["fixtures"]`), the crate itself with `fixtures`.

1. CREATE THE CRATE
   Cargo.toml (moves.tsv row 3):
   - `[package] name = "idiomatic-sh-ryo-corpus"`, `[lib] name = "ryo_corpus"`.
   - `[dependencies]` idiomatic-sh-ryo-language, idiomatic-sh-ryo-measure, ignore, thiserror.
   - `[dev-dependencies]` tempfile, divan, idiomatic-sh-ryo-measure with `features = ["fixtures"]` (RecordingInstruments,
     CountingAllocator), idiomatic-sh-ryo-corpus with `features = ["fixtures"]`.
   - `[features] fixtures = []` (test-only: the contract and `CorpusFake`).
   - `[[bench]] name = "performance"`, `harness = false`.
   src tree:
   ```
   Cargo.toml
   benches/performance.rs
   benches/performance/corpus/bench.rs
   tests/points.rs                                   corpus_enters_every_point, a_listed_inventory_enters_no_walk_point
   tests/allocation.rs                               inventory_and_read_allocations_per_file_do_not_grow_with_n
   src/lib.rs
   src/cases.rs
   src/outbound.rs
   src/outbound/corpus.rs
   src/outbound/corpus/interface.rs                  CorpusPort
   src/outbound/corpus/types.rs                      CorpusEntry, CorpusFile, CorpusInput, CorpusInventory, CorpusListing, ExecutablePermission,
                                                     FileIdentity, DeviceNumber, InodeNumber, FileOrigin, FileSize, FileVersion, InputReadFailure,
                                                     Nanoseconds, PathStat, SkippedDirectories, Stamp, StampedEntry, CorpusPoint + From<CorpusPoint> for PointName
   src/outbound/corpus/types/file_bytes.rs           + file_bytes/value.rs, file_bytes/value_test.rs (FileBytes)
   src/outbound/corpus/errors.rs                     CorpusError
   src/outbound/corpus/factory.rs                    ignore, memory
   src/outbound/corpus/fixtures.rs                   pub mod contract; pub mod fake; #[cfg(test)] mod fake_test;
   src/outbound/corpus/fixtures/contract.rs          check(&impl CorpusPort)
   src/outbound/corpus/fixtures/fake.rs              CorpusFake
   src/outbound/corpus/fixtures/fake_test.rs
   src/outbound/corpus/adapters.rs
   src/outbound/corpus/adapters/ignore.rs
   src/outbound/corpus/adapters/ignore/adapter.rs    CorpusIgnoreAdapter (under 400 lines)
   src/outbound/corpus/adapters/ignore/adapter_test.rs
   src/outbound/corpus/adapters/ignore/constants.rs
   src/outbound/corpus/adapters/ignore/types.rs      BytesRead, Stability, PlatformPath (private); impl From<&std::fs::Metadata> for Stamp;
                                                     impl From<PlatformPath<'_>> for FilePath
   src/outbound/corpus/adapters/ignore/fixtures.rs   + fixtures/** (inventory, listed, permissions, reading, walking)
   src/outbound/corpus/adapters/memory.rs
   src/outbound/corpus/adapters/memory/adapter.rs    CorpusMemoryAdapter
   src/outbound/corpus/adapters/memory/adapter_test.rs
   src/outbound/corpus/adapters/memory/constants.rs
   ```
   `lib.rs`: `pub mod outbound; #[cfg(test)] mod cases;` and the flat `pub use` of every type, error and value api.txt names
   at `ryo_corpus::<Item>`. `corpus.rs`: `pub mod interface; pub(crate) mod adapters; pub mod errors; pub mod factory; pub mod
   types; #[cfg(any(test, feature = "fixtures"))] pub mod fixtures;`. No `src/inbound/`, no `path_globs`.

2. MOVE THE CODE (moves.tsv, 59 rows)
   Counts: 5 path-only, 8 signature, 14 rewritten, 10 restored-main, 22 left-behind = 59.
   Revisions: main = f4ae3bd802, tip = 2a207464c (build 139). CORE = crates/ryo/crates/core/src/outbound/corpus;
   VALUES = crates/ryo/crates/values/src/domain/files.

   | Destination concept | Source -> destination | Kind | What changes |
   |---|---|---|---|
   | crate root | - -> Cargo.toml, src/lib.rs, src/outbound.rs | rewritten (3) | as item 1 |
   | crate root | tip core/src/cases.rs -> src/cases.rs | path-only | the case harness, `#[cfg(test)]` |
   | port | main CORE/interface.rs -> corpus/interface.rs | signature | `CorpusPort`, main's name and place: `inventory(CorpusListing)` (listing is the argument), `read(&CorpusEntry) -> Result<FileVersion, CorpusError>` (was a caller buffer), `stat` as main, `observe_entry(SourcePath<'_>) -> ObservedEntryState` (memoised per value), new `observed(&mut Vec<EntryObservation>)` |
   | modules | tip CORE.rs -> src/outbound/corpus.rs | signature | the module lines of item 1 |
   | types | tip CORE/types.rs -> corpus/types.rs | rewritten | CorpusInventory, SkippedDirectories, PathStat (`Found(StampedEntry)`, `Missing`); new Stamp, StampedEntry, FileOrigin, FileIdentity, DeviceNumber, InodeNumber, FileVersion |
   | types | main VALUES/types.rs:1-95 -> corpus/types.rs | signature | ExecutablePermission, CorpusInput, InputReadFailure, CorpusFile, CorpusListing, Nanoseconds, FileSize moved from values; `CorpusEntry` becomes an enum |
   | types | tip executor check_session/replay/stored/request_answers.rs:29-60 -> corpus/types.rs | rewritten | the store's `Stamp` and `from_metadata` become `Stamp { origin, size, executable }`; its hashing and `older_than` stay out (no stamp rule) |
   | types/file_bytes | - -> types/file_bytes.rs; main VALUES/types.rs:82-85 -> file_bytes/value.rs | rewritten (2) | `FileBytes` with a private shared field (`Arc<[u8]>`, perf row 50), `bytes() -> ByteSlice`, `From<Bytes>`, `Clone` a handle; was `FileBytes(pub Vec<u8>)` |
   | errors | tip CORE/errors.rs -> corpus/errors.rs | signature | `CorpusError { Missing, Unreadable, Unstable, TooLarge }`; `Missing` new (absence from the read, row 51); fields typed |
   | factory | main CORE/factory.rs -> corpus/factory.rs | restored-main | `ignore(root, beside, skipped, I)` and `memory(files, inventory, I)`; both `-> impl CorpusPort` (no public adapter type) |
   | adapters | main CORE/adapters.rs -> corpus/adapters.rs | restored-main | two `pub(super) mod` lines: ignore, memory |
   | adapters/ignore | tip CORE/adapters/ignore.rs, ignore/constants.rs, ignore/fixtures.rs, ignore/fixtures/** -> same names | path-only (4) | constants gain `separator()`; listed.rs expects no stat of listed paths |
   | adapters/ignore | tip CORE/adapters/ignore/adapter.rs -> same | rewritten | `CorpusIgnoreAdapter`: parallel `ignore` walk kept (`build_parallel`, :106); `listed` (:159) goes: a listed inventory makes no syscall (row 51); `read`: one `fstat`, one byte past the size (:293), stamp checked only for `Stamped` (decision 15.5; the :285/:296 pair goes), `Missing` on NotFound with the host's text; `observe_entry` memoised per path in a Mutexed map; `observed` lists the disk lookups; a `#[cfg(test)]` instance-owned disk-call counter field |
   | adapters/ignore | tip executor check_session.rs:707-725 -> ignore/adapter.rs | rewritten | the disk part of `versions` (`std::fs::read` :744, stat and identity :782-789) becomes `read` and `Stamp`'s identity; the slot grouping stays with application/execute |
   | adapters/ignore | tip executor check_session/project.rs:284-289,300-337,583-628 -> ignore/adapter.rs | rewritten | `Authority::Disk`, `observe`, `Environment`'s memo, `physical`, `observed` become `observe_entry`/`observed`; `Authority::Given` is the memory adapter |
   | adapters/ignore | main VALUES/service.rs -> ignore/adapter.rs; main VALUES/constants.rs -> ignore/constants.rs | signature (2) | `with_separator`, `input_path`, `separator()` private |
   | adapters/ignore | tip CORE/adapters/ignore/types.rs -> same | signature | the private `Stamp` gives way to the public one; `BytesRead`, `Stability` kept; plus the two `From` impls |
   | adapters/ignore | tip CORE/adapters/ignore/adapter_test.rs -> same | signature | the 17 rows over `FileVersion`; not-there answers `CorpusError::Missing` |
   | adapters/ignore | main VALUES/service_test.rs -> ignore/adapter_test.rs | rewritten | its 3 separator rows join the adapter's case table |
   | adapters/memory | main CORE/adapters/memory.rs, memory/adapter.rs, memory/constants.rs, memory/adapter_test.rs -> same | restored-main (4) | `CorpusMemoryAdapter`: files indexed by path; a given file's stamp made once (`FileOrigin::Given`); bytes handed out as `FileBytes` clones of one buffer; 2 test functions over 11 rows |
   | fixtures | main CORE/fixtures.rs, fixtures/fake.rs, fixtures/fake_test.rs -> same | restored-main (3) | `CorpusFake` behind `fixtures`, fields private and named (`listing: FakeListing { Lists, Fails }`, a private read counter); derives Debug, Default |
   | fixtures | tip CORE/fixtures/contract.rs -> same | rewritten | `pub fn check(&impl CorpusPort)`: the 5 rows restated to FileVersion and Missing, plus the new contract rows; `Scenario`, `CASES` private |
   | bench | tip core/benches/performance/corpus/bench.rs -> benches/performance/corpus/bench.rs | rewritten | 200-file tree, list and read every file; `read` returns a FileVersion |
   | bench | main core/benches/performance/corpus/bench.rs:44 -> same | restored-main | the `Memory` variant |
   | bench | - -> benches/performance.rs | rewritten | the divan main with the corpus module |

   LEFT BEHIND (22 rows):
   | Source | Why |
   |---|---|
   | main VALUES/types.rs:96-148 | PlatformPath, NativeSeparator (private to the ignore adapter); FileNumber, SourceView, Glob, MatchCandidate, Hits, GlobsMatcher, Matching leave this concept |
   | main VALUES.rs (values' module file) | values dissolves |
   | tip CORE/factory.rs, tip CORE/adapters/memory.rs (orphan) | main's are restored |
   | main matching interface.rs:49-57 | `compile_globs`, `parse_glob`, `match_globs`: lint's globset adapter; the rest is domain/operators' |
   | tip CORE/adapters.rs, fixtures.rs, interface.rs (3) | built from main's copy |
   | tip execution outbound/matching.rs and matching/** (9) | the path globs, lint's work order |
   | tip VALUES.rs, files/constants.rs, service.rs, service_test.rs, types.rs (5) | built from main's copy |
   Also staying out (moved by other work orders): executor `Source::seen`/`is_absent` (absence comes from the read),
   `impl FileProject for Environment` (application/execute, decision 15.1), `host_columns::executable` (`Stamp.executable`),
   the slot grouping of `versions` (execute), the SDK's `CallCache` and `PathFilter` (inbound/lint).

3. MATCH THE PUBLIC INTERFACE (api.txt, 66 public lines: 13 USE CASES, 47 PORTS, 6 FACTORIES)
   - USE CASES (13): no use-case trait. `CorpusPoint` and its 6 variants (`Inventory`, `InventoryWalk`, `Read`, `Stat`,
     `ObserveEntry`, `Observed`), 5 derive impls, `From<CorpusPoint> for ryo_measure::instruments::types::PointName`.
   - PORTS (47): `ryo_corpus::outbound::corpus::interface::CorpusPort: Send + Sync` and its 5 methods; `CorpusEntry`
     (`Listed`, `Stamped`); `CorpusError` (4 variants); `CorpusInput` (3 variants); `CorpusInventory`; `CorpusListing`
     (`Listed`, `Walked`); `FileIdentity`; `FileOrigin` (`Disk`, `Given`); `FileSize`; `FileVersion`; `InputReadFailure`;
     `Nanoseconds`; `PathStat` (`Found`, `Missing`); `Stamp`; `StampedEntry`; `DeviceNumber`; `InodeNumber`;
     `ExecutablePermission` (4 variants); `FileBytes` with `bytes`, `From<Bytes>`, `Clone`;
     `outbound::corpus::fixtures::contract::check` (behind `fixtures`).
   - FACTORIES (6): `CorpusFile`, `SkippedDirectories`, `factory::ignore<I>`, `factory::memory<I>`,
     `fixtures::fake::CorpusFake` and `impl CorpusPort for CorpusFake` (behind `fixtures`).
   - NOT public: both adapters (`pub(crate)`, no `CorpusAdapter`); `PlatformPath`, `NativeSeparator`, `with_separator`,
     `separator`; `ListedNumber`; everything under NO LONGER PUBLIC of api.txt; no public line holds an `Option`.

4. DEPENDENCY INJECTION AND NO FLAGS
   a) Constructors:
   | Constructor / factory | What it is handed | Who calls it |
   |---|---|---|
   | `factory::ignore<I: Instruments>(RootPath, Vec<CorpusFile>, SkippedDirectories, I)` | the root, files given beside the disk, skipped directories, the measuring adapter | edges/sdk and edges/cli (boxed into lint's `disk_corpus`), the probe; once per root per call |
   | `factory::memory<I: Instruments>(Vec<CorpusFile>, GivenProjectInventory, I)` | files given as text, the given project inventory, the measuring adapter | edges/sdk and edges/cli (lint's `given_corpus`), tests |
   | `CorpusFake` (fixtures) | nothing | tests in this crate and others |
   `I` is generic, never `dyn`. Callers hold `Box<dyn CorpusPort>`, crossed once per root and once per file.
   b) Never built or reached for inside the crate: a thread pool (no rayon; the `ignore` walk runs its own threads as on
      build 139); a content hash or key (decision 15.3); a clock or allocator counter; a measuring adapter; another crate's
      service; the `FileProject` bridge (execute's: language may not import corpus); the path-glob selection memo (lint's);
      a global or static (the disk-call counter is an instance field, `stateless-adapters`).
   c) No config flags. The only feature is the test-only `fixtures` (listed in `test-only-features`, flags-audit F15). No
      environment read, no mode or boolean argument, no `cfg` switch beyond `test` and `fixtures`. Build 139 here:
   | Build 139 mechanism | What replaces it |
   |---|---|
   | the executor's `Authority::{Disk, Given}` enum, switched per request | two adapters, `ignore` and `memory`, picked by the edge |
   | `listed` (a stat per named file) | a listed inventory is the caller's paths, no syscall |
   | the before-and-after `fstat` pair (main) | one `fstat` per read (decision 15.5) |
   | `CorpusListing::{Listed, Walked}`, lint's `Corpus::{Given, Disk}` | kept: data (the request's files), not a switch (flags-audit section 6) |
   | F7: the whole-call memo conditioned on `Corpus::Given` | lint's (latent), nothing here |
   Swappable part taken instead: the corpus itself (disk or given), picked by the edge.
   d) Measuring: the block below. Default compositions pass `InstrumentsOff`.
   4. PROFILE (item 4 d)
      TAKES INSTRUMENTS: `factory::ignore`, `factory::memory`, each `I: ryo_measure::instruments::interface::Instruments` (generic,
         never dyn); the edge hands a clone of its adapter (`ryo_measure::InstrumentsOff` in the product and gate images)
      POINTS: `corpus.inventory` (`Inventory`); `corpus.inventory.walk` (`InventoryWalk`); `corpus.read` (`Read`) (per step);
         `corpus.stat` (`Stat`) (per step); `corpus.observe_entry` (`ObserveEntry`) (per step); `corpus.observed` (`Observed`)
      OUTCOMES: `instruments.outcome(point, OutcomeName)`, each a constant in types.rs: at `corpus.read`: `read`, `missing`,
         `unreadable`, `unstable`, `too_large`; at `corpus.stat`: `found`, `missing`; at `corpus.observe_entry`: `file`,
         `directory`, `nothing`
      NOT MEASURED AT A POINT: per element, measured out of process by crate:
         inventory: one walked entry's metadata: none: per-element
         inventory: a listed path observed (`observed`): none: per-element
         read: the stability check (`agree`): none: per-element
         `FileBytes::bytes` (the bytes lent): none: per-element
      SWAPPABLE PARTS: the corpus itself (disk or given): the edge picks `ignore` or `memory`; callers hold `Box<dyn CorpusPort>`
         the walker stays private: one implementation (profiling-beads/15-corpus.md:27-28)
      OWNS: P29 (stat family, perf row 51)
      BENCH: benches/performance.rs (divan, harness = false) through the public factories (`ignore`, `memory`) with
         `InstrumentsOff::new()` and the fixtures: `inventory_and_read`, `stat`, `observe_entry`, `observed`, over both
         adapters, each at N and 4N printing ns-per-element, ns-per-element-4n, growth-percent
      LANDING GATE:
         `corpus.read` (per file version): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff; the stat-family syscall count (`strace -f -c`, row 51) unchanged.
         `corpus.observe_entry` (per project lookup): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff.
         `corpus.stat` (per path checked on a warm run): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff; the warm cells (P5) hold.
      MAY IMPORT: language (idiomatic-sh-ryo-language), measure (idiomatic-sh-ryo-measure); dev: idiomatic-sh-ryo-measure with features ["fixtures"] (RecordingInstruments, CountingAllocator)
      DONE WHEN: (INTEGRATOR, bead .26, once benchmarks (.25) has joined; repeated in item 9)
      cargo bench -p idiomatic-sh-ryo-corpus --bench performance -- --sample-count 3   exits 0 and prints the three growth measures for each bench
      benchmark-collector profile crate:ryo_corpus --by-crate --observers all --out /tmp/ryo_corpus-profile   exits 0 and writes /tmp/ryo_corpus-profile/by-crate.json
      python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py static outbound/corpus && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py outputs /tmp/ryo_corpus-profile --crate ryo_corpus   prints nothing

5. WRITE THE TESTS (tests.tsv, 30 rows: 6 carried, 10 restated, 14 new)
   In this crate: 27 test rows and the bench. Held elsewhere: the SDK's `walk_test` `succeeds` (inbound/lint carries it) and
   the Tastemaker rule `io-at-boundary`.
   | Group | Tests (file) |
   |---|---|
   | Contract (fixtures/contract.rs), run over ignore, memory and the fake | restated: `every_file_listed_reads_back_with_the_size_listed`, `every_file_listed_stats_as_it_is_listed`, `every_file_listed_is_observed_as_a_file`, `a_file_that_is_not_listed_is_refused`; carried: `a_path_where_no_file_is_stats_as_none`; new: `a_given_path_is_observed_without_the_disk`, `a_given_file_is_handed_out_shared`, `no_stamp_is_made_up` |
   | Disk calls, counted by the adapter's `#[cfg(test)]` disk-call counter (ignore/adapter_test.rs) | new: `a_listed_inventory_makes_no_syscall`, `the_disk_is_asked_once_per_path_and_observed_lists_exactly_those`, `a_path_has_one_identity_under_two_corpus_values`, `a_read_checks_one_fstat_against_the_bytes_and_the_entrys_stamp` |
   | Ignore adapter rows (ignore/adapter_test.rs) | carried `succeeds`; restated `refuses` (unstable reads, not-there refused), `succeeds` (3 separator rows), `succeeds` (15 rows), `refuses` (2 rows), `succeeds` (3 rows, main's copy) |
   | Memory adapter (memory/adapter_test.rs) | carried `succeeds` (contract and 10 rows), `refuses` (`a_file_not_given_is_refused`) |
   | Fake (fixtures/fake_test.rs) | carried `succeeds`, `a_file_that_changes_while_it_is_read_is_refused_as_unstable` (the only test of `Unstable`) |
   | Shared bytes | new `file_bytes_clone_is_a_handle` (file_bytes/value_test.rs) |
   | Allocation (F3, N22) | new `observe_entry_allocates_nothing_per_lookup` (ignore/adapter_test.rs); new `inventory_and_read_allocations_per_file_do_not_grow_with_n` (tests/allocation.rs, `CountingAllocator`, N and 4N files) |
   | Points (N34, N42) | new `a_listed_inventory_enters_no_walk_point`, `corpus_enters_every_point` (tests/points.rs, `RecordingInstruments::new()`) |
   | Bench | restated `corpus workload (divan: inventory_and_read, stat, observe_entry, observed over Ignore and Memory)` |
   | Held elsewhere | new `succeeds` (edges/sdk lint/walk_test.rs, accounted by inbound/lint); new `tastemaker: io-at-boundary` (no file system outside `**/adapters/**`) |

6. HOLD THE PERFORMANCE
   | Perf gain it carries | Where it lives in this crate | What in the interface it depends on |
   |---|---|---|
   | row 50: file versions shared by inode; bytes shared, not copied | one corpus value per root per call; `FileBytes` (`Arc<[u8]>`); `Stamp.origin`'s `FileIdentity` | `FileVersion.bytes: FileBytes`, `FileOrigin::Disk { identity }`; the content half is execute's |
   | row 51: a listed inventory makes no syscall; absence from the read | `CorpusIgnoreAdapter::inventory` (Listed), `read` (`Missing`), one `fstat` | `inventory(CorpusListing)`, `CorpusError::Missing` |
   | row 4: a project environment only for files whose language uses the project | `observe_entry` memoised per path, asked only by a `FileProject` lookup | `observe_entry(SourcePath<'_>) -> ObservedEntryState` |
   | row 10: keys only when the cache keeps | no content hash in a read (decision 15.3) | `Stamp`, one type; no key in `FileVersion` |
   Mechanisms not to change (mechanisms.md): M30 (a read computes no content hash, RELOCATE); M32 (one path-glob
   implementation: lint's, so none here). The `read` path keeps build 139's one read per file version inside the worker.
   How each Success perf criterion is measured (all Integrator):
   | Criterion | Command (item 9) | Workload |
   |---|---|---|
   | stat-family syscalls | the `strace -f -c` loop over price.py gate, arms b139 and new | fastapi hono ripgrep |
   | G1 | `PRICE_BY_CRATE=1 MECH_PROJECT=$p ... price-root-split.py $TAG` | fastapi dagster hono ripgrep root |
   | G3 | `price-malloc-calls.py $TAG $p` | fastapi dagster hono ripgrep root |
   | G4 | `nm --defined-only` over the four images | tm vec vec_ts vec_rust |
   | CPU and peak cells | the gate's gate-window.py and gate-compare.py (gate-outcome.md:71-78) | the eight benches |
   | growth | `cargo bench ... --sample-count 3` | the crate's bench at N and 4N |

6b. THE BENCHMARKS THAT PROVE IT
   | Benchmark | What it proves for this crate | Command | Pass | Builder or Integrator |
   |---|---|---|---|---|
   | `benches/performance.rs` (divan) | every port call over both adapters, linear growth; Asymptote `performance/corpus` lock | `cargo bench -p idiomatic-sh-ryo-corpus --bench performance --no-run`; then `-- --sample-count 3` | builds; prints the three growth measures per bench | Builder compiles (`cargo check --all-targets`), Integrator runs |
   | linter images `vec`, `vec_ts`, `vec_rust` under strace | the read path makes no more stat-family calls than build 139 | the `strace` loop of item 9 | new `total` at or below b139's; findings equal | Integrator |
   | Ruff, Oxlint, Clippy linter benches (gate window) | CPU and peak of the read path no worse | `bash -c "$W python3 -IB $E/build/tm-int/scripts/gate-window.py gate<rev> b139=$R new=<images>@<rev>"`, then `python3 -IB $E/build/tm-int/scripts/gate-compare.py gate<rev>` (gate-outcome.md:71-78) | exit 0: no cell FAILs | gate |
   | linter parity (Ruff 12,770 cases, Oxlint 2,644, Clippy 1,015) | every file still read: scores unchanged | `python3 /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/three-scores.py` (BUILD.md Success) | scores equal build 139's | gate |
   | 12-workload findings | the same files read, the same findings | `bash /workspaces/ryo-poc-evidence/next/build/ports/short-check.sh $REV --images $NEW_IMAGES` | exits 0, every step PASS | Integrator per layer, gate |
   | price-line instructions by crate | G1 for `ryo_corpus` and the total | the `price-root-split.py` loop of item 9 | within +0.2% on each | Integrator |
   | price-malloc-calls | G3 | the `price-malloc-calls.py` loop of item 9 | exit 0 on each | Integrator |
   | allocation tests | per-file allocation constant at N and 4N; memo hit allocates nothing | `cargo test -p idiomatic-sh-ryo-corpus --features fixtures --test allocation` and `observe_entry_allocates_nothing_per_lookup` | pass | Integrator |
   | Tastemaker replay image (`tm --tm-batch`) | one-worker CPU through the new SDK | the gate window | at build 139 within its floor (floor measured first) | gate |
   | `benchmark-collector`, `benchmark_contracts`, retention matrix | do not reach this crate (their "corpus" is a benchmark project) | - | - | - |

7. TASTEMAKER ENTRIES
   - `crate-corpus`: package idiomatic-sh-ryo-corpus, library ryo_corpus, at crates/outbound/idiomatic-sh-ryo-corpus.
   - `nu-hex-corpus`: nu-hex 0.4.0 layers inside the crate.
   - `internal-package-allowlist` for the crate's Cargo.toml: `allowed-packages = ["idiomatic-sh-ryo-language", "idiomatic-sh-ryo-measure"]`.
   - Promise 1 (one place touches source files): nu-hex's `idiomatic.arch/io-at-boundary` (no file system outside
     `**/adapters/**`) and the INTEGRATOR `git grep` of item 9.
   - Shared rules that reach it: `stateless-adapters`, `test-only-features` (its `fixtures`), `service-takes-instruments`,
     `instruments-composed-at-edge`, `no-local-timing`, `factory-calls`, `file-length`.

8. CHECKLIST: verify every line before you say done
   "outputs" = `python3 $C/checks/profiling.py outputs /tmp/ryo_corpus-profile --crate ryo_corpus` prints nothing for the line's
   measure (Integrator). Lines marked n/a: profiling.md section 3 gives `n` for corpus.
   | # | Check | How you verify it for this crate | Who |
   |---|---|---|---|
   | A1 | api.txt has USE CASES, PORTS, FACTORIES, NO LONGER PUBLIC | api.txt sections; `listing-diff.py` | Builder |
   | A2 | use cases are traits named like their directory; nothing else public but reachable types | no use case; the port and what it reaches; `CorpusPoint` is the point type | Builder |
   | A3 | each port declared by the crate that uses it | `CorpusPort` declared here, held by lint, SDK, cli, probe (pick 5's fix) | Builder |
   | A4 | everything an implementer needs is public | adapters, the fake and the contract build against the public port | Builder |
   | A5 | everything else private, reasons listed | adapters `pub(crate)`; path helpers private | Builder |
   | A6 | one factory per adapter, only edges call them | `ignore`, `memory`; Tastemaker `factory-calls` | Integrator |
   | A7 | public API equals api.txt line for line | `cargo public-api --features fixtures -sss` + `listing-diff.py ryo_corpus` prints nothing | Builder |
   | B1 | no public `Option` | `python3 $C/checks/check-plain.py` prints nothing for corpus | Builder |
   | B2 | no bare primitives in public signatures | check-plain.py; the fake's fields private and named | Builder |
   | B3 | one definition per concept | `python3 $C/checks/check-types.py` | Builder |
   | B4 | every enum lists variants, every struct fields | compiles against api.txt | Builder |
   | B5 | no layout word in a signature | no layout or I/O type on the listing | Builder |
   | C1 | long-lived dependencies through `new` | root, given files, skipped directories, adapter at the factory, once | Builder |
   | C2 | no store type in a method | `python3 $C/checks/check-di.py` prints nothing | Builder |
   | C3 | methods take only what they act on | listing, entry or path per call | Builder |
   | C4 | injected types generic; env trait past three deps | each adapter holds its inputs and `I` | Builder |
   | C5 | `dyn` only once per call or file | `Box<dyn CorpusPort>` once per root, once per file | Builder |
   | C6 | only edges name concrete implementations | adapters `pub(crate)`; factories return `impl CorpusPort` | Integrator (`tm check`) |
   | C7 | a fixture implements each port in a few lines; a fake drives a test | `CorpusFake` runs the contract (fake_test.rs) | Builder |
   | D1 | spec matches namespace | `nu-hex` for outbound (`nu-hex-corpus`) | Integrator (`tm check`) |
   | D2 | every file a concept dir plus primitive name | `python3 $C/checks/check-files.py $C` prints nothing; the tree of item 1 | Builder |
   | D3 | behaviour one trait in interface.rs, impl in service.rs, no I/O in domain | a port and its adapters; no domain concept | Builder |
   | D4 | no file over the length rule, no catch-all names | ignore/adapter.rs under 400 lines (two impls in ignore/types.rs) | Integrator (`tm check`) |
   | D5 | imports only what directions allow | `python3 $C/checks/check-graph.py`; IMPORTS `language, measure` = MAY IMPORT | Builder |
   | E1 | no open tm-violations row | V13, V26, V41, V63, V64, V75 FIXED | Builder |
   | E2 | `crate-corpus` and spec entry exist at the new path | item 7 entries; `tm check crates/ryo` | Integrator |
   | E3 | rules hard-coding old paths have new versions | none; `io-at-boundary` reads `**/adapters/**` | Builder |
   | E4 | new rules relied on are drafted | `io-at-boundary` exists; section 10 rules drafted in tm-entries.md | Builder |
   | F1 | every live gain names a listing item | item 6 table | Builder |
   | F2 | hot data stays in the store | no cells; bytes shared by `FileBytes` | Builder |
   | F3 | allocation tests where hot data is touched | `file_bytes_clone_is_a_handle`, `observe_entry_allocates_nothing_per_lookup`, `inventory_and_read_allocations_per_file_do_not_grow_with_n` | Integrator |
   | F4 | PERF names cells, bar rule, G1, improvements | Success tables of this page ("none of its own") | Builder |
   | G1 | benchmarks reaching the crate still build | `cargo bench -p idiomatic-sh-ryo-corpus --bench performance --no-run`; benchmarks/sheet.md part 5 (e) | Integrator |
   | G2 | stderr keys and events the gate reads still produced | none are the crate's; the strace count is the gate line | Integrator |
   | H1 | "Owns" is one thing | "the files a request covers" | Builder |
   | H2 | each lever changeable inside this crate | rows 51 and 50's inode half land inside corpus alone | Builder |
   | I1 | no open choice; DONE WHEN lines are commands | `python3 $C/checks/check-workorders.py $C` prints nothing for corpus | Builder |
   | I2 | moves.tsv covers every file | `python3 $C/checks/coverage.py` 0 failures | Builder |
   | I3 | tests.tsv carries every old test or says why | item 5 | Builder |
   | I4 | DONE WHEN commands run as written, results stated | item 9 | Builder |
   | I5 | contracts compile together | stub workspace `cargo check` 0 errors 0 warnings | Builder |
   | J1 | quoted signatures match the code | `python3 $C/checks/check-quotes.py` | Builder |
   | J2 | no trait without a fate | `python3 $C/checks/check-ledger.py` | Builder |
   | J3 | summary matches listing | summary.md against api.txt | Builder |
   | K1 | dataflow.dot nodes match listing | factories, port, `implements`/`calls` in dataflow.dot | Builder |
   | K2 | dataflow.py passes | `python3 $C/checks/dataflow.py` 0 failures | Builder |
   | K3 | composition probe type-checks | `cargo check -p idiomatic-sh-ryo-probe` in the stub workspace with `-D warnings` | Builder |
   | L1 | no language concept | `python3 $C/checks/leaks.py` 0 leaks | Builder |
   | L2 | no linter or benchmark rule concept | leaks.py | Builder |
   | L3 | engine names no hard-coded relation or word | none named | Builder |
   | L4 | no Ryo crate reads benchmark packs | leaks.py, check-graph.py | Builder |
   | M1 | a semantic family can be added without changing the contract | knows no relation | Builder |
   | M2 | no relation assumed filled by the parser | a language or a type checker may read below the root (promise 1) | Builder |
   | M3 | repository-wide answers reach rules | nothing per-file-only in the port | Builder |
   | M4 | a whole-program phase could be added first | one corpus value per root per call serves any phase | Builder |
   | M5 | nothing semantic folded or dropped | none held | Builder |
   | N1 | wall time P1 | outputs `P1-wall` | Integrator |
   | N2 | CPU time P2 | outputs `P2-cpu` | Integrator |
   | N3 | phase clocks P3 | n/a: produces no phase clock | - |
   | N4 | start-up P4 | n/a: start-up is sdk, cli, images | - |
   | N5 | warm and one edit P5 | n/a: owns none; the `corpus.stat` landing gate holds the warm cells | - |
   | N6 | CPU samples P6 | outputs `P6-samples` | Integrator |
   | N7 | off-CPU P7 | outputs: `off_cpu_ns` per point | Integrator |
   | N8 | call time P8 | outputs: clock row per point | Integrator |
   | N9 | latency P9 | outputs: p50/p90/p99/max per point | Integrator |
   | N10 | thread utilisation P11 | n/a: no workers of its own | - |
   | N11 | start-up by crate P12 | n/a: not on the zero-file start-up path | - |
   | N12 | instructions P13, G1, `PRICE_BY_CRATE=1` command | price-root-split.py loop of item 9 | Integrator |
   | N13 | inclusive instructions P14 | outputs `P14-inclusive` | Integrator |
   | N14 | cache misses P15 | outputs `P15-cache-misses` | Integrator |
   | N15 | branch misses P16 | outputs `P16-branch-misses` | Integrator |
   | N16 | hardware counters P17 | outputs (`unsupported` on this host) | Integrator |
   | N17 | peak RSS P18 | outputs `P18-peak-rss` | Integrator |
   | N18 | peak heap P19 | outputs `P19-peak-heap` | Integrator |
   | N19 | heap at peak P20 | outputs `P20-heap-at-peak` | Integrator |
   | N20 | allocator calls P21, G3 | outputs `P21-alloc-calls`; price-malloc-calls.py loop | Integrator |
   | N21 | allocated bytes P22 | outputs `P22-alloc-bytes` | Integrator |
   | N22 | allocations independent of N | `inventory_and_read_allocations_per_file_do_not_grow_with_n` | Integrator |
   | N23 | cell crossings P24 | n/a: touches no cell | - |
   | N24 | retained bytes P25 | n/a: execute's and the store's | - |
   | N25 | page faults P26 | outputs | Integrator |
   | N26 | context switches P27 | outputs | Integrator |
   | N27 | CPU migrations P28 | outputs | Integrator |
   | N28 | syscalls by crate P29 | outputs `P29-syscalls` (the stat family); the strace line of item 9 | Integrator |
   | N29 | file bytes P30 | outputs `P30-io-bytes` (the one crate that reads source files) | Integrator |
   | N30 | kept-store size P31 | n/a: the cache's | - |
   | N31 | session counters P32 | n/a: feeds none | - |
   | N32 | node counters P33 | n/a: counts no node runs | - |
   | N33 | rows in and out P34 | outputs: counts rows carry `rows_in`, `rows_out` (`a_listed_inventory_enters_no_walk_point`) | Integrator |
   | N34 | outcomes P35 | OUTCOMES line of item 4 d; outputs counts rows | Integrator |
   | N35 | growth P36 | bench prints the three growth measures at N and 4N | Integrator |
   | N36 | micro-bench P37 covers every port method | `inventory_and_read`, `stat`, `observe_entry`, `observed` over both adapters | Builder (compiles), Integrator |
   | N37 | per-rule compile times P38 | n/a: compiles no rules | - |
   | N38 | binary size by crate P39 | outputs `P39-binary-bytes` | Integrator |
   | N39 | compile time by crate P40 | outputs `P40-compile-s` | Integrator |
   | N40 | tool: clock | outputs: clock row per point; none with `InstrumentsOff` | Integrator |
   | N41 | tool: allocations | outputs: allocations row per point | Integrator |
   | N42 | tool: counts; `corpus_enters_every_point` | tests/points.rs passes | Integrator |
   | N43 | tool: trace | outputs: a span per point | Integrator |
   | N44 | tool: instructions | outputs | Integrator |
   | N45 | tool: samples | outputs: point markers | Integrator |
   | N46 | tool: heap | outputs: heap row per point | Integrator |
   | N47 | tool: hardware | outputs (or `unsupported`) | Integrator |
   | N48 | run counters read through the adapter only | n/a: reads none of build 139's run counters | - |
   | N49 | every crossed constructor takes `I: Instruments` | both factories (api.txt FACTORIES) | Builder |
   | N50 | `CorpusPoint` enum and `From<CorpusPoint> for PointName` | api.txt USE CASES; POINTS line | Builder |
   | N51 | no point in a per-element loop | NOT MEASURED AT A POINT lines | Builder |
   | N52 | every part worth swapping is injected | SWAPPABLE PARTS lines | Builder |
   | N53 | no engine crate names a real tool or times itself | Cargo.toml has no ryo_profile; `cargo tree` line of item 9 | Integrator |
   | N54 | zero cost off: product and gate pass `InstrumentsOff` | G1 loop of item 9; edges compose | Integrator |
   | N55 | per-step points have landing-gate lines | LANDING GATE lines for `read`, `stat`, `observe_entry` | Builder |
   | N56 | PROFILE item complete | `python3 $C/checks/profiling.py static outbound/corpus` prints nothing | Builder |
   | N57 | IMPORTS names measure | sheet IMPORTS `language, measure` = MAY IMPORT | Builder |
   | N58 | no withdrawn profiling design | profiling.py static | Builder |
   | N59 | crate in every per-crate measure's output | outputs prints no `MISSING` line | Integrator |

9. DONE WHEN:
   BUILDER (in your worktree, against the stubs; these and only these finish the bead):
      RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-corpus --all-targets --all-features --offline   exits 0 with no warning
      cargo public-api -p idiomatic-sh-ryo-corpus --features fixtures -sss > /tmp/ryo_corpus.api && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_corpus /tmp/ryo_corpus.api   prints nothing (rustdoc JSON of the crate may stand in for the text)
      cargo test -p idiomatic-sh-ryo-corpus --features fixtures --no-fail-fast   every test that reaches no stub body passes, none ignored; each that panics at a stub's `todo!()` is listed by name as STUB-GAP in build-notes.md
      git grep -n -E 'globset' -- 'crates/ryo/crates/outbound/idiomatic-sh-ryo-corpus/Cargo.toml'   prints nothing (the one path-glob implementation is lint's)
      python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py static outbound/corpus   prints nothing
   INTEGRATOR (bead .26 runs these when the crate joins; not yours):
      cargo test -p idiomatic-sh-ryo-corpus --features fixtures   exits 0: the 27 in-crate test rows of tests.tsv pass by name, none ignored
      cargo bench -p idiomatic-sh-ryo-corpus --bench performance --no-run   exits 0
      cargo tree -p idiomatic-sh-ryo-corpus --edges normal --depth 1 | grep 'idiomatic-sh-ryo'   prints itself, idiomatic-sh-ryo-language and idiomatic-sh-ryo-measure only
      git grep -n -E 'std::fs::(read|metadata|File::open)' -- crates/ryo/crates/application crates/ryo/crates/inbound   prints nothing (one place reads the disk)
      for arm in b139:/workspaces/ryo-reference-images/2a207464c new:$NEW_IMAGES; do eval "$(bash /workspaces/ryo-poc-evidence/next/build/tm-int/scripts/tip-pack.sh 2a207464c)"; ONE_PATH_IMAGES=${arm#*:} strace -f -c -e trace=%stat,statx,newfstatat,fstat -o /tmp/ryo_corpus.stat.${arm%%:*} python3 -IB /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price.py gate ryo-corpus-stat-${arm%%:*} fastapi hono ripgrep; done   both runs exit 0 (findings equal), and the `total` calls of /tmp/ryo_corpus.stat.new are at or below those of /tmp/ryo_corpus.stat.b139
      tm check crates/ryo   passes crate-corpus, nu-hex-corpus and the allowlist with no new violation
      for p in fastapi dagster hono ripgrep root; do PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price-root-split.py $TAG; done   prints the ryo_corpus:: row within +0.2% of build 139 on each (a crate under 1% of the total is judged inside the total; G1)
      for p in fastapi dagster hono ripgrep root; do python3 /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price-malloc-calls.py $TAG $p; done   exits 0 on each (allocator calls no more than +0.5%, G3)
      nm --defined-only $NEW_IMAGES/tm $NEW_IMAGES/vec $NEW_IMAGES/vec_ts $NEW_IMAGES/vec_rust | grep -cE 'CorpusFake|Crossings|CountingStore|CountingAllocator'   prints 0 (G4)
      cargo bench -p idiomatic-sh-ryo-corpus --bench performance -- --sample-count 3   exits 0 and prints the three growth measures for each bench
      benchmark-collector profile crate:ryo_corpus --by-crate --observers all --out /tmp/ryo_corpus-profile   exits 0 and writes /tmp/ryo_corpus-profile/by-crate.json
      python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py outputs /tmp/ryo_corpus-profile --crate ryo_corpus   prints nothing

10. DO NOT
   - Stat a listed path in `inventory`.
   - Make a second `fstat` per read.
   - Hash bytes or add a content key (decision 15.3).
   - Walk with rayon.
   - Keep `PlatformPath`, `NativeSeparator`, `with_separator` or `separator` public.
   - Expose an adapter type.
   - Put the `FileProject` bridge here (language may not import corpus).
   - Keep the selection memo or any path glob here (lint's).
   - Add a public item or an `Option`.
   - Time, count or trace anything outside the injected adapter; import `ryo_profile`; build an adapter or a tool inside the crate.
   - Put a point inside a per-cell, per-row, per-element or per-token loop.
   - Touch any file outside this crate's folder, the files moves.tsv names, and build-notes.md (BUILD.md step 3).
   - Edit a contracts page: write a wrong instruction's fix in build-notes.md and carry on.

Decisions this page carries (DECISIONS.md, accepted 29 Nov): 15.1 corpus imports language (same-layer imports allowed when
acyclic); 15.2 one path-glob implementation, the SDK's, with select (now lint's); 15.3 no content key in FileVersion, the
cache hashes; 15.4 restore the memory adapter, the corpus fake (and the globs fake, lint's); 15.5 one fstat per read; 15.6
one corpus value per root per call, the listing an argument of `inventory`; 15.7 one port with its five calls and its
contract beside it.
