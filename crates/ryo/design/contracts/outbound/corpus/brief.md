# Build outbound/corpus

BEAD: ryo-fmx3.1.13.23.5.18            WORKTREE: /workspaces/ryo-build/corpus
BRANCH: claude/ryo-tree-corpus            PR BASE: claude/ryo-tree-plan
CRATE: crates/ryo/crates/outbound/idiomatic-sh-ryo-corpus  (library ryo_corpus)

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.5.18 | this build (the BEAD line above) | open |
| ryo-fmx3.1.13.23.4.171.19 | the spec this build follows (spec.md section 0) | open |
| none yet | any follow-up found while building (one per item in build-notes.md) | none |

## 1. Inputs

The corpus owns the files a request covers, as the disk or the caller has them: it lists them, reads one, and says
whether a path is there. It is the one place the engine touches source files. It declares one port, `CorpusPort`
(`inventory`, `read`, `stat`, `observe_entry`, `observed`), which lint, the SDK and the command line hold directly as
`Box<dyn CorpusPort>`. An edge builds one corpus value per root per call through `factory::ignore` (the disk: root,
   files
given beside it, skipped directories) or `factory::memory` (files given as text and the given project inventory), each
also handed the measuring adapter `I: Instruments`. The code is main's corpus port, its disk adapter from build 139 and
main's memory adapter and fake restored; the disk reads build 139's executor makes itself move behind the port. Picking
files by path glob is lint's, not this crate's.

Paths used below: C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts. NEW_IMAGES = the new tree's
images.sh folder. TAG = the PRICE_COMPARE_TAG the integrator gave price-line-run.py. Revisions: main = f4ae3bd802, tip =
2a207464c (build 139). CORE = crates/ryo/crates/core/src/outbound/corpus; VALUES =
   crates/ryo/crates/values/src/domain/files.

| File | What it gives you |
|---|---|
| spec.md | what the crate is: contract, requirements, behaviour, decisions |
| api.txt | the exact public interface: 66 public lines (13 USE CASES, 47 PORTS, 6 FACTORIES) |
| moves.tsv | every file or range to move, from where, and how it changes (59 rows) |
| tests.tsv | every test that must pass (30 rows) |
| sheet.md | the evidence: 5b the port, 5d how it is built, 5f no Option, 5e what stops being public, 5t files, 6 proof, 7 perf, 8 benchmarks, 9 checks, the cache's layering fix (the port, not a use case), Profiling |
| ../../BUILD.md | the shared rules, the stubs (step 3), the lint settings, the PR stack |

Your dependencies are the generated stubs (BUILD.md step 3):

1. `git -C /workspaces/idiomatic-public-benchmark show 2a207464c:crates/ryo/Cargo.lock > <scratch>/Cargo.lock`
2. `STUB_LOCK=<scratch>/Cargo.lock python3 $C/checks/stub-workspace.py $C <out>`
3. Make the crate its own workspace root (empty `[workspace]`), Ryo dependencies as absolute paths into `<out>`, build
   139's lock beside it, resolved offline. Stubs have no `fixtures` feature.

| Dependency kind | Crates |
|---|---|
| Ryo crates imported (2) | `idiomatic-sh-ryo-language` (`FilePath`, `RootPath`, `SourcePath`, `EntryObservation`, `ObservedEntryState`, `GivenProjectInventory`, `ByteSlice`, `Bytes`), `idiomatic-sh-ryo-measure` (`Instruments`) |
| Outside crates (build 139's versions) | `ignore =0.4.33`, `thiserror =2.0.20`; not rayon, not globset |
| Dev | `tempfile =3.27.0`, `divan =0.1.21`, `idiomatic-sh-ryo-measure` (leave `features = ["fixtures"]` off against the stubs; bead .26 adds it), the crate itself with `fixtures` |

Decisions in force (spec.md section 10; DECISIONS.md 15.1 to 15.7):

| # | Decision |
|---|---|
| 1 | corpus imports language (same-layer imports allowed when acyclic) |
| 2 | one path-glob implementation, the SDK's, with `select` (lint's) |
| 3 | no content key in `FileVersion`; the cache hashes |
| 4 | the memory adapter and the corpus fake restored (the globs fake is lint's) |
| 5 | one `fstat` per read |
| 6 | one corpus value per root per call, the listing an argument of `inventory` |
| 7 | one port with its five calls and its contract beside it |

## 2. Success criteria

Bar rule for every bar cell (gate-outcome.md "The rule"; BUILD.md Success): `median(new) <= median(build 139) x (1 +
   NF)`,
build 139 re-measured in the same quiet window, medians of three passes, NF the noise floor measured on build 139; never
   a
flat "+0.5%".

| ID | Criterion | Pass | Command | Who |
|---|---|---|---|---|
| S1 | compiles clean | exits 0, no warning | `RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-corpus --all-targets --all-features --offline` | Builder |
| S2 | public interface | `listing-diff.py ryo_corpus` prints nothing (66 public lines) | `cargo public-api --features fixtures` (section 5) | Builder |
| S3 | tests | tests.tsv, 30 rows: 27 in-crate test rows and the bench pass by name, none ignored; the SDK's `walk_test` and the Tastemaker rule pass when they join | `cargo test -p idiomatic-sh-ryo-corpus --features fixtures` | Builder (stub-free), Integrator |
| S4 | checklist | every applicable line of REVIEW-CHECKLIST.md A1-N59 PASS | section 4 | Builder, Integrator |
| S5 | same findings | identical to build 139 on the 12 workloads of short-check.sh and the strace price runs | short-check.sh; the strace loop of section 5 | Integrator, gate |
| S6 | stat-family syscalls (perf row 51) | `total` calls of the new arm at or below build 139's, `strace -f -c` over the fastapi, hono and ripgrep linter runs, one worker, both arms in the same run | the strace loop of section 5 | Integrator |
| S7 | G1 instructions, this crate | +0.2% or less against build 139 (a crate under 1% of the total is judged inside the total) on fastapi, dagster, hono, ripgrep, root (Callgrind exclusive Ir, gate-nocopy.md:13) | the `price-root-split.py` loop of section 5 | Integrator |
| S8 | G1 program total | +0.2% or less on the same five | the same run | Integrator, gate |
| S9 | G3 allocator calls | +0.5% or less on the same five (gate-nocopy.md:15) | the `price-malloc-calls.py` loop of section 5 | Integrator |
| S10 | G4 test-only symbols | 0 `CorpusFake`, `Crossings`, `CountingStore`, `CountingAllocator` symbols in `tm`, `vec`, `vec_ts`, `vec_rust` | the `nm` line of section 5 | Integrator |
| S11 | bar cells: CPU one worker and peak one worker (the Ruff, Oxlint, Clippy benches) | each cell `<= b139 x (1 + NF)` (table below) | gate-window.py, gate-compare.py | gate |
| S12 | Tastemaker one-worker CPU | at build 139 within its floor once that floor is measured (gate-outcome.md:117-126); floor only | the replay image's cell | gate |
| S13 | landing-gate lines (per-step points) | `corpus.read`, `corpus.observe_entry`, `corpus.stat`: +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff; for `read` the stat count unchanged, for `stat` the warm cells hold | section 3 item 6 | Integrator |
| S14 | expected improvements | none of its own (gate-outcome.md) | n/a | n/a |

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

## 3. Steps

1. CREATE THE CRATE

   Cargo.toml (moves.tsv row 3):
   - `[package] name = "idiomatic-sh-ryo-corpus"`, `[lib] name = "ryo_corpus"`.
   - `[dependencies]` idiomatic-sh-ryo-language, idiomatic-sh-ryo-measure, ignore, thiserror.
   - `[dev-dependencies]` tempfile, divan, idiomatic-sh-ryo-measure with `features = ["fixtures"]`
      (RecordingInstruments,
     CountingAllocator), idiomatic-sh-ryo-corpus with `features = ["fixtures"]`.
   - `[features] fixtures = []` (test-only: the contract and `CorpusFake`).
   - `[[bench]] name = "performance"`, `harness = false`.

   The tree:

   ```text
   idiomatic-sh-ryo-corpus/
   ├── Cargo.toml                      # manifest: language, measure, ignore, thiserror; feature fixtures (test support)
   ├── benches/                        # benchmarks only; never built into the product
   │   ├── performance.rs              # the divan main with the corpus module
   │   └── performance/                 # the bench modules
   │       └── corpus/                  # the corpus workload
   │           └── bench.rs            # inventory_and_read, stat, observe_entry, observed over Ignore and Memory, at N and 4N
   ├── tests/                          # tests that need their own process
   │   ├── points.rs                   # corpus_enters_every_point, a_listed_inventory_enters_no_walk_point
   │   └── allocation.rs               # inventory_and_read_allocations_per_file_do_not_grow_with_n
   └── src/                            # the crate's code: one outbound port
       ├── lib.rs                      # `pub mod outbound; #[cfg(test)] mod cases;` and the flat re-export of api.txt's items
       ├── cases.rs                    # the case-table harness, test only
       ├── outbound.rs                 # module file: `pub mod corpus;`
       └── outbound/                    # the adapters to outside libraries
           ├── corpus.rs               # module file: interface, errors, factory, types public; adapters crate-private; fixtures gated
           └── corpus/                 # the port: the files a request covers
               ├── interface.rs        # CorpusPort, its five calls
               ├── types.rs            # CorpusEntry, CorpusFile, CorpusInput, CorpusInventory, CorpusListing, ExecutablePermission, FileIdentity, DeviceNumber, InodeNumber, FileOrigin, FileSize, FileVersion, InputReadFailure, Nanoseconds, PathStat, SkippedDirectories, Stamp, StampedEntry, CorpusPoint and From<CorpusPoint> for PointName
               ├── types/               # types with their own files
               │   ├── file_bytes.rs   # module file for FileBytes
               │   └── file_bytes/      # the shared-bytes value and its test
               │       ├── value.rs    # FileBytes: shared bytes behind a private Arc<[u8]>
               │       └── value_test.rs # file_bytes_clone_is_a_handle
               ├── errors.rs           # CorpusError
               ├── factory.rs          # ignore, memory: the two builders an edge calls
               ├── fixtures.rs         # module file: `pub mod contract; pub mod fake; #[cfg(test)] mod fake_test;`
               ├── fixtures/           # test support behind `fixtures`
               │   ├── contract.rs     # check(&impl CorpusPort): the cases every implementation runs
               │   ├── fake.rs         # CorpusFake: a fake corpus for tests here and in other crates
               │   └── fake_test.rs    # the fake's tests, among them the only test of Unstable
               ├── adapters.rs         # module file: `pub(super) mod ignore; pub(super) mod memory;`
               └── adapters/            # one folder per adapter
                   ├── ignore.rs       # module file of the disk adapter
                   ├── ignore/         # the disk: a parallel ignore walk, one fstat per read
                   │   ├── adapter.rs  # CorpusIgnoreAdapter (under 400 lines)
                   │   ├── adapter_test.rs # its case rows and the disk-call tests
                   │   ├── constants.rs # separator() and the adapter's constants
                   │   ├── types.rs    # BytesRead, Stability, PlatformPath (private); From<&std::fs::Metadata> for Stamp; From<PlatformPath<'_>> for FilePath
                   │   ├── fixtures.rs # module file of the adapter's fixtures
                   │   └── fixtures/   # inventory, listed, permissions, reading, walking
                   ├── memory.rs       # module file of the memory adapter
                   └── memory/         # files given as text: no disk call
                       ├── adapter.rs  # CorpusMemoryAdapter
                       ├── adapter_test.rs # its 2 test functions over 11 rows
                       └── constants.rs # the adapter's constants
   ```

   `lib.rs`: `pub mod outbound; #[cfg(test)] mod cases;` and the flat `pub use` of every type, error and value api.txt
      names
   at `ryo_corpus::<Item>`. `corpus.rs`: `pub mod interface; pub(crate) mod adapters; pub mod errors; pub mod factory;
      pub mod
   types; #[cfg(any(test, feature = "fixtures"))] pub mod fixtures;`. No `src/inbound/`, no `path_globs`.

2. MOVE THE CODE (moves.tsv, 59 rows)

   Counts: 5 path-only, 8 signature, 14 rewritten, 10 restored-main, 22 left-behind = 59.

   | Source (rev:path:lines) | Destination | Change | What changes |
   |---|---|---|---|
   | - | Cargo.toml, src/lib.rs, src/outbound.rs | rewritten (3) | as item 1 |
   | tip core/src/cases.rs | src/cases.rs | path-only | the case harness, `#[cfg(test)]` |
   | main CORE/interface.rs | corpus/interface.rs | signature | `CorpusPort`, main's name and place: `inventory(CorpusListing)` (the listing is the argument), `read(&CorpusEntry) -> Result<FileVersion, CorpusError>` (the bytes are handed out, not written into a caller buffer), `stat` as main, `observe_entry(SourcePath<'_>) -> ObservedEntryState` (memoised per value), new `observed(&mut Vec<EntryObservation>)` |
   | tip CORE.rs | src/outbound/corpus.rs | signature | the module lines of item 1 |
   | tip CORE/types.rs | corpus/types.rs | rewritten | CorpusInventory, SkippedDirectories, PathStat (`Found(StampedEntry)`, `Missing`); new Stamp, StampedEntry, FileOrigin, FileIdentity, DeviceNumber, InodeNumber, FileVersion |
   | main VALUES/types.rs:1-95 | corpus/types.rs | signature | ExecutablePermission, CorpusInput, InputReadFailure, CorpusFile, CorpusListing, Nanoseconds, FileSize moved from values; `CorpusEntry` becomes an enum |
   | tip executor check_session/replay/stored/request_answers.rs:29-60 | corpus/types.rs | rewritten | the store's `Stamp` and `from_metadata` become `Stamp { origin, size, executable }`; its hashing and `older_than` stay out (no stamp rule) |
   | -; main VALUES/types.rs:82-85 | types/file_bytes.rs; file_bytes/value.rs | rewritten (2) | `FileBytes` with a private shared field (`Arc<[u8]>`, perf row 50), `bytes() -> ByteSlice`, `From<Bytes>`, `Clone` a handle |
   | tip CORE/errors.rs | corpus/errors.rs | signature | `CorpusError { Missing, Unreadable, Unstable, TooLarge }`; `Missing` new (absence from the read, row 51); fields typed |
   | main CORE/factory.rs | corpus/factory.rs | restored-main | `ignore(root, beside, skipped, I)` and `memory(files, inventory, I)`; both `-> impl CorpusPort` (no public adapter type) |
   | main CORE/adapters.rs | corpus/adapters.rs | restored-main | two `pub(super) mod` lines: ignore, memory |
   | tip CORE/adapters/ignore.rs, ignore/constants.rs, ignore/fixtures.rs, ignore/fixtures/** | same names | path-only (4) | constants gain `separator()`; listed.rs expects no stat of listed paths |
   | tip CORE/adapters/ignore/adapter.rs | same | rewritten | `CorpusIgnoreAdapter`: parallel `ignore` walk kept (`build_parallel`, :106); `listed` (:159) goes: a listed inventory makes no syscall (row 51); `read`: one `fstat`, one byte past the size (:293), stamp checked only for `Stamped` (decision 15.5; the :285/:296 pair goes), `Missing` on NotFound with the host's text; `observe_entry` memoised per path in a Mutexed map; `observed` lists the disk lookups; a `#[cfg(test)]` instance-owned disk-call counter field |
   | tip executor check_session.rs:707-725 | ignore/adapter.rs | rewritten | the disk part of `versions` (`std::fs::read` :744, stat and identity :782-789) becomes `read` and `Stamp`'s identity; the slot grouping stays with application/execute |
   | tip executor check_session/project.rs:284-289,300-337,583-628 | ignore/adapter.rs | rewritten | `Authority::Disk`, `observe`, `Environment`'s memo, `physical`, `observed` become `observe_entry`/`observed`; `Authority::Given` is the memory adapter |
   | main VALUES/service.rs; main VALUES/constants.rs | ignore/adapter.rs; ignore/constants.rs | signature (2) | `with_separator`, `input_path`, `separator()` private |
   | tip CORE/adapters/ignore/types.rs | same | signature | the private `Stamp` gives way to the public one; `BytesRead`, `Stability` kept; plus the two `From` impls |
   | tip CORE/adapters/ignore/adapter_test.rs | same | signature | the 17 rows over `FileVersion`; not-there answers `CorpusError::Missing` |
   | main VALUES/service_test.rs | ignore/adapter_test.rs | rewritten | its 3 separator rows join the adapter's case table |
   | main CORE/adapters/memory.rs, memory/adapter.rs, memory/constants.rs, memory/adapter_test.rs | same | restored-main (4) | `CorpusMemoryAdapter`: files indexed by path; a given file's stamp made once (`FileOrigin::Given`); bytes handed out as `FileBytes` clones of one buffer; 2 test functions over 11 rows |
   | main CORE/fixtures.rs, fixtures/fake.rs, fixtures/fake_test.rs | same | restored-main (3) | `CorpusFake` behind `fixtures`, fields private and named (`listing: FakeListing { Lists, Fails }`, a private read counter); derives Debug, Default |
   | tip CORE/fixtures/contract.rs | same | rewritten | `pub fn check(&impl CorpusPort)`: the 5 rows restated to FileVersion and Missing, plus the new contract rows; `Scenario`, `CASES` private |
   | tip core/benches/performance/corpus/bench.rs | benches/performance/corpus/bench.rs | rewritten | 200-file tree, list and read every file; `read` returns a FileVersion |
   | main core/benches/performance/corpus/bench.rs:44 | same | restored-main | the `Memory` variant |
   | - | benches/performance.rs | rewritten | the divan main with the corpus module |

   Left behind (22 rows):

   | File or range | Why |
   |---|---|
   | main VALUES/types.rs:96-148 | PlatformPath, NativeSeparator (private to the ignore adapter); FileNumber, SourceView, Glob, MatchCandidate, Hits, GlobsMatcher, Matching leave this concept |
   | main VALUES.rs (values' module file) | values dissolves |
   | tip CORE/factory.rs, tip CORE/adapters/memory.rs (orphan) | main's are restored |
   | main matching interface.rs:49-57 | `compile_globs`, `parse_glob`, `match_globs`: lint's globset adapter; the rest is domain/operators' |
   | tip CORE/adapters.rs, fixtures.rs, interface.rs (3) | built from main's copy |
   | tip execution outbound/matching.rs and matching/** (9) | the path globs, lint's work order |
   | tip VALUES.rs, files/constants.rs, service.rs, service_test.rs, types.rs (5) | built from main's copy |

   Also staying out (moved by other work orders): executor `Source::seen`/`is_absent` (absence comes from the read),
   `impl FileProject for Environment` (application/execute, decision 15.1), `host_columns::executable`
      (`Stamp.executable`),
   the slot grouping of `versions` (execute), the SDK's `CallCache` and `PathFilter` (inbound/lint).

3. MATCH THE INTERFACE (api.txt, 66 public lines: 13 USE CASES, 47 PORTS, 6 FACTORIES)

   | Kind | Items |
   |---|---|
   | USE CASES (13) | no use-case trait. `CorpusPoint` and its 6 variants (`Inventory`, `InventoryWalk`, `Read`, `Stat`, `ObserveEntry`, `Observed`), 5 derive impls, `From<CorpusPoint> for ryo_measure::instruments::types::PointName` |
   | PORTS (47) | `ryo_corpus::outbound::corpus::interface::CorpusPort: Send + Sync` and its 5 methods; `CorpusEntry` (`Listed`, `Stamped`); `CorpusError` (4 variants); `CorpusInput` (3 variants); `CorpusInventory`; `CorpusListing` (`Listed`, `Walked`); `FileIdentity`; `FileOrigin` (`Disk`, `Given`); `FileSize`; `FileVersion`; `InputReadFailure`; `Nanoseconds`; `PathStat` (`Found`, `Missing`); `Stamp`; `StampedEntry`; `DeviceNumber`; `InodeNumber`; `ExecutablePermission` (4 variants); `FileBytes` with `bytes`, `From<Bytes>`, `Clone`; `outbound::corpus::fixtures::contract::check` (behind `fixtures`) |
   | FACTORIES (6) | `CorpusFile`, `SkippedDirectories`, `factory::ignore<I>`, `factory::memory<I>`, `fixtures::fake::CorpusFake` and `impl CorpusPort for CorpusFake` (behind `fixtures`) |

   Not public: both adapters (`pub(crate)`, no `CorpusAdapter`); `PlatformPath`, `NativeSeparator`, `with_separator`,
   `separator`; `ListedNumber`; everything under NO LONGER PUBLIC of api.txt; no public line holds an `Option`.

4. WIRE ITS DEPENDENCIES

   | Constructor | Takes | Composed by |
   |---|---|---|
   | `factory::ignore<I: Instruments>(RootPath, Vec<CorpusFile>, SkippedDirectories, I)` | the root, files given beside the disk, skipped directories, the measuring adapter | edges/sdk and edges/cli (boxed into lint's `disk_corpus`), the probe; once per root per call |
   | `factory::memory<I: Instruments>(Vec<CorpusFile>, GivenProjectInventory, I)` | files given as text, the given project inventory, the measuring adapter | edges/sdk and edges/cli (lint's `given_corpus`), tests |
   | `CorpusFake` (fixtures) | nothing | tests in this crate and others |

   `I` is generic, never `dyn`. Callers hold `Box<dyn CorpusPort>`, crossed once per root and once per file.

   Never built or reached for inside the crate: a thread pool (no rayon; the `ignore` walk runs its own threads as on
   build 139); a content hash or key (decision 15.3); a clock or allocator counter; a measuring adapter; another crate's
   service; the `FileProject` bridge (execute's: language may not import corpus); the path-glob selection memo (lint's);
   a global or static (the disk-call counter is an instance field, `stateless-adapters`).

   No flags. The only feature is the test-only `fixtures` (listed in `test-only-features`, flags-audit F15). No
   environment read, no mode or boolean argument, no `cfg` switch beyond `test` and `fixtures`.

   | Build 139 mechanism | What replaces it |
   |---|---|
   | the executor's `Authority::{Disk, Given}` enum, switched per request | two adapters, `ignore` and `memory`, picked by the edge |
   | `listed` (a stat per named file) | a listed inventory is the caller's paths, no syscall |
   | the before-and-after `fstat` pair (main) | one `fstat` per read (decision 15.5) |
   | `CorpusListing::{Listed, Walked}`, lint's `Corpus::{Given, Disk}` | kept: data (the request's files), not a switch (flags-audit section 6) |
   | F7: the whole-call memo conditioned on `Corpus::Given` | lint's (latent), nothing here |

   Swappable part taken instead: the corpus itself (disk or given), picked by the edge. Measuring: item 6. Default
   compositions pass `InstrumentsOff`.

5. WRITE THE TESTS (tests.tsv, 30 rows: 6 carried, 10 restated, 14 new)

   In this crate: 27 test rows and the bench. Held elsewhere: the SDK's `walk_test` `succeeds` (inbound/lint carries it)
      and
   the Tastemaker rule `io-at-boundary`.

   | Test | Proves | carried / restated / new |
   |---|---|---|
   | contract (fixtures/contract.rs), run over ignore, memory and the fake: `every_file_listed_reads_back_with_the_size_listed`, `every_file_listed_stats_as_it_is_listed`, `every_file_listed_is_observed_as_a_file`, `a_file_that_is_not_listed_is_refused` | the port's cases | restated |
   | `a_path_where_no_file_is_stats_as_none` (contract) | a missing path | carried |
   | `a_given_path_is_observed_without_the_disk`, `a_given_file_is_handed_out_shared`, `no_stamp_is_made_up` (contract) | given files, shared bytes, no invented stamp | new |
   | `a_listed_inventory_makes_no_syscall`, `the_disk_is_asked_once_per_path_and_observed_lists_exactly_those`, `a_path_has_one_identity_under_two_corpus_values`, `a_read_checks_one_fstat_against_the_bytes_and_the_entrys_stamp` (ignore/adapter_test.rs, counted by the adapter's `#[cfg(test)]` disk-call counter) | disk calls | new |
   | ignore adapter rows (ignore/adapter_test.rs): `succeeds` | the disk adapter | carried |
   | ignore adapter rows: `refuses` (unstable reads, not-there refused), `succeeds` (3 separator rows), `succeeds` (15 rows), `refuses` (2 rows), `succeeds` (3 rows, main's copy) | the disk adapter | restated |
   | memory adapter (memory/adapter_test.rs): `succeeds` (contract and 10 rows), `refuses` (`a_file_not_given_is_refused`) | the memory adapter | carried |
   | fake (fixtures/fake_test.rs): `succeeds`, `a_file_that_changes_while_it_is_read_is_refused_as_unstable` (the only test of `Unstable`) | the fake | carried |
   | `file_bytes_clone_is_a_handle` (file_bytes/value_test.rs) | shared bytes | new |
   | `observe_entry_allocates_nothing_per_lookup` (ignore/adapter_test.rs); `inventory_and_read_allocations_per_file_do_not_grow_with_n` (tests/allocation.rs, `CountingAllocator`, N and 4N files) | allocation (F3, N22) | new |
   | `a_listed_inventory_enters_no_walk_point`, `corpus_enters_every_point` (tests/points.rs, `RecordingInstruments::new()`) | points (N34, N42) | new |
   | `corpus workload (divan: inventory_and_read, stat, observe_entry, observed over Ignore and Memory)` | the bench | restated |
   | `succeeds` (edges/sdk lint/walk_test.rs, accounted by inbound/lint); `tastemaker: io-at-boundary` (no file system outside `**/adapters/**`) | held elsewhere | new |

6. PROFILE
   TAKES INSTRUMENTS: `factory::ignore`, `factory::memory`, each `I: ryo_measure::instruments::interface::Instruments`
      (generic,
      never dyn); the edge hands a clone of its adapter (`ryo_measure::InstrumentsOff` in the product and gate images)
   POINTS: `corpus.inventory` (`Inventory`); `corpus.inventory.walk` (`InventoryWalk`); `corpus.read` (`Read`) (per
      step);
      `corpus.stat` (`Stat`) (per step); `corpus.observe_entry` (`ObserveEntry`) (per step); `corpus.observed`
         (`Observed`)
   OUTCOMES: `instruments.outcome(point, OutcomeName)`, each a constant in types.rs: at `corpus.read`: `read`,
      `missing`,
      `unreadable`, `unstable`, `too_large`; at `corpus.stat`: `found`, `missing`; at `corpus.observe_entry`: `file`,
      `directory`, `nothing`
   NOT MEASURED AT A POINT: per element, measured out of process by crate:
      the inventory: one walked entry's metadata: none: per-element
      the inventory: a listed path observed (`observed`): none: per-element
      the read: the stability check (`agree`): none: per-element
      `FileBytes::bytes` (the bytes lent): none: per-element
   SWAPPABLE PARTS: the corpus itself (disk or given): the edge picks `ignore` or `memory`; callers hold `Box<dyn
      CorpusPort>`;
      the walker stays private: one implementation (profiling-beads/15-corpus.md:27-28)
   OWNS: P29 (stat family, perf row 51)
   BENCH: benches/performance.rs (divan, harness = false) through the public factories (`ignore`, `memory`) with
      `InstrumentsOff::new()` and the fixtures: `inventory_and_read`, `stat`, `observe_entry`, `observed`, over both
      adapters, each at N and 4N printing ns-per-element, ns-per-element-4n, growth-percent
   LANDING GATE:
      `corpus.read` (per file version): +0.2% instructions or less against build 139 on fastapi and dagster, with
         InstrumentsOff; the stat-family syscall count (`strace -f -c`, row 51) unchanged.
      `corpus.observe_entry` (per project lookup): +0.2% instructions or less against build 139 on fastapi and dagster,
         with InstrumentsOff.
      `corpus.stat` (per path checked on a warm run): +0.2% instructions or less against build 139 on fastapi and
         dagster,
         with InstrumentsOff; the warm cells (P5) hold.
   MAY IMPORT: language (idiomatic-sh-ryo-language), measure (idiomatic-sh-ryo-measure); dev: idiomatic-sh-ryo-measure
      with features ["fixtures"] (RecordingInstruments, CountingAllocator)
   DONE WHEN: (INTEGRATOR, bead .26, once benchmarks (.25) has joined; repeated in section 5)
      cargo bench -p idiomatic-sh-ryo-corpus --bench performance -- --sample-count 3
         exits 0 and prints the three growth
         measures for each bench
      benchmark-collector profile crate:ryo_corpus --by-crate --observers all --out /tmp/ryo_corpus-profile
         exits 0 and
         writes /tmp/ryo_corpus-profile/by-crate.json
      python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py static \
         outbound/corpus &&
         python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py outputs
         /tmp/ryo_corpus-profile --crate ryo_corpus   prints nothing

7. HOLD THE PERFORMANCE

   | Perf gain | Where | Depends on |
   |---|---|---|
   | row 50: file versions shared by inode; bytes shared, not copied | one corpus value per root per call; `FileBytes` (`Arc<[u8]>`); `Stamp.origin`'s `FileIdentity` | `FileVersion.bytes: FileBytes`, `FileOrigin::Disk { identity }`; the content half is execute's |
   | row 51: a listed inventory makes no syscall; absence from the read | `CorpusIgnoreAdapter::inventory` (Listed), `read` (`Missing`), one `fstat` | `inventory(CorpusListing)`, `CorpusError::Missing` |
   | row 4: a project environment only for files whose language uses the project | `observe_entry` memoised per path, asked only by a `FileProject` lookup | `observe_entry(SourcePath<'_>) -> ObservedEntryState` |
   | row 10: keys only when the cache keeps | no content hash in a read (decision 15.3) | `Stamp`, one type; no key in `FileVersion` |

   Mechanisms not to change (mechanisms.md): M30 (a read computes no content hash, RELOCATE); M32 (lint holds the one
      path-glob
   implementation, so none here). The `read` path keeps build 139's one read per file version inside the worker.

   How each Success perf criterion is measured (all Integrator):

   | Criterion | Command (section 5) | Workload |
   |---|---|---|
   | stat-family syscalls | the `strace -f -c` loop over price.py gate, arms b139 and new | fastapi hono ripgrep |
   | G1 | `PRICE_BY_CRATE=1 MECH_PROJECT=$p ... price-root-split.py $TAG` | fastapi dagster hono ripgrep root |
   | G3 | `price-malloc-calls.py $TAG $p` | fastapi dagster hono ripgrep root |
   | G4 | `nm --defined-only` over the four images | tm vec vec_ts vec_rust |
   | CPU and peak cells | the gate's gate-window.py and gate-compare.py (gate-outcome.md:71-78) | the eight benches |
   | growth | `cargo bench ... --sample-count 3` | the crate's bench at N and 4N |

   The benchmarks that prove it:

   | Benchmark | Proves | Command | Who |
   |---|---|---|---|
   | `benches/performance.rs` (divan) | every port call over both adapters, linear growth; Asymptote `performance/corpus` lock; builds and prints the three growth measures per bench | `cargo bench -p idiomatic-sh-ryo-corpus --bench performance --no-run`; then `-- --sample-count 3` | Builder compiles (`cargo check --all-targets`), Integrator runs |
   | linter images `vec`, `vec_ts`, `vec_rust` under strace | the read path makes no more stat-family calls than build 139: new `total` at or below b139's; findings equal | the `strace` loop of section 5 | Integrator |
   | Ruff, Oxlint, Clippy linter benches (gate window) | CPU and peak of the read path no worse; exit 0, no cell FAILs | `bash -c "$W python3 -IB $E/build/tm-int/scripts/gate-window.py gate<rev> b139=$R new=<images>@<rev>"`, then `python3 -IB $E/build/tm-int/scripts/gate-compare.py gate<rev>` (gate-outcome.md:71-78) | gate |
   | linter parity (Ruff 12,770 cases, Oxlint 2,644, Clippy 1,015) | every file still read: scores equal build 139's | `python3 /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/three-scores.py` (BUILD.md Success) | gate |
   | 12-workload findings | the same files read, the same findings; exits 0, every step PASS | `bash /workspaces/ryo-poc-evidence/next/build/ports/short-check.sh $REV --images $NEW_IMAGES` | Integrator per layer, gate |
   | price-line instructions by crate | G1 for `ryo_corpus` and the total, within +0.2% on each | the `price-root-split.py` loop of section 5 | Integrator |
   | price-malloc-calls | G3, exit 0 on each | the `price-malloc-calls.py` loop of section 5 | Integrator |
   | allocation tests | per-file allocation constant at N and 4N; memo hit allocates nothing | `cargo test -p idiomatic-sh-ryo-corpus --features fixtures --test allocation` and `observe_entry_allocates_nothing_per_lookup` | Integrator |
   | Tastemaker replay image (`tm --tm-batch`) | one-worker CPU through the new SDK, at build 139 within its floor (floor measured first) | the gate window | gate |

   `benchmark-collector`, `benchmark_contracts` and the retention matrix do not reach this crate (their "corpus" is a
   benchmark project).

8. TASTEMAKER

   | Entry | What it holds |
   |---|---|
   | `crate-corpus` | package idiomatic-sh-ryo-corpus, library ryo_corpus, at crates/outbound/idiomatic-sh-ryo-corpus |
   | `nu-hex-corpus` | nu-hex 0.4.0 layers inside the crate |
   | `internal-package-allowlist` | the crate's Cargo.toml: `allowed-packages = ["idiomatic-sh-ryo-language", "idiomatic-sh-ryo-measure"]` |
   | nu-hex's `idiomatic.arch/io-at-boundary` | promise 1 (one place touches source files): no file system outside `**/adapters/**`, with the INTEGRATOR `git grep` of section 5 |
   | `stateless-adapters`, `test-only-features` (its `fixtures`), `service-takes-instruments`, `instruments-composed-at-edge`, `no-local-timing`, `factory-calls`, `file-length` | the shared rules that reach it |

## 4. Checklist

"outputs" = `python3 $C/checks/profiling.py outputs /tmp/ryo_corpus-profile --crate ryo_corpus` prints nothing for the
line's measure (Integrator). Lines marked n/a: profiling.md section 3 gives `n` for corpus.

| Line | Check | Pass condition and how to verify | Who |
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
| D2 | every file a concept dir plus primitive name | `python3 $C/checks/check-files.py $C` prints nothing; the tree of section 3 item 1 | Builder |
| D3 | behaviour one trait in interface.rs, impl in service.rs, no I/O in domain | a port and its adapters; no domain concept | Builder |
| D4 | no file over the length rule, no catch-all names | ignore/adapter.rs under 400 lines (two impls in ignore/types.rs) | Integrator (`tm check`) |
| D5 | imports only what directions allow | `python3 $C/checks/check-graph.py`; IMPORTS `language, measure` = MAY IMPORT | Builder |
| E1 | no open tm-violations row | V13, V26, V41, V63, V64, V75 FIXED | Builder |
| E2 | `crate-corpus` and spec entry exist at the new path | section 3 item 8 entries; `tm check crates/ryo` | Integrator |
| E3 | rules hard-coding old paths have new versions | none; `io-at-boundary` reads `**/adapters/**` | Builder |
| E4 | new rules relied on are drafted | `io-at-boundary` exists; section 10 rules drafted in tm-entries.md | Builder |
| F1 | every live gain names a listing item | section 3 item 7 table | Builder |
| F2 | hot data stays in the store | no cells; bytes shared by `FileBytes` | Builder |
| F3 | allocation tests where hot data is touched | `file_bytes_clone_is_a_handle`, `observe_entry_allocates_nothing_per_lookup`, `inventory_and_read_allocations_per_file_do_not_grow_with_n` | Integrator |
| F4 | PERF names cells, bar rule, G1, improvements | Success tables of this page ("none of its own") | Builder |
| G1 | benchmarks reaching the crate still build | `cargo bench -p idiomatic-sh-ryo-corpus --bench performance --no-run`; benchmarks/sheet.md part 5 (e) | Integrator |
| G2 | stderr keys and events the gate reads still produced | none are the crate's; the strace count is the gate line | Integrator |
| H1 | "Owns" is one thing | "the files a request covers" | Builder |
| H2 | each lever changeable inside this crate | rows 51 and 50's inode half land inside corpus alone | Builder |
| I1 | no open choice; DONE WHEN lines are commands | `python3 $C/checks/check-workorders.py $C` prints nothing for corpus | Builder |
| I2 | moves.tsv covers every file | `python3 $C/checks/coverage.py` 0 failures | Builder |
| I3 | tests.tsv carries every old test or says why | section 3 item 5 | Builder |
| I4 | DONE WHEN commands run as written, results stated | section 5 | Builder |
| I5 | contracts compile together | stub workspace `cargo check` 0 errors 0 warnings | Builder |
| J1 | quoted signatures match the code | `python3 $C/checks/check-quotes.py` | Builder |
| J2 | no trait without a fate | `python3 $C/checks/check-ledger.py` | Builder |
| J3 | spec matches listing | spec.md section 5 against api.txt | Builder |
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
| N12 | instructions P13, G1, `PRICE_BY_CRATE=1` command | price-root-split.py loop of section 5 | Integrator |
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
| N28 | syscalls by crate P29 | outputs `P29-syscalls` (the stat family); the strace line of section 5 | Integrator |
| N29 | file bytes P30 | outputs `P30-io-bytes` (the one crate that reads source files) | Integrator |
| N30 | kept-store size P31 | n/a: the cache's | - |
| N31 | session counters P32 | n/a: feeds none | - |
| N32 | node counters P33 | n/a: counts no node runs | - |
| N33 | rows in and out P34 | outputs: counts rows carry `rows_in`, `rows_out` (`a_listed_inventory_enters_no_walk_point`) | Integrator |
| N34 | outcomes P35 | OUTCOMES line of section 3 item 6; outputs counts rows | Integrator |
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
| N53 | no engine crate names a real tool or times itself | Cargo.toml has no ryo_profile; `cargo tree` line of section 5 | Integrator |
| N54 | zero cost off: product and gate pass `InstrumentsOff` | G1 loop of section 5; edges compose | Integrator |
| N55 | per-step points have landing-gate lines | LANDING GATE lines for `read`, `stat`, `observe_entry` | Builder |
| N56 | PROFILE item complete | `python3 $C/checks/profiling.py static outbound/corpus` prints nothing | Builder |
| N57 | IMPORTS names measure | sheet IMPORTS `language, measure` = MAY IMPORT | Builder |
| N58 | no withdrawn profiling design | profiling.py static | Builder |
| N59 | crate in every per-crate measure's output | outputs prints no `MISSING` line | Integrator |

## 5. Done when

9. DONE WHEN:
   BUILDER (in your worktree, against the stubs; these and only these finish the bead):
      RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-corpus --all-targets --all-features --offline
         exits 0 with no warning
      cargo public-api -p idiomatic-sh-ryo-corpus --features fixtures -sss > /tmp/ryo_corpus.api && python3 \
         /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_corpus \
         /tmp/ryo_corpus.api
         prints nothing (rustdoc JSON of the crate may stand in for the text)
      cargo test -p idiomatic-sh-ryo-corpus --features fixtures --no-fail-fast
         every test that reaches no stub body passes, none ignored; each that panics at a stub's `todo!()` is listed by
         name as STUB-GAP in build-notes.md
      git grep -n -E 'globset' -- 'crates/ryo/crates/outbound/idiomatic-sh-ryo-corpus/Cargo.toml'
         prints nothing (the one path-glob implementation is lint's)
      python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py static \
         outbound/corpus
         prints nothing
   INTEGRATOR (bead .26 runs these when the crate joins; not yours):
      cargo test -p idiomatic-sh-ryo-corpus --features fixtures
         exits 0: the 27 in-crate test rows of tests.tsv pass by name, none ignored
      cargo bench -p idiomatic-sh-ryo-corpus --bench performance --no-run   exits 0
      cargo tree -p idiomatic-sh-ryo-corpus --edges normal --depth 1 | grep 'idiomatic-sh-ryo'
         prints itself, idiomatic-sh-ryo-language and idiomatic-sh-ryo-measure only
      git grep -n -E 'std::fs::(read|metadata|File::open)' -- crates/ryo/crates/application crates/ryo/crates/inbound
         prints nothing (one place reads the disk)
      for arm in b139:/workspaces/ryo-reference-images/2a207464c new:$NEW_IMAGES; do eval "$(bash \
         /workspaces/ryo-poc-evidence/next/build/tm-int/scripts/tip-pack.sh 2a207464c)"; ONE_PATH_IMAGES=${arm#*:} \
         strace -f -c -e trace=%stat,statx,newfstatat,fstat -o /tmp/ryo_corpus.stat.${arm%%:*} python3 -IB \
         /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price.py gate ryo-corpus-stat-${arm%%:*} fastapi \
         hono ripgrep; done   both runs exit 0 (findings equal), and the `total` calls of /tmp/ryo_corpus.stat.new are \
         at or below those of /tmp/ryo_corpus.stat.b139
      tm check crates/ryo   passes crate-corpus, nu-hex-corpus and the allowlist with no new violation
      for p in fastapi dagster hono ripgrep root; do PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 \
         /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price-root-split.py $TAG; done
         prints the ryo_corpus:: row within +0.2% of build 139 on each (a crate under 1% of the total is judged inside
         the total; G1)
      for p in fastapi dagster hono ripgrep root; do python3 \
         /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price-malloc-calls.py $TAG $p; done
         exits 0 on each (allocator calls no more than +0.5%, G3)
      nm --defined-only $NEW_IMAGES/tm $NEW_IMAGES/vec $NEW_IMAGES/vec_ts $NEW_IMAGES/vec_rust | grep -cE \
         'CorpusFake|Crossings|CountingStore|CountingAllocator'
         prints 0 (G4)
      cargo bench -p idiomatic-sh-ryo-corpus --bench performance -- --sample-count 3
         exits 0 and prints the three growth measures for each bench
      benchmark-collector profile crate:ryo_corpus --by-crate --observers all --out /tmp/ryo_corpus-profile
         exits 0 and writes /tmp/ryo_corpus-profile/by-crate.json
      python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py outputs \
         /tmp/ryo_corpus-profile --crate ryo_corpus
         prints nothing

## 6. If the work order is wrong

1. Stop on that item only.
2. Write the exact fix (file, line, replacement text) in `build-notes.md` beside this brief.
3. Carry on with the rest. The PM folds the fix into the contracts; never edit them yourself.

## 7. Do not

10. DO NOT:

| Rule |
|---|
| stat a listed path in `inventory` |
| make a second `fstat` per read |
| hash bytes or add a content key (decision 15.3) |
| walk with rayon |
| keep `PlatformPath`, `NativeSeparator`, `with_separator` or `separator` public |
| expose an adapter type |
| put the `FileProject` bridge here (language may not import corpus) |
| keep the selection memo or any path glob here (lint's) |
| add a public item; use `Option` in a public signature, a bare primitive, or any allowance (`#[allow]`, `#[expect]`, allowlist) |
| time, count or trace anything outside the injected adapter; import `ryo_profile`; build an adapter or a tool inside the crate |
| put a point inside a per-cell, per-row, per-element or per-token loop |
| touch any file outside this crate's folder, the files moves.tsv names, and build-notes.md (BUILD.md step 3) |
| edit a contracts page: write a wrong instruction's fix in build-notes.md and carry on |
