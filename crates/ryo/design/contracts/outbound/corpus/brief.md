# Build outbound/corpus

BEAD: ryo-fmx3.1.13.23.5.18            WORKTREE: /workspaces/ryo-build/corpus
BRANCH: claude/ryo-tree-corpus            PR BASE: claude/ryo-tree-language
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
(`inventory`, `read`, `root`, `stat`, `executable`, `missing_contribution`, `observe_entry`, `observed`).
Share a given corpus only for equal roots, ordered effective files (bytes and permission), entry evidence and
completeness.
Lint normalizes its overlays before the factory. Both adapters reopen the missing slot under its source root.
The generic caller retains listed paths by Arc and passes borrowed entries to read.
It uses a sized, statically dispatched visitor for sorted physical proofs.
Lint holds the port through a generic parameter. An edge builds one corpus value per effective authority per call
through `factory::ignore` (the
disk: root, files given beside it, skipped directories) or `factory::memory` (files given as text and the given project
inventory), each also handed the measuring adapter `I: Instruments`. The code is main's corpus port, its disk adapter
from build 139 and main's memory adapter and fake restored; the disk reads build 139's executor makes itself move behind
the port. Picking files by path glob is lint's, not this crate's.

Paths used below: $C, $S and $G as BUILD.md "Paths" defines them. NEW_IMAGES = the new tree's
images.sh folder. TAG = the PRICE_COMPARE_TAG the integrator gave price-line-run.py. Revisions: main = f4ae3bd802, tip =
2a207464c (build 139). CORE = crates/ryo/crates/core/src/outbound/corpus; VALUES =
   crates/ryo/crates/values/src/domain/files.

| File | What it gives you |
|---|---|
| spec.md | what the crate is: contract, requirements, behaviour, decisions |
| api.txt | the exact public interface: 82 public lines (0 USE CASES, 78 PORTS, 4 FACTORIES) |
| moves.tsv | every file or range to move, from where, and how it changes (61 rows) |
| tests.tsv | every test that must pass (37 rows) |
| sheet.md | the evidence: 5b the port, 5d how it is built, 5f no Option, 5e what stops being public, 5t files, 6 proof, 7 perf, 8 benchmarks, 9 checks, the cache's layering fix (the port, not a use case), Profiling |
| ../../BUILD.md | the shared rules, the stubs (section 3 step 3), the lint settings, the PR stack |
| ../../upgrades.md | The speed upgrades this crate carries are in `upgrades.md` section 5; they are part of this build, not later. |

Your dependencies are the generated stubs (BUILD.md section 3 step 3):

1. `git -C /workspaces/idiomatic-public-benchmark show 2a207464c:crates/ryo/Cargo.lock > <scratch>/Cargo.lock`
2. `STUB_LOCK=<scratch>/Cargo.lock python3 $C/checks/stub-workspace.py $C <out>`
3. Make the crate its own workspace root (empty `[workspace]`), Ryo dependencies as absolute paths into `<out>`, build
   139's lock beside it, resolved offline. Corpus has no Cargo features or exported test code.

| Dependency kind | Crates |
|---|---|
| Ryo crates imported (2) | `idiomatic-sh-ryo-language` (`FilePath`, `RootPath`, `EntryObservation`, `ObservedEntryState`, `GivenProjectInventory`, `ByteSlice`, `Bytes`), `idiomatic-sh-ryo-measure` (`Instruments`) |
| Outside crates (build 139's versions) | `ignore =0.4.33`, `thiserror =2.0.20`; not rayon, not globset |
| Dev | `tempfile =3.27.0`, `divan =0.1.21`, `dhat =0.3.3` (the allocation test's counter, build 139's) |

Decisions in force (spec.md section 10; DECISIONS.md, outbound/corpus):

| # | Decision |
|---|---|
| 1 | corpus imports language (same-layer imports allowed when acyclic) |
| 2 | one path-glob implementation, the SDK's, with `select` (lint's) |
| 3 | no content key in `FileVersion`; the cache hashes |
| 4 | restore the memory adapter; D8 keeps CorpusFake in corpus unit tests and the globs fake in lint tests |
| 5 | one `fstat` per read |
| 6 | one corpus value per effective authority per call, the listing an argument of `inventory` |
| 7 | one port with its calls and direct unit tests |
| 8 | unix only: the moved `cfg(unix)` arms stay, the `cfg(not(unix))` arms go |
| 9 | the disk adapter's `observe_entry` asks the disk alone; the given-first answer is lint's bridge |
| 10 | `root() -> RootState` answers lint's project root check with the host's text (PM ruling R3) |
| 11 | `stat` answers `Found`, `NotAFile(size)` or `Missing` (NotFound alone) |
| 12 | the memory adapter lists every given file for `Walked`, borrows shared `Listed` paths; its `observed` lists its `Unknown` answers |
| 13 | D7: build the native-key hash map and sorted borrowed receipt visitor with the crate (upgrades.md §5) |

## 2. Success criteria

Bar rule for every bar cell (gate-outcome.md "The rule"; BUILD.md Success): `median(new) <= median(build 139) x (1 +
   NF)`,
build 139 re-measured in the same quiet window, medians of three passes, NF the noise floor measured on build 139; never
   a
flat "+0.5%".

| ID | Criterion | Pass | Command | Who |
|---|---|---|---|---|
| S1 | compiles clean | exits 0, no warning | `RUSTFLAGS=-Dwarnings cargo check --manifest-path crates/ryo/Cargo.toml -p idiomatic-sh-ryo-corpus --all-targets --all-features --offline` | Builder |
| S2 | public interface | `listing-diff.py ryo_corpus` prints nothing (82 public lines) | `cargo public-api` (section 5) | Builder |
| S3 | tests | tests.tsv, 37 rows: 36 in-crate test rows and the bench pass by name, none ignored | `cargo test --manifest-path crates/ryo/Cargo.toml -p idiomatic-sh-ryo-corpus` | Builder (stub-free), Integrator |
| S4 | checklist | every applicable line of REVIEW-CHECKLIST.md A1-N59 PASS | section 4 | Builder, Integrator |
| S5 | same findings | identical to build 139 on the 12 workloads of short-check.sh and the strace price runs | short-check.sh; the strace loop of section 5 | Integrator, gate |
| S6 | stat-family syscalls (perf row 51) | `total` calls of the new arm at or below build 139's, `strace -f -c` over the fastapi, hono and ripgrep at one worker and the check replay at one and ten workers, both arms in the same run | the strace loop of section 5 | Integrator |
| S7 | G1 instructions, this crate | +0.2% or less against build 139 (a crate under 1% of the total is judged inside the total) on fastapi, dagster, hono, ripgrep, root (Callgrind exclusive Ir, gate-nocopy.md:13) | the `price-root-split.py` loop of section 5 | Integrator |
| S8 | G1 program total | +0.2% or less on the same five | the same run | Integrator, gate |
| S9 | G3 allocator calls | +0.5% or less on the same five (gate-nocopy.md:15) | the `price-malloc-calls.py` loop of section 5 | Integrator |
| S10 | G4 test-only symbols | 0 `CorpusFake`, `Crossings`, `CountingStore`, `dhat` symbols in `tm`, `vec`, `vec_ts`, `vec_rust` | I9, symbols in the plain and diagnostic images | Integrator |
| S11 | bar cells: CPU one worker and peak one worker (the Ruff, Oxlint, Clippy benches) | each cell `<= b139 x (1 + NF)` (table below) | gate-window.py, gate-compare.py | gate |
| S12 | Tastemaker one-worker CPU | compare against the matched replay floor measured under gate-outcome.md §8.3; :367 is the pinned product reference | the replay image's cell | gate |
| S13 | landing-gate lines (per-step points) | `corpus.read`, `corpus.observe_entry`, `corpus.stat`: +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff; for `read` the stat count unchanged, for `stat` the warm cells hold | section 3 item 6 | Integrator |
| S14 | expected improvements | upgrades.md §5: Python one-worker CPU better beyond NF; compare fastapi physical Ir with 693.3 M at 1,586,312 calls and the control's zero, recording the §5.6 remainder | gate-outcome.md §8.4 | gate |

Bar cells the read path answers for (gate-outcome.md:311-362; build 139 = nf139 median; NF = noise floor):

| Bench | CPU one worker b139 / NF | Peak heap one worker b139 / NF |
|---|---|---|
| dagster | 18.167 CPU-s / 0.75% (:311) | 419.3 MiB / 0.00% (:313) |
| Django | 8.195 CPU-s / 1.30% (:318) | 386.1 MiB / 0.00% (:320) |
| pandas | 10.260 CPU-s / 1.85% (:325) | 361.3 MiB / 0.00% (:327) |
| fastapi | 1.990 CPU-s / 1.67% (:332) | 240.0 MiB / 0.00% (:334) |
| hono | 0.749 CPU-s / 1.55% (:339) | 94.2 MiB / 0.00% (:341) |
| vite | 1.327 CPU-s / 0.49% (:346) | 97.6 MiB / 0.00% (:348) |
| ripgrep | 0.394 CPU-s / 1.64% (:353) | 95.5 MiB / 0.00% (:355) |
| clap | 0.462 CPU-s / 2.34% (:360) | 67.9 MiB / 0.00% (:362) |

## 3. Steps

1. CREATE THE CRATE

   Cargo.toml (moves.tsv row 3):
   - `[package] name = "idiomatic-sh-ryo-corpus"`, `[lib] name = "ryo_corpus"`.
   - `[dependencies]` idiomatic-sh-ryo-language, idiomatic-sh-ryo-measure, ignore, thiserror.
   - `[dev-dependencies]` tempfile, divan, dhat (`=0.3.3`, the allocation test's global allocator).
   - Omit the Cargo features section.
   - `[[bench]] name = "performance"`, `harness = false`.

   The tree:

   ```text
   idiomatic-sh-ryo-corpus/
   ├── Cargo.toml                      # manifest: language, measure, ignore, thiserror; no Cargo features
   ├── benches/                        # benchmarks only; never built into the product
   │   ├── performance.rs              # the divan main with the corpus module
   │   └── performance/                 # the bench modules
   │       └── corpus/                  # the corpus workload
   │           └── bench.rs            # inventory_and_read, stat, executable, root, missing_contribution, observe_entry, observed over Ignore and Memory, at N and 4N
   ├── tests/                          # tests that need their own process
   │   ├── points.rs                   # corpus_enters_every_point, a_listed_inventory_enters_no_walk_point
   │   └── allocation.rs               # inventory_and_read_allocations_per_file_do_not_grow_with_n
   └── src/                            # the crate's code: one outbound port
       ├── lib.rs                      # `pub mod outbound; #[cfg(test)] mod cases;` and the flat re-export of api.txt's items
       ├── cases.rs                    # private unit-test helpers
       ├── outbound.rs                 # module file: `pub mod corpus;`
       └── outbound/                    # the adapters to outside libraries
           ├── corpus.rs               # module file: interface, errors, factory, types public; adapters crate-private; test modules private
           └── corpus/                 # the port: the files a request covers
               ├── constants.rs        # typed outcome names for both adapters
               ├── interface.rs        # CorpusPort, its eight calls
               ├── types.rs            # OwnedCorpusEntry, CorpusEntry, CorpusFile, CorpusInput, CorpusInventory, CorpusListing, ExecutablePermission, FileIdentity, DeviceNumber, InodeNumber, FileOrigin, FileSize, FileVersion, InputReadFailure, Nanoseconds, PathStat, RootState, SkippedDirectories, Stamp, StampedEntry, CorpusPoint and From<CorpusPoint> for PointName
               ├── types/               # types with their own files
               │   ├── file_bytes.rs   # module file for FileBytes
               │   └── file_bytes/      # the shared-bytes value and its test
               │       ├── value.rs    # FileBytes: shared bytes behind a private Arc<[u8]>
               │       └── value_test.rs # file_bytes_clone_is_a_handle
               ├── errors.rs           # CorpusError
               ├── factory.rs          # ignore, memory: the two builders an edge calls
               ├── fixtures.rs         # module file: `mod fake; mod fake_test;`
               ├── interface_test.rs   # direct checks of disk and memory behavior
               ├── fixtures/           # private unit-test data and fake
               │   ├── fake.rs         # CorpusFake: a fake corpus for this crate's tests (only compiled by unit tests)
               │   └── fake_test.rs    # the local fake’s configured-file and unstable-read cases
               ├── adapters.rs         # module file: `pub(super) mod ignore; pub(super) mod memory;`
               └── adapters/            # one folder per adapter
                   ├── ignore.rs       # module file of the disk adapter
                   ├── ignore/         # the disk: a parallel ignore walk, one fstat per read
                   │   ├── adapter.rs  # CorpusIgnoreAdapter (under 400 lines)
                   │   ├── adapter_test.rs # its case rows and the disk-call tests
                   │   ├── constants.rs # separator() and the adapter's constants
                   │   ├── types.rs    # BytesRead, Stability, PlatformPath (private); the private stamp_of(&Metadata) -> Stamp; From<PlatformPath<'_>> for FilePath
                   │   ├── fixtures.rs # module file of the adapter's fixtures
                   │   └── fixtures/   # inventory, listed, permissions, reading, walking
                   ├── memory.rs       # module file of the memory adapter
                   └── memory/         # given file content and project inventory
                       ├── adapter.rs  # CorpusMemoryAdapter
                       ├── adapter_test.rs # its 2 test functions over 11 rows, and 2 new rows
                       └── constants.rs # the adapter's constants
   ```

   `lib.rs`: `pub mod outbound; #[cfg(test)] mod cases;` and the flat `pub use` of every
   type, error and value api.txt
      names
   at `ryo_corpus::<Item>`. `corpus.rs`: `pub mod interface; pub(crate) mod adapters; pub mod errors; pub mod factory;
      pub mod
   types; #[cfg(test)] mod fixtures; #[cfg(test)] mod interface_test;`. No `src/inbound/`, no `path_globs`.

2. MOVE THE CODE (moves.tsv, 61 rows)

   Counts: 3 path-only, 7 signature, 18 rewritten, 10 restored-main, 22 left-behind = 60.

   | Source (rev:path:lines) | Destination | Change | What changes |
   |---|---|---|---|
   | - | Cargo.toml, src/lib.rs, src/outbound.rs | rewritten (3) | as item 1 |
   | tip core/src/cases.rs | src/cases.rs | rewritten | compile private unit-test helpers with cfg(test) |
   | main CORE/interface.rs | corpus/interface.rs | signature | `CorpusPort`, main's name and place: `inventory(CorpusListing)` (the listing is the argument), `read(CorpusEntry<'_>) -> Result<FileVersion, CorpusError>` (the bytes are handed out, not written into a caller buffer), `stat` returns typed metadata length, `observe_entry(&std::path::Path) -> ObservedEntryState` (memoised per value), `root`, `missing_contribution` and `observed(&self, visit: impl FnMut(&std::path::Path, ObservedEntryState)) where Self: Sized` |
   | tip CORE.rs | src/outbound/corpus.rs | signature | the module lines of item 1 |
   | tip CORE/types.rs | corpus/types.rs | rewritten | CorpusInventory, SkippedDirectories, PathStat (`Found(StampedEntry)`, `Missing`, `NotAFile(size)`); new Stamp, StampedEntry, FileOrigin, FileIdentity, DeviceNumber, InodeNumber, FileVersion, RootState |
   | main VALUES/types.rs:1-95 | corpus/types.rs | signature | ExecutablePermission, CorpusInput, InputReadFailure, CorpusFile, CorpusListing, Nanoseconds, FileSize moved from values; `CorpusEntry` becomes an enum |
   | tip executor check_session/replay/stored/request_answers.rs:29-60 | corpus/types.rs | rewritten | the store's `Stamp` and `from_metadata` become `Stamp { origin, size, executable }`; its hashing and `older_than` stay out (no stamp rule) |
   | -; main VALUES/types.rs:82-85 | types/file_bytes.rs; file_bytes/value.rs | rewritten (2) | `FileBytes` with a private shared field (`Arc<[u8]>`, perf row 50), `bytes() -> ByteSlice`, `From<Bytes>`, `Clone` a handle |
   | tip CORE/errors.rs | corpus/errors.rs | signature | `CorpusError { Missing, Unreadable, Unstable, TooLarge }`; `Missing` new (absence from the read, row 51); fields typed; CorpusError implements Debug, PartialEq, Display and Error; preserve the templates in spec §5.2 |
   | main CORE/factory.rs | corpus/factory.rs | restored-main | `ignore(root, beside, skipped, I)` and `memory(files, inventory, I)`; both `-> impl CorpusPort` (no public adapter type) |
   | main CORE/adapters.rs | corpus/adapters.rs | restored-main | two `pub(super) mod` lines: ignore, memory |
   | tip CORE/adapters/ignore.rs, ignore/constants.rs, ignore/fixtures.rs | same names | path-only (3) | constants gain `separator()` |
   | tip CORE/adapters/ignore/fixtures/** | same names | rewritten | over the new shapes; listed.rs lists `a.rs` and `gone.rs` as `CorpusEntry::Listed` and `given/b.rs` `Stamped` with `FileOrigin::Given`, two shared paths and one owned overlay, no stat; reading.rs's missing file answers `Missing`; permissions.rs with no `cfg` (moves.tsv row 30) |
   | tip CORE/adapters/ignore/adapter.rs | same | rewritten | `CorpusIgnoreAdapter`: parallel `ignore` walk kept (`build_parallel`, :106); `listed` (:159) goes: a listed inventory makes no syscall (row 51); `read`: one `fstat`, one byte past the size (:293), stamp checked only for `Stamped` (decision 15.5; the :285/:296 pair goes), `Missing` on NotFound with the host's text; `stat`: `Found`, `NotAFile(size)`, `Missing` on NotFound alone (decision 11); `root`: `Usable`, `NotADirectory`, `Unavailable` with the host's text (decision 10); `observe_entry` asks the disk alone, memoised per path in a Mutexed map (decision 9); `observed` lists the disk lookups; unix arms only (decision 8); a `#[cfg(test)]` instance-owned disk-call counter field |
   | tip executor check_session.rs:707-725 | ignore/adapter.rs | rewritten | the disk part of `versions` (`std::fs::read` :744, stat and identity :782-789) becomes `read` and `Stamp`'s identity; the slot grouping is inbound/lint's |
   | batch.rs:721,740-742 (project owns the source range) | corpus adapter implementations | rewritten | For every absent closed contribution, both adapters open the slot root/path and return the OS error or "cannot read the file" on success. Keep scan detail separate. |
   | control 5e10c3cbd provider_packaging.rs:197-199,231 | ignore/adapter.rs | rewritten | HashMap of native paths, borrowed sorted receipt traversal; upgrades.md §5 |
   | tip executor check_session/project.rs:283-289,300-337,583-628 | ignore/adapter.rs | rewritten | `Authority::Disk`, `observe`, `Environment`'s memo, `physical`, `observed` become `observe_entry`/`observed`; `Authority::Given` is the memory adapter |
   | main VALUES/service.rs; main VALUES/constants.rs | ignore/adapter.rs; ignore/constants.rs | signature (2) | `From<PlatformPath>`, `input_path`, `separator()` private |
   | tip CORE/adapters/ignore/types.rs | same | signature | the private `Stamp` gives way to the public one; `BytesRead`, `Stability` kept; plus the private `pub(super) fn stamp_of(meta: &std::fs::Metadata) -> Stamp` (no public trait impl on a listed type) and `From<PlatformPath<'_>> for FilePath` |
   | tip CORE/adapters/ignore/adapter_test.rs | same | rewritten | the 17 rows over `FileVersion`; the listing row becomes `a_listing_lists_every_named_file_without_a_stat_and_the_given_ones`; the four stability rows compare the entry's stamp with the read's one `fstat`; not-there answers `CorpusError::Missing` (moves.tsv row 31) |
   | main VALUES/service_test.rs | ignore/adapter_test.rs | rewritten | its 3 separator rows join the adapter's case table |
   | main CORE/adapters/memory.rs, memory/adapter.rs, memory/constants.rs, memory/adapter_test.rs | same | restored-main (4) | `CorpusMemoryAdapter`: files in input order, duplicates retained, first matching read/stat; actual supplied inventory, including its completeness for an empty list; a given file's stamp made once (`FileOrigin::Given`); bytes handed out as `FileBytes` clones of one buffer; 2 test functions over 11 rows |
   | main CORE/fixtures.rs, fixtures/fake.rs, fixtures/fake_test.rs | same | restored-main (3) | `CorpusFake` private under cfg(test), fields private and named (`listing: FakeListing { Lists, Fails }`, a private read counter); derives Debug, Default |
   | tip CORE/fixtures/contract.rs | corpus/interface_test.rs | rewritten | directly test disk and memory: inventory/read/stat/absence cases; disk and memory fixtures check physical states independently, plus the local test rows; `Scenario`, `CASES` private |
   | tip core/benches/performance/corpus/bench.rs | benches/performance/corpus/bench.rs | rewritten | disk and memory: inventory/read, stat, executable, root, missing_contribution, observe_entry and observed |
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
   `impl FileProject for Environment` and its given-first answer (inbound/lint, privately), `host_columns::executable`
      (`Stamp.executable`),
   the slot grouping of `versions` (inbound/lint), the SDK's `CallCache` and `PathFilter` (inbound/lint).

3. MATCH THE INTERFACE (api.txt, 82 public lines: 0 USE CASES, 78 PORTS, 4 FACTORIES)

   | Kind | Items |
   |---|---|
   | USE CASES (0) | No use-case trait. CorpusPoint belongs to the private instrumentation in types.rs. |
   | PORTS (78) | `ryo_corpus::outbound::corpus::interface::CorpusPort: Send + Sync` and its 8 methods; `OwnedCorpusEntry::as_entry`, `CorpusEntry` (`Listed`, `Stamped`); `CorpusError` (4 variants); `CorpusInput` (3 variants); `CorpusInventory`; `CorpusListing` (`Listed`, `Walked`); `FileIdentity`; `FileOrigin` (`Disk`, `Given`); `FileSize`; `FileVersion`; `InputReadFailure`; `Nanoseconds`; `PathStat` (`Found`, `Missing`, `NotAFile(size)`); `RootState` (`NotADirectory`, `Unavailable`, `Usable`); `Stamp`; `StampedEntry`; `DeviceNumber`; `InodeNumber`; `ExecutablePermission` (4 variants); `FileBytes` with `bytes`, `From<Bytes>`, `Clone` |
   | FACTORIES (4) | `CorpusFile`, `SkippedDirectories`, `factory::ignore<I>`, `factory::memory<I>` |

   Not public: both adapters (`pub(crate)`), the `PlatformPath` conversion, `NativeSeparator`,
   `separator`; everything under NO LONGER PUBLIC of api.txt (`ListedNumber` among them: lint's); no public line holds
   an `Option`.

4. WIRE ITS DEPENDENCIES

   | Constructor | Takes | Composed by |
   |---|---|---|
   | `factory::ignore<I: Instruments>(RootPath, Vec<CorpusFile>, SkippedDirectories, I)` | the root, files given beside the disk, skipped directories, the measuring adapter | edges/sdk and edges/cli (via lint's concrete disk factory), the probe; once per effective authority per call |
   | `factory::memory<I: Instruments>(Vec<CorpusFile>, GivenProjectInventory, I)` | files given as text, the given project inventory, the measuring adapter | edges/sdk and edges/cli (lint's `given_corpus`), tests |
   | `CorpusFake` (cfg(test)) | private test data | tests in this crate |

   Lint picks a concrete corpus once per authority. Its generic bridges call that corpus directly on each lookup.

   Never built or reached for inside the crate: a thread pool (no rayon; the `ignore` walk runs its own threads as on
   build 139); a content hash or key (decision 15.3); a clock or allocator counter; a measuring adapter; another crate's
   service; the `FileProject` bridge (lint's: language may not import corpus); the path-glob selection memo (lint's);
   a global or static (the disk-call counter is an instance field, `stateless-adapters`).

   No Cargo features, environment read, mode or boolean argument. Unit tests are private under `cfg(test)`.
   The crate targets Unix (decision 8). Move build 139's Unix implementation.

   | Build 139 mechanism | What replaces it |
   |---|---|
   | the executor's `Authority::{Disk, Given}` enum, switched per request | two adapters, `ignore` and `memory`, picked by the edge |
   | `listed` (a stat per named file) | a listed inventory is the caller's paths, no syscall |
   | the before-and-after `fstat` pair (main) | one `fstat` per read (decision 15.5) |
   | `CorpusListing::{Listed, Walked}`, lint's `Corpus::{Given, Disk}` | kept: data (the request's files), not a switch (spec.md section 9) |
   | F7: the whole-call memo conditioned on `Corpus::Given` | lint's (latent), nothing here |

   Swappable part taken instead: the corpus itself (disk or given), picked by the edge. Measuring: item 6. Default
   compositions pass `InstrumentsOff`.

5. WRITE THE TESTS (tests.tsv, 37 rows: 5 carried, 11 restated, 21 new)

   Run the 36 crate test rows and the corpus bench.

   | Test | Proves | carried / restated / new |
   |---|---|---|
   | local adapter tests (interface_test.rs), over ignore and memory: `every_file_listed_reads_back_with_the_size_listed`, `every_file_listed_stats_as_it_is_listed`, `a_file_that_is_not_listed_is_refused` | the port's cases | restated |
   | `a_path_where_no_file_is_stats_as_none` (interface_test.rs) | a missing path | carried |
   | `a_given_file_is_handed_out_shared` (memory fixture), `no_stamp_is_made_up` (interface_test.rs) | shared bytes, no invented stamp | new |
   | `a_listed_inventory_makes_no_syscall`, `the_disk_is_asked_once_per_path_and_observed_lists_exactly_those`, `a_path_has_one_identity_under_two_corpus_values`, `a_read_checks_one_fstat_against_the_bytes_and_the_entrys_stamp` (ignore/adapter_test.rs, counted by the adapter's `#[cfg(test)]` disk-call counter) | disk calls | new |
   | `a_path_given_beside_the_disk_is_looked_up_on_the_disk`, `a_directory_stats_as_not_a_file_and_nothing_as_missing`, `the_root_answers_usable_not_a_directory_or_unavailable_with_the_hosts_text` (ignore/adapter_test.rs) | decisions 9, 11, 10 | new |
   | ignore adapter rows (ignore/adapter_test.rs): `succeeds` (15 rows: the listing row and the four stability rows restated, not-there `Missing`), `refuses` (2 rows), `succeeds` (3 separator rows), and the tip's copy of the same 15 and 2 rows | the disk adapter | restated |
   | memory adapter (memory/adapter_test.rs): `succeeds` (local adapter checks and 10 rows), `refuses` (`a_file_not_given_is_refused`) | the memory adapter | carried |
   | `the_memory_corpus_lists_its_unknown_lookups_and_a_usable_root`, `a_listed_memory_inventory_retains_the_shared_paths` (memory/adapter_test.rs) | decision 12 | new |
   | fake (fixtures/fake_test.rs): `succeeds`, `a_file_that_changes_while_it_is_read_is_refused_as_unstable` (the fake’s unstable-read case) | the fake | carried |
   | `file_bytes_clone_is_a_handle` (file_bytes/value_test.rs) | shared bytes | new |
   | `observe_entry_allocates_nothing_per_lookup` (ignore/adapter_test.rs); `inventory_and_read_allocations_per_file_do_not_grow_with_n` (tests/allocation.rs, `dhat` as the test binary's global allocator, N and 4N files) | allocation (F3, N22) | new |
   | `a_listed_inventory_enters_no_walk_point`, `corpus_enters_every_point` (tests/points.rs, `local PointLog::default()`) | points (N34, N42) | new |
   | `corpus workload (divan: inventory_and_read, stat, executable, root, missing_contribution, observe_entry, observed over Ignore and Memory)` | the bench | restated |

6. PROFILE
   TAKES INSTRUMENTS: `factory::ignore`, `factory::memory`, each `I: instrumentation::Instruments`
      (generic,
      never dyn); the edge hands a clone of its adapter (`instrumentation::Off` in the product and gate images)
   POINTS: `corpus.missing_contribution` (`MissingContribution`); `corpus.inventory` (`Inventory`);
      `corpus.inventory.walk` (`InventoryWalk`); `corpus.read` (`Read`) (per
      step); `corpus.root` (`Root`);
      `corpus.stat` (`Stat`) (per step); `corpus.observe_entry` (`ObserveEntry`) (per step); `corpus.observed`
         (`Observed`)
   OUTCOMES: `instruments.outcome(point, OutcomeName)`, each a typed constant in corpus/constants.rs: at
      `corpus.read`: `read`,
      `missing`,
      `unreadable`, `unstable`; at `corpus.root`: `usable`, `not_a_directory`, `unavailable`; at
      `corpus.stat`: `found`, `missing`, `not_a_file`, `error`; observe_entry: `file`, `directory`, `other`,
      `missing`, `unknown`
      Inventory: `ok`, `error`; missing_contribution: `open_error`, `opened`.
   NOT MEASURED AT A POINT: per element, measured out of process by crate:
      the inventory: one walked entry's metadata: none: per-element
      the inventory: a listed path observed (`observed`): none: per-element
      the read: the stability check (`agree`): none: per-element
      `FileBytes::bytes` (the bytes lent): none: per-element
   SWAPPABLE PARTS: Lint calls the injected concrete CorpusPort::inventory once per request. The disk adapter starts
      the parallel walk for Walked and consumes caller paths for Listed. Its entry predicate and metadata extraction
      are private per-entry work.
   OWNS: P29 (stat family, perf row 51)
   BENCH: benches/performance.rs (divan, harness = false) through the public factories (`ignore`, `memory`) with
      the bench's local `BenchKit` and fixtures: `inventory_and_read`, `stat`, `executable`, `root`,
      `missing_contribution`, `observe_entry`, `observed`, over both
      adapters through their public factories. The inventory_and_read fixture requests Listed and Walked and calls read
      on each result. The stat, executable and root fixtures call their named methods on the same roots and files.
      BenchKit is a private, cloneable, zero-sized Instruments impl with Start = () and empty enter, leave and outcome.
      The missing_contribution fixture opens an absent and a readable slot. The observe_entry fixture probes native
      paths and the observed fixture visits the resulting proof. I10 runs each at N and 4N with matched controls.
   LANDING GATE:
      `corpus.read` (per file version): +0.2% instructions or less against build 139 on fastapi and dagster, with
         InstrumentsOff; the stat-family syscall count (`strace -f -c`, row 51) unchanged.
      `corpus.observe_entry` (per project lookup): +0.2% instructions or less against build 139 on fastapi and dagster,
         with InstrumentsOff.
      `corpus.stat` (per live metadata check): +0.2% instructions or less against build 139 on fastapi and
         dagster,
         with InstrumentsOff; the warm cells (P5) hold.
   MAY IMPORT: language (idiomatic-sh-ryo-language), instrumentation (idiomatic-instrumentation); dev: tempfile, divan, dhat
   DONE WHEN: B5, I8, I10, I11, I12, I13, I14

7. HOLD THE PERFORMANCE

   | Perf gain | Where | Depends on |
   |---|---|---|
   | row 50: file versions shared by inode; bytes shared, not copied | one corpus value per effective authority per call; `FileBytes` (`Arc<[u8]>`); `Stamp.origin`'s `FileIdentity` | `FileVersion.bytes: FileBytes`, `FileOrigin::Disk { identity }`; lint groups by bytes, permission mask and environment |
   | row 51: a listed inventory makes no syscall; absence from the read | `CorpusIgnoreAdapter::inventory` (Listed), `read` (`Missing`), one `fstat` | `inventory(CorpusListing)`, `CorpusError::Missing` |
   | row 4: a project environment only for files whose language uses the project | `observe_entry` memoised per path, asked only by a `FileProject` lookup | `observe_entry(&std::path::Path) -> ObservedEntryState` |
   | row 10: keys only when the cache keeps | no content hash in a read (decision 15.3) | `Stamp`, one type; no key in `FileVersion` |

   Mechanisms not to change (mechanisms.md): M30 (a read computes no content hash, RELOCATE); M31 (one `fstat` per read,
   a listed file's absence from that read); M32 (lint holds the one path-glob implementation, so none here); M35 (the
   project's disk memo is the corpus value's, the `FileProject` bridges lint's). The `read` path keeps build 139's one
   read per file version inside the worker.

   How each Success perf criterion is measured (all Integrator):

   | Criterion | Command (section 5) | Workload |
   |---|---|---|
   | stat-family syscalls | trace each image alone and compare per workload and worker count | fastapi, hono, ripgrep and the Tastemaker check |
   | G1 | `PRICE_BY_CRATE=1 MECH_PROJECT=$p ... price-root-split.py $TAG` | fastapi dagster hono ripgrep root |
   | G3 | `price-malloc-calls.py $TAG $p` | fastapi dagster hono ripgrep root |
   | G4 | `nm --defined-only` over the four images | tm vec vec_ts vec_rust |
   | CPU and peak cells | the gate's gate-window.py and gate-compare.py (gate-outcome.md:71-78) | the judged workloads |
   | growth | I10 in section 5 | the crate's bench at N and 4N |

   The benchmarks that prove it:

   | Benchmark | Proves | Command | Who |
   |---|---|---|---|
   | `benches/performance.rs` (divan) | every port call over both adapters, linear growth; Asymptote `performance/corpus` lock; builds and prints the three growth measures per bench | `cargo bench --manifest-path crates/ryo/Cargo.toml -p idiomatic-sh-ryo-corpus --bench performance --no-run`; then `-- --sample-count 3` | Builder compiles (`cargo check --all-targets`), Integrator runs |
   | linter images `vec`, `vec_ts`, `vec_rust` under strace | the read path makes no more stat-family calls than build 139: new `total` at or below b139's; findings equal | the `strace` loop of section 5 | Integrator |
   | Ruff, Oxlint, Clippy linter benches (gate window) | CPU and peak of the read path no worse; exit 0, no cell FAILs | I14 reads G2 from the matched gate-nocopy §8 window | gate |
   | linter parity (Ruff 12,770 cases, Oxlint 2,644, Clippy 1,015) | every file still read: scores equal build 139's | `python3 /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/three-scores.py` (BUILD.md Success) | gate |
   | 12-workload findings | the same files read, the same findings; exits 0, every step PASS | `bash /workspaces/ryo-poc-evidence/next/build/ports/short-check.sh $REV --images $NEW_IMAGES` | Integrator per layer, gate |
   | price-line instructions by crate | G1 for `ryo_corpus` and the total, within +0.2% on each | the `price-root-split.py` loop of section 5 | Integrator |
   | price-malloc-calls | G3, exit 0 on each | the `price-malloc-calls.py` loop of section 5 | Integrator |
   | allocation tests | zero pathname allocations on bare Listed at N and 4N, zero memory-read allocations, disk joined path plus staging Vec and Arc; a planted path copy exceeds budget; memo hit allocates nothing | `cargo test --manifest-path crates/ryo/Cargo.toml -p idiomatic-sh-ryo-corpus --test allocation` and `observe_entry_allocates_nothing_per_lookup` | Integrator |
   | Tastemaker replay image (`tm --tm-batch`) | one-worker CPU through the new SDK, at build 139 within its floor (floor measured first) | the gate window | gate |

   The collector profiles the corpus bench and the exercising image. The retention matrix measures the kept store.
   I11–I13 price corpus using the original workload, build, crate-bench and point artifacts.

8. TASTEMAKER

   | Entry | What it holds |
   |---|---|
   | `crate-corpus` | package idiomatic-sh-ryo-corpus, library ryo_corpus, at crates/outbound/idiomatic-sh-ryo-corpus |
   | `nu-hex-corpus` | nu-hex 0.4.0 layers inside the crate |
   | `internal-package-allowlist` | the crate's Cargo.toml: `allowed-packages = ["idiomatic-sh-ryo-language", "idiomatic-sh-ryo-measure"]` |
   | nu-hex's `idiomatic.arch/io-at-boundary` | promise 1 (one place touches source files): no file system outside `**/adapters/**`, with the INTEGRATOR `git grep` of section 5 |
   | `stateless-adapters`, `test-only-features` (zero features), `service-takes-instruments`, `instruments-composed-at-edge`, `no-local-timing`, `factory-calls`, `file-length` | the shared rules that reach it |

## 4. Checklist

"outputs" means the I11/I12 source-specific matrix and I13 point evidence. Lines marked n/a: profiling.md section 3
gives `n` for corpus.

| Line | Check | Pass condition and how to verify | Who |
|---|---|---|---|
| A1 | api.txt has USE CASES, PORTS, FACTORIES, NO LONGER PUBLIC | api.txt sections; `listing-diff.py` | Builder |
| A2 | use cases are traits named like their directory; nothing else public but reachable types | no use case; the public port and its reachable types; point names are internal | Builder |
| A3 | each port declared by the crate that uses it | `CorpusPort` declared here, held by lint, SDK, cli, probe (pick 5's fix) | Builder |
| A4 | everything an implementer needs is public | the adapters and local test fake implement the public port | Builder |
| A5 | everything else private, reasons listed | adapters `pub(crate)`; path helpers private | Builder |
| A6 | one factory per adapter, only edges call them | `ignore`, `memory`; Tastemaker `factory-calls` | Integrator |
| A7 | public API equals api.txt line for line | `cargo public-api -sss` + `listing-diff.py ryo_corpus` prints nothing | Builder |
| B1 | no public `Option` | `python3 $C/checks/check-plain.py` prints nothing for corpus | Builder |
| B2 | no bare primitives in public signatures | check-plain.py; the fake's fields private and named | Builder |
| B3 | one definition per concept | `python3 $C/checks/check-types.py` | Builder |
| B4 | every enum lists variants, every struct fields | compiles against api.txt | Builder |
| B5 | no layout word in a signature | no layout or I/O type on the listing | Builder |
| C1 | long-lived dependencies through `new` | root, given files, skipped directories, adapter at the factory, once | Builder |
| C2 | no store type in a method | `python3 $C/checks/check-di.py` prints nothing | Builder |
| C3 | methods take only what they act on | listing, entry or path per call | Builder |
| C4 | injected types generic; env trait past three deps | each adapter holds its inputs and `I` | Builder |
| C5 | `dyn` only once per call or file | generic observed visitor and concrete corpus calls through the outer FileProject boundary | Builder |
| C6 | only edges name concrete implementations | adapters `pub(crate)`; factories return `impl CorpusPort` | Integrator (`tm check`) |
| C7 | a fixture implements each port in a few lines; a fake drives a test | fake_test.rs checks the configured-file and unstable-read cases directly | Builder |
| D1 | spec matches namespace | `nu-hex` for outbound (`nu-hex-corpus`) | Integrator (`tm check`) |
| D2 | every file a concept dir plus primitive name | `python3 $C/checks/check-files.py $C` prints nothing; the tree of section 3 item 1 | Builder |
| D3 | behaviour one trait in interface.rs, impl in service.rs, no I/O in domain | a port and its adapters; no domain concept | Builder |
| D4 | no file over the length rule, no catch-all names | ignore/adapter.rs under 400 lines (`stamp_of` and one `From` in ignore/types.rs) | Integrator (`tm check`) |
| D5 | imports only what directions allow | `python3 $C/checks/check-graph.py`; IMPORTS `language, instrumentation` = MAY IMPORT | Builder |
| E1 | no open tm-entries.md section 5.15 row | V13, V26, V41, V63, V64, V75 FIXED | Builder |
| E2 | `crate-corpus` and spec entry exist at the new path | section 3 item 8 entries; `(cd crates/ryo && tm check)` | Integrator |
| E3 | rules hard-coding old paths have new versions | none; `io-at-boundary` reads `**/adapters/**` | Builder |
| E4 | new rules relied on are drafted | `io-at-boundary` exists; section 10 rules drafted in tm-entries.md | Builder |
| F1 | every live gain names a listing item | section 3 item 7 table | Builder |
| F2 | hot data stays in the store | no cells; bytes shared by `FileBytes` | Builder |
| F3 | allocation tests where hot data is touched | `file_bytes_clone_is_a_handle`, `observe_entry_allocates_nothing_per_lookup`, `inventory_and_read_allocations_per_file_do_not_grow_with_n` | Integrator |
| F4 | PERF names cells, bar rule, G1, improvements | S14, the one-worker CPU gain and physical lookup instructions | Builder |
| G1 | benchmarks reaching the crate still build | `cargo bench --manifest-path crates/ryo/Cargo.toml -p idiomatic-sh-ryo-corpus --bench performance --no-run`; benchmarks/sheet.md part 5 (e) | Integrator |
| G2 | stderr keys and events the gate reads still produced | none are the crate's; the strace count is the gate line | Integrator |
| H1 | "Owns" is one thing | "the files a request covers" | Builder |
| H2 | each lever changeable inside this crate | rows 51 and 50's inode half land inside corpus alone | Builder |
| H3 | self-contained | language and measure are the only Ryo dependencies; PointLog and CorpusFake are local to tests | Builder |
| H4 | minimal public surface | sheet.md §9 records the peer and build-139 source audit; B2 checks the 82 public lines | Builder |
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
| K4 | fit witnesses exercise the moved code | tests/fit.rs compiles with warnings denied; I1 runs its behavioral counterparts | Builder |
| L1 | no language concept | `python3 $C/checks/leaks.py` 0 leaks | Builder |
| L2 | no linter or benchmark rule concept | leaks.py | Builder |
| L3 | engine names no hard-coded relation or word | none named | Builder |
| L4 | no Ryo crate reads benchmark packs | leaks.py, check-graph.py | Builder |
| M1 | a semantic family can be added without changing the contract | knows no relation | Builder |
| M2 | no relation assumed filled by the parser | a language or a type checker may read below the root (promise 1) | Builder |
| M3 | repository-wide answers reach rules | nothing per-file-only in the port | Builder |
| M4 | a whole-program phase could be added first | one corpus value per effective authority per call serves any phase | Builder |
| M5 | nothing semantic folded or dropped | none held | Builder |
| N1 | wall time P1 | outputs `P1-wall` | Integrator |
| N2 | CPU time P2 | outputs `P2-cpu` | Integrator |
| N3 | phase clocks P3 | n/a: produces no phase clock | - |
| N4 | start-up P4 | n/a: start-up is sdk, cli, images | - |
| N5 | warm and one edit P5 | n/a: owns none; the `corpus.stat` landing gate holds the warm cells | - |
| N6 | CPU samples P6 | I12: positive finite `P6-samples` for ryo_corpus on a disk inventory/read lint workload | Integrator |
| N7 | off-CPU P7 | outputs: `off_cpu_ns` per point | Integrator |
| N8 | call time P8 | outputs: clock row per point | Integrator |
| N9 | latency P9 | outputs: p50/p90/p99/max per point | Integrator |
| N10 | thread utilisation P11 | n/a: no workers of its own | - |
| N11 | start-up by crate P12 | n/a: not on the zero-file start-up path | - |
| N12 | instructions P13, G1, `PRICE_BY_CRATE=1` command | price-root-split.py loop of section 5 | Integrator |
| N13 | inclusive instructions P14 | outputs `P14-inclusive` | Integrator |
| N14 | cache misses P15 | outputs `P15-cache-misses` | Integrator |
| N15 | branch misses P16 | outputs `P16-branch-misses` | Integrator |
| N16 | hardware counters P17 | I11/I12 record evidence of unsupported PMU and rerun on a capable host for acceptance | Integrator |
| N17 | peak RSS P18 | outputs `P18-peak-rss` | Integrator |
| N18 | peak heap P19 | outputs `P19-peak-heap` | Integrator |
| N19 | heap at peak P20 | outputs `P20-heap-at-peak` | Integrator |
| N20 | allocator calls P21, G3 | I12 crate-bench P21, I13 calls/allocs/alloc_bytes at every point, I8 G3 | Integrator |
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
| N34 | outcomes P35 | OUTCOMES line of section 3 item 6; I13 verifies counts rows by actual outcome | Integrator |
| N35 | growth P36 | bench prints the three growth measures at N and 4N | Integrator |
| N36 | micro-bench P37 covers every port method | `inventory_and_read`, `stat`, `executable`, `root`, `missing_contribution`, `observe_entry`, `observed` over both adapters | Builder (compiles), Integrator |
| N37 | per-rule compile times P38 | n/a: compiles no rules | - |
| N38 | binary size by crate P39 | I12: build P39-binary-bytes for each linked image, identified by its symbol sizes | Integrator |
| N39 | compile time by crate P40 | I12: build P40-compile-s for the actual corpus Cargo unit | Integrator |
| N40 | tool: clock | outputs: clock row per point; none with `InstrumentsOff` | Integrator |
| N41 | tool: allocations | outputs: allocations row per point | Integrator |
| N42 | tool: counts; `corpus_enters_every_point` | tests/points.rs passes | Integrator |
| N43 | tool: trace | outputs: a span per point | Integrator |
| N44 | tool: instructions | outputs | Integrator |
| N45 | tool: samples | outputs: point markers | Integrator |
| N46 | tool: heap | outputs: heap row per point | Integrator |
| N47 | tool: hardware | I13 requires raw PMU components on a capable host | Integrator |
| N48 | run counters read through the adapter only | n/a: reads none of build 139's run counters | - |
| N49 | every crossed constructor takes `I: Instruments` | both factories (api.txt FACTORIES) | Builder |
| N50 | `CorpusPoint` enum and `From<CorpusPoint> for PointName` | api.txt NO LONGER PUBLIC; POINTS line | Builder |
| N51 | no point in a per-element loop | NOT MEASURED AT A POINT lines | Builder |
| N52 | every part worth swapping is injected | SWAPPABLE PARTS lines | Builder |
| N53 | no engine crate names a real tool or times itself | Cargo.toml has no ryo_profile; `cargo tree` line of section 5 | Integrator |
| N54 | zero cost off: product and gate pass `InstrumentsOff` | G1 loop of section 5; edges compose | Integrator |
| N55 | per-step points have landing-gate lines | LANDING GATE lines for `read`, `stat`, `observe_entry` | Builder |
| N56 | PROFILE item complete | `python3 $C/checks/profiling.py static outbound/corpus` prints nothing | Builder |
| N57 | IMPORTS names instrumentation | sheet IMPORTS `language, instrumentation` = MAY IMPORT | Builder |
| N58 | no withdrawn profiling design | profiling.py static | Builder |
| N59 | crate in every per-crate measure's output | I11/I12/I13 verify original workload, build and benchmark receipts and actual point/tool artifacts | Integrator |

## 5. Done when

9. DONE WHEN:

Run commands from the product checkout root with the paths set in BUILD.md. For I14, use OUTDIR and REV
from the completed gate-nocopy section 8 window.

### Builder checks on the actual crate PR head

Apply the [crate PR landing gate](../../BUILD.md#22-landing-a-crate-pr). Compile and test the real package and its
affected migrated consumers before stacking dependent work. Keep generated-interface fit probes separate.

| ID | Proves | Command | Passes when |
|---|---|---|---|
| B1 | the crate compiles with every warning as an error | `RUSTFLAGS=-Dwarnings cargo check --manifest-path crates/ryo/Cargo.toml -p idiomatic-sh-ryo-corpus --all-targets --all-features --offline` | exits 0 with no warning |
| B2 | the public interface equals api.txt | see B2 below | prints nothing (rustdoc JSON of the crate may stand in for the text) |
| B3 | all applicable package tests pass | `cargo test --manifest-path crates/ryo/Cargo.toml -p idiomatic-sh-ryo-corpus --no-fail-fast` | All applicable cases execute and pass on the PR head, with zero ignored or missing. |
| B4 | globset stays in lint | see B4 below | exits 0 with no globset dependency |
| B5 | the PROFILE item and the listing agree | `python3 $C/checks/profiling.py static outbound/corpus` | prints nothing |

```bash
# B4: verify the manifest exists and contains no globset declaration.
python3 -c 'from pathlib import Path; assert "globset" not in Path("crates/ryo/crates/outbound/idiomatic-sh-ryo-corpus/Cargo.toml").read_text()'
# Exit 0 silently.
# B2: list the built crate's public items and compare them with api.txt.
(cd crates/ryo && cargo public-api -p idiomatic-sh-ryo-corpus -sss) > /tmp/ryo_corpus.api && \
  python3 "$C/checks/listing-diff.py" ryo_corpus /tmp/ryo_corpus.api "$C"
# Exit 0 with an empty diff. Compare public re-exports, lifetimes, generics and bounds with api.txt.
```

### Integrator checks (bead .26, when the crate joins the integration branch; not yours)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| I1 | every in-crate tests.tsv row passes against the real crates | `cargo test --manifest-path crates/ryo/Cargo.toml -p idiomatic-sh-ryo-corpus` | exits 0: the 36 in-crate test rows pass by name, none ignored |
| I2 | the bench builds | `cargo bench --manifest-path crates/ryo/Cargo.toml -p idiomatic-sh-ryo-corpus --bench performance --no-run` | exits 0 |
| I3 | the crate depends on language and measure only | `cargo tree --manifest-path crates/ryo/Cargo.toml -p idiomatic-sh-ryo-corpus --edges normal --depth 1 \| grep 'idiomatic-sh-ryo'` | prints itself, idiomatic-sh-ryo-language and idiomatic-sh-ryo-measure only |
| I4 | one place reads the disk | see I4 below | grep exits 1 with zero hits and the check exits 0 |
| I5 | stat-family syscalls at or below build 139's (perf row 51) | see I5 below | both arms exit 0, with identical receipt bytes and ordered REFUSAL counts and reasons, and every workload/worker pair has new total calls at or below its own reference |
| I6 | the Tastemaker entries hold | `(cd crates/ryo && tm check)` | passes crate-corpus, nu-hex-corpus and the allowlist with no new violation |
| I7 | instructions in `ryo_corpus` within +0.2% of build 139 (G1) | see I7 below | the ryo_corpus:: row within +0.2% on each (a crate under 1% of the total is judged inside the total) |
| I8 | allocator calls within +0.5% (G3) | see I8 below | exits 0 on each |
| I9 | no test-only symbol in a default image (G4) | see I9 below | exits 0 after checking nonempty plain and metered symbol tables |
| I10 | the bench grows linearly from N to 4N | `cargo bench --manifest-path crates/ryo/Cargo.toml -p idiomatic-sh-ryo-corpus --bench performance -- --sample-count 3` | exits 0 with positive ns-per-element and ns-per-element-4n plus growth-percent for every operation and adapter; compare all three with matched performance/corpus controls |
| I11 | capture the four profile sources | see I11 below | each exits 0 and produces by-crate.json and its raw receipts |
| I12 | verify source, target and measure | see I12 below | exits 0 silently on the joined receipts and rejects zero corpus samples |
| I14 | matched landing receipts | see I14 below | six distinct G1–G6 zero-status records for the priced revision, G2 PASS and the required Python CPU BETTER cells |
| I13 | actual corpus point/tool coverage | see I13 below | exits 0 after checking all eight points, each tool, trace spans, controlled samples and the missing-row plant |

```bash
# I4: require git grep's no-match status, preserving real command failures.
python3 - <<'IO'
import subprocess
result = subprocess.run(["git", "grep", "-nE", "std::fs::(read|metadata|File::open)", "--",
                         "crates/ryo/crates/application", "crates/ryo/crates/inbound"])
assert result.returncode == 1
IO
# Exit 0 silently.
# I11: run I11 through I13 in one Bash shell in the assembled product checkout.
python3 "$C/checks/profiling.py" static outbound/corpus
# Exit 0: the corpus profile instructions resolve.
set -eu
C=/workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts
CAP=$(mktemp -d)
BUILD_PROFILE=$CAP/build CRATE_BENCH=$CAP/bench WORKLOAD=$CAP/work ZERO_FILE=$CAP/zero
benchmark-collector build-profile --out "$BUILD_PROFILE"
# Exit 0: build-profile links each image's P39 and each actual compilation unit's P40 to its raw artifact.
benchmark-collector profile crate:ryo_corpus --by-crate --observers all --out "$CRATE_BENCH"
# Exit 0: by-crate.json for the corpus bench, with P21 allocator calls, P22 bytes and raw observer output.
benchmark-collector profile image:vec fastapi --by-crate --observers all --out "$WORKLOAD"
# Exit 0: disk inventory/read run, positive attributed P6 and matching stacks. Off emits no METER.
test ! -s "$WORKLOAD/meter.txt"
# Exit 0: the plain capture is quiet.
benchmark-collector profile image:vec zero-file --by-crate --observers all --out "$ZERO_FILE"
# Exit 0: zero-file startup receipt. P12 is inapplicable to corpus.
# I12: use the original four directories from I11.
python3 "$C/benchmarks/verify.py" matrix-set "$BUILD_PROFILE" "$CRATE_BENCH" "$WORKLOAD" "$ZERO_FILE" ryo_corpus
# Exit 0: no missing measure, wrong target, wrong unit, missing component or missing linked image.
python3 - "$WORKLOAD" "$CAP/zero-samples" <<'PLANT'
import json, math, shutil, sys
from pathlib import Path
target = Path(shutil.copytree(*sys.argv[1:])) / "by-crate.json"
data = json.loads(target.read_text())
entry = data["kinds"]["P6-samples"]["ryo_corpus"]
assert type(entry["value"]) in (int, float) and math.isfinite(entry["value"]) and entry["value"] > 0
entry["value"] = 0
target.write_text(json.dumps(data))
PLANT
# Exit 0: a copy of the exercising capture has zero corpus samples.
if python3 "$C/benchmarks/verify.py" matrix-set "$BUILD_PROFILE" "$CRATE_BENCH" "$CAP/zero-samples" \
    "$ZERO_FILE" ryo_corpus; then exit 1; fi
# Exit 0 only when the verifier refuses the planted zero.
# I13: run the independent point driver against the built tree. It builds its own diagnostic processes.
python3 "$C/outbound/corpus/profile-evidence.py" "$(git rev-parse --show-toplevel)/crates/ryo" "$CAP/points"
# Exit 0: per-point METER keys, positive calls, outcome counts, paired Chrome spans and observer receipts match.
# I5: prepare each frozen request once. Trace only the image, in the same directory with the same argv in both arms.
bash -eu -o pipefail -s -- "$S" "$G" "$NEW_IMAGES" <<'GATE'
S=$1 G=$2 NEW_IMAGES=$3
pack_exports=$(bash "$G/tip-pack.sh" 2a207464c)
eval "$pack_exports"
python3 -IB - "$S/price.py" "$NEW_IMAGES" <<'TRACE'
import os, runpy, subprocess, sys, tempfile
from pathlib import Path

price = runpy.run_path(sys.argv[1])
arms = [price["BASE_IMAGES"], Path(sys.argv[2]).resolve()]
session = price["gate_paths"].path("CHECK_SESSION")
current = price["gate_paths"].path("CURRENT_REFERENCE_FILE").read_text().strip()

def refusals(stdout):
    return [line for line in stdout.splitlines() if line.startswith(b"REFUSAL\t")]

def same_answers(left, right):
    return left == right

assert not same_answers((b"same receipt", refusals(b"REFUSAL\t1\treason")),
                        (b"same receipt", refusals(b"REFUSAL\t1\tchanged")))

def compare(work, image, args, output, reference, workers, extra):
    totals, answers = [], []
    for arm in arms:
        output.unlink(missing_ok=True)
        trace = work / "trace"
        env = dict(os.environ, RAYON_NUM_THREADS=str(workers), LC_ALL="C")
        env.pop("TM_CORPUS_INVENTORIES", None)
        env.pop("TM_CORPUS_PROJECTS", None)
        argv = list(args)
        if arm == arms[0]:
            env.update(extra)
        elif extra:
            argv.extend(["--projects", extra["TM_CORPUS_PROJECTS"]])
        run = subprocess.run(["strace", "-f", "-c", "-e", "trace=%stat,statx,newfstatat,fstat", "-o", trace,
                        arm / image, *argv], env=env, cwd=work, check=True, stdout=subprocess.PIPE)
        answers.append((output.read_bytes(), refusals(run.stdout)))
        if output.read_bytes() != reference.read_bytes():
            raise SystemExit(f"{arm}/{image}, {workers} workers: answers differ")
        total, = [row.split() for row in trace.read_text().splitlines() if row.split()[-1:] == ["total"]]
        totals.append(int(total[3]))
    if not same_answers(*answers):
        raise SystemExit(f"{image}, {workers} workers: ordered refusal counts/reasons or receipts differ")
    print(image, args[0], workers, totals)
    if totals[1] > totals[0]:
        raise SystemExit("stat-family regression")

with tempfile.TemporaryDirectory() as directory:
    work = Path(directory)
    output = work / "answers"
    for project, image in [("fastapi", "vec"), ("hono", "vec_ts"), ("ripgrep", "vec_rust")]:
        pack, request, oracle = price["inputs"](project, work)
        compare(work, image, [pack, request, output], output, oracle, 1, {})
    for workers in (1, 10):
        args = ["--tm-batch", session / "ryo.tsv", output, "--workers", str(workers)]
        compare(work, "tm", args, output, session / f"{current}-all.answers", workers,
                {"TM_CORPUS_PROJECTS": str(session / "ryo-projects-present.json")})
TRACE
GATE
# I7: instruction counts by crate on each gate workload, compared with build 139.
for p in fastapi dagster hono ripgrep root; do
  PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 $S/price-root-split.py "$TAG" || exit 1
done
# I8: allocator calls per workload.
for p in fastapi dagster hono ripgrep root; do
  python3 $S/price-malloc-calls.py "$TAG" "$p" || exit 1
done
# I14: read the integrator's matched window and six signed-off gate command statuses (gate-nocopy section 8).
python3 - "$OUTDIR" "$REV" <<'RECEIPTS'
from pathlib import Path
import sys
root, rev = Path(sys.argv[1]), sys.argv[2]
rows = [line.split("\t") for line in (root / "nocopy.tsv").read_text().splitlines()]
assert len(rows) == 6 and {r[0] for r in rows} == {f"G{i}" for i in range(1, 7)}
assert all(len(r) == 5 and r[1] == "0" and r[2] == rev for r in rows)
gate = (root / "G2.log").read_text().splitlines()
assert "GATE-COMPARE PASS" in gate
cells = [line.strip("|").split("|") for line in gate if line.startswith("|")]
verdicts = {row[0].strip(): row[-1].strip() for row in cells if len(row) == 7 and row[1].strip() == "judged"}
assert all(verdicts.get(f"{project}/cpu1") == "BETTER" for project in ("dagster", "django", "pandas", "fastapi"))
RECEIPTS
# Exit 0: six successful gate receipts and four Python one-worker CPU verdicts beyond their own noise floors.
# I9: G4/G5 symbol tables and positive controls from benchmarks I14, using the release product.
python3 "$C/benchmarks/verify.py" symbols "$NEW_IMAGES" target/release/ryo
# Exit 0 silently; no forbidden symbol in a plain image, positive profile symbols in each diagnostic twin.
```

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
| expose the private path conversion, separator type or separator function |
| expose an adapter type |
| put the `FileProject` bridge here (language may not import corpus) |
| keep the selection memo or any path glob here (lint's) |
| add a public item; use `Option` in a public signature, a bare primitive, or any allowance (`#[allow]`, `#[expect]`, allowlist) |
| time, count or trace anything outside the injected adapter; import `ryo_profile`; build an adapter or a tool inside the crate |
| put a point inside a per-cell, per-row, per-element or per-token loop |
| touch any file outside this crate's folder, the files moves.tsv names, and build-notes.md (BUILD.md section 7) |
| edit a contracts page: write a wrong instruction's fix in build-notes.md and carry on |
