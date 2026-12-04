# Build edges/cli

BEAD: ryo-fmx3.1.13.23.5.24            WORKTREE: /workspaces/ryo-build/cli
BRANCH: claude/ryo-tree-cli            PR BASE: claude/ryo-tree-sdk
CRATE: crates/ryo/crates/edges/idiomatic-sh-ryo  (package idiomatic-sh-ryo, library ryo_cli, binary ryo)

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.5.24 | this build (the BEAD line above) | open |
| ryo-fmx3.1.13.23.4.171.26 | the spec this build follows (spec.md section 0) | open |
| ryo-fmx3.1.13.23.5.26 | the integration that runs the INTEGRATOR half of section 5 (layer 12) | open |
| none yet | any follow-up found while building (one per item in build-notes.md) | none |

## 1. Inputs

The command line is the product's `ryo` binary: one command line turned into one call, its answer printed. It has two
commands, `query run` and `query validate` (`operator` and `relation` are not built: owner, "crate? delete both."). It
composes `query run` itself, as the released version did: lint's `RowsUseCaseImpl` over its own `LintPorts`, with lint's
`RefusalPort` filled by the private `CliRefusal` over validate's `ValidateUseCaseImpl`, built in each command's
`composition.rs`, with its own one language list (the nine languages, always linked) and no SDK dependency. Its public
surface is the edge's entry: `resources`, `resources::command()`, `resources::run(RootPath, WorkerCount, CommandLine,
I)` and the `CommandLine` it parses, plus two `fixtures`-gated test-support functions the replay suite calls. The `ryo`
binary's `main` passes `InstrumentsOff::new()` and `CommandLine(std::env::args_os().collect())` to `resources::run`.
The package has ONE binary: `ryo-profile` is the tools package `tools/profiler`, which calls `resources::run` with a
`ryo_profile` adapter (owner D5: "agreed shouldbnt be part of ryo"; ledger L48, L77); this package does not depend on
idiomatic-sh-ryo-profile. The `ryo` binary has no `--timings` and prints no timings (spec.md section 9). The command line
also rewrites the workspace-level files of `crates/ryo` that moves.tsv names.

Paths used below: C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts;
$EVIDENCE = /workspaces/ryo-poc-evidence/next. The scripts the commands below run:

| Script | Full path |
|---|---|
| `C/checks/listing-diff.py` | /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py |
| `$EVIDENCE/build/one-engine/scripts/price-line-run.py` | /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price-line-run.py |
| `$EVIDENCE/build/one-engine/scripts/price-malloc-calls.py` | /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price-malloc-calls.py |
| `C/checks/profiling.py` | /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py |
| `$EVIDENCE/build/one-engine/scripts/price-root-split.py` | /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price-root-split.py |

| File | What it gives you |
|---|---|
| spec.md | what the crate is: contract, requirements, behaviour, decisions |
| api.txt | the exact public interface: 6 public lines (4 USE CASES, 0 PORTS, 2 FACTORIES under `fixtures`); 166 under NO LONGER PUBLIC (106 `pub(crate)`, 60 dropped or removed) |
| moves.tsv | every file or range to move, from where, and how it changes (288 rows) |
| tests.tsv | every test that must pass (152 rows) |
| sheet.md | the evidence: section 5t (Files), 5r (the `query run` and `query validate` compositions, field by field; it holds over 5, 5t, 5j, 6, 7), 7, 8, Reconcile, Profiling, and the "No timings flag" paragraph at its top |
| fit.rs | the compositions of sheet 5r written against the listings and compiled in the stub workspace: copy them |
| ../../BUILD.md | the shared rules, the stubs (section 3 step 3), the lint settings, the PR stack |

Your dependencies are the generated stubs (BUILD.md section 3 step 3):

1. `git -C /workspaces/idiomatic-public-benchmark show 2a207464c:crates/ryo/Cargo.lock > <scratch>/Cargo.lock`
2. `STUB_LOCK=<scratch>/Cargo.lock python3 $C/checks/stub-workspace.py C <out>`
3. Make the crate its own workspace root, each Ryo dependency an absolute path into `<out>`, build 139's lock beside it,
   offline. Stubs have no `fixtures` feature.

| Dependency kind | Crates |
|---|---|
| Ryo crates imported (18) | lint, validate, language, corpus, cache, scheduler, store, programs, ryoql, plan, operators, screen, execute, project (package `idiomatic-sh-ryo-cross_file`), relations, table, tree, measure |
| Language crates (always linked, F17) | css, go, html, json, markdown, python, rust, toml, typescript |
| Outside crates (build 139's versions) | anstream, clap, indicatif, serde, serde_json, tracing, tracing-subscriber (the progress line), thiserror; tikv-jemallocator under its target cfg and mimalloc under `cfg(target_os = "windows")`, as build 139; not tracing-chrome (only `--timings` used it); never idiomatic-sh-ryo-profile (owner D5) |
| Dev | idiomatic-sh-ryo-sdk (replay suite only), divan (the bench), idiomatic-sh-ryo-measure with `features = ["fixtures"]`, the crate itself `idiomatic-sh-ryo = { path = ".", features = ["fixtures"] }` (the replay suite and the bench call `linked` and `store_directory`), idiomatic-sh-ryo-python, -rust and -toml with `features = ["fixtures"]`, tempfile, sha2, trycmd, snapbox, toml (build 139's versions: what the carried tests name) |

Decisions in force (spec.md section 10):

| # | Decision |
|---|---|
| 1 | the command line composes `query run` itself, as the released version did |
| 2 | lint's `rows` answers the finished table; this crate prints |
| 3 | keep the surface the cli spec writes, as api.txt lists it (superseded by 9) |
| 4 | one language list |
| 5 | the replay suite stays here |
| 6 | `LintError` is exhaustive; remedy.rs names all 16 variants, no wildcard arm (ledger L58) |
| 7 | the six distribution tests stay in `crates/ryo/distribution` |
| 8 | the smoke tests run at release |
| 9 | `idiomatic.arch/cli` 0.14.0, locked by Ryo alone |
| 10 | the pager reads the user's `PAGER`, as build 139 |
| 11 | eight private markers generic over the kit (and the cross-file budget); `build` answers `Box<dyn RowsUseCase>` |
| 12 | the progress line is the run's `ProgressSlot`, made and settled by `run`; no static |
| 13 | `Render::answer(&dyn Encoded)` and `Render::document()` carry JSON and the document shape |
| 14 | `ryo-profile` is the tools package's, not this package's (owner D5) |
| 15 | `query run` hands lint `kept_run::factory::off()`, one call per process (owner D4) |
| 16 | `CliRefusal` spans every validate refusal; a text validate accepts stays `Unrunnable` (ledger L87) |
| 17 | `query run` prints `RunSchemaError::Failed(ryo_lint::RunError)`, lint's wording (ledger L54) |

## 2. Success criteria

| ID | Criterion | Pass | Command | Who |
|---|---|---|---|---|
| S1 | compiles clean | exit 0, 0 warnings | `RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo --all-targets --all-features --offline` | Builder (stubs), Integrator (.26) |
| S2 | public interface equals api.txt | prints nothing (6 public lines: 4 USE CASES, 0 PORTS, 2 FACTORIES under `fixtures`) | `cargo public-api ... --features fixtures` and `listing-diff.py ryo_cli` (section 5) | Builder |
| S3 | every tests.tsv test passes | 112 passed by name (152 rows less 28 dropped, 6 smoke rows that run at release, 6 distribution rows kept in place), 0 failed, 0 ignored | `cargo test -p idiomatic-sh-ryo --all-features --lib --bins --tests` | Builder (stub-free), Integrator (.26) |
| S4 | checklist A to N | every line PASS or `n/a` with its reason | section 4 | Builder, Integrator |
| S5 | findings identical to build 139 | the 45 frozen `query run` answers byte-identical (`command_test/frozen/index.txt` and the answers) | `cargo test -p idiomatic-sh-ryo --lib the_executor_answers_as_the_old_engine_does` | Builder (index), Integrator (answers) |
| S6 | G1 instructions, this crate | +0.2% or less on fastapi, dagster, hono, ripgrep (gate-nocopy.md:13) | `PRICE_BY_CRATE=1 price-root-split.py`, CRATE ryo_cli | Integrator (.26) |
| S7 | G1 program total | +0.2% or less | TOTAL line of the same run | Integrator (.26) |
| S8 | G3 allocator calls | +0.5% or less (gate-nocopy.md:15) | `price-malloc-calls.py` | Integrator (.26) |
| S9 | G4 test-only code | 0 `Crossings`, `CountingStore`, `CountingAllocator` in the release `ryo` | `nm` over the release `ryo` | Integrator (.26) |
| S10 | G5, G6 the `ryo` binary | 0 `ryo_profile`, `idiomatic_sh_ryo_profile`, `profile_tools`, `InstrumentsOnAdapter`, `InstrumentsClockAdapter`, `InstrumentsRunCountersAdapter`, `RecordingInstruments`; no profile crate in the normal dependency tree; one binary, no `profile` feature (gate-nocopy.md REQ-NOCOPY-05, -06) | I2, I5 and I6 of section 5 | Integrator (.26) |
| S11 | bar cells: start-up (owned, P4) | `startup_wall`, `startup_cpu` <= b139 x (1 + NF), build 139 re-measured in the same window, medians of three passes (table below) | `gate-window.py`, `gate-compare.py` | Integrator (gate .27) |
| S12 | per-step seams | n/a: no per-step point | n/a | n/a |
| S13 | expected improvements | n/a: none of its own (gate-outcome.md) | n/a | n/a |

Start-up cells: build 139 median of the noise-floor copy, with its noise floor NF (gate-outcome.md, the row named
`<bench>/startup_wall` and `<bench>/startup_cpu`). Python measured 317.9 ms at the landing (gates.tsv:3).

| bench | startup_wall | startup_cpu |
|---|---|---|
| django | 300.0 ms, NF 2.69% | 298.3 ms, NF 2.71% |
| pandas | 303.1 ms, NF 3.07% | 301.3 ms, NF 2.90% |
| fastapi | 312.4 ms, NF 6.51% | 312.1 ms, NF 6.50% |
| dagster | 298.5 ms, NF 2.21% | 298.2 ms, NF 2.21% |
| hono | 27.3 ms, NF 3.20% | 27.2 ms, NF 3.11% |
| vite | 27.5 ms, NF 1.43% | 27.3 ms, NF 1.40% |
| ripgrep | 21.8 ms, NF 1.65% | 21.6 ms, NF 1.68% |
| clap | 21.7 ms, NF 1.26% | 21.5 ms, NF 1.11% |

## 3. Steps

1. CREATE THE CRATE

   Cargo.toml (package `idiomatic-sh-ryo`, library `ryo_cli`):

   - `[dependencies]`: the Ryo crates of section 1, the nine languages (always linked: no per-language feature, F17),
     the outside crates of section 1. Never idiomatic-sh-ryo-profile (owner D5).
   - `[features]`: `fixtures` only (makes `linked()` and `resources::store_directory()` public for the replay suite). No
     `profile`, no `phase-diagnostic`, no language features.
   - ONE `[[bin]] name = "ryo"` (src/main.rs). `ryo-profile` is the tools package's (outbound/profile's pages).
   - `[dev-dependencies]`: as section 1's Dev row (the SDK for the replay suite only; never a normal dependency).
   - `[[bench]] name = "performance"`, `harness = false`. `build.rs` writes `src/languages.rs`.

   Source tree (sheet 5t Files, per the `cli` and `command` specs):

   ```text
   idiomatic-sh-ryo/
   ├── Cargo.toml                      # the manifest of item 1: two binaries, `fixtures` the one feature
   ├── build.rs                        # writes src/languages.rs: the one list of the nine languages
   ├── LICENSE                         # moved path-only
   ├── README.md                       # moved path-only; tests/readme.rs checks it
   ├── benches/                        # benchmarks only; never built into the product
   │   └── performance.rs              # one divan bench per command through the `ryo` binary, at N and 4N
   ├── src/                            # the crate's code, laid out by the cli and command specs
   │   ├── main.rs                     # cli-main: jemalloc (mimalloc on Windows); InstrumentsOff and args_os() to run
   │   ├── lib.rs                      # `pub mod resources;` and, under `fixtures`, `pub use languages::linked;`
   │   ├── edge.rs                     # Edge: where and how a command runs
   │   ├── cases.rs                    # the case-table harness the tests use
   │   ├── languages.rs                # generated: connections(kit) and linked(), the one file naming languages
   │   ├── languages_test.rs           # the two one-list tests
   │   ├── resources.rs                # command, run, CommandLine, edge_at, the store constant, store_directory
   │   ├── resources/                  # one folder per resource (cli spec `resource`)
   │   │   ├── query.rs                # QueryCommand and its run
   │   │   └── query/                  # the query resource's two commands
   │   │       ├── run.rs              # mod lines only (command-module)
   │   │       ├── validate.rs         # mod lines only (command-module)
   │   │       ├── run/                # `query run`
   │   │       │   ├── command.rs      # RunArguments, run, the private `answered` seam the tests drive
   │   │       │   ├── composition.rs  # pool, build, CliRefusal, the eight Cli* markers: names the factories
   │   │       │   ├── schemas.rs      # checks the texts before anything is built; prints the RunReport
   │   │       │   ├── command_test.rs # 5 restated and 4 new tests
   │   │       │   ├── schemas_test.rs # 3 tests
   │   │       │   └── command_test/   # the command test's data
   │   │       │       └── frozen/     # the 45 answers and index.txt: the byte gate
   │   │       └── validate/           # `query validate`
   │   │           ├── command.rs      # ValidateArguments and run
   │   │           ├── composition.rs  # ValidateUseCaseImpl over CliSyntax, CliLower, CliCheck
   │   │           ├── schemas.rs      # the request and the printed verdict
   │   │           ├── command_test.rs # 2 tests
   │   │           └── schemas_test.rs # 2 tests
   │   ├── outcome.rs                  # Outcome and ExitStatus: the exit code
   │   ├── outcome_test.rs             # 4 exit-code tests
   │   ├── outcome/                    # the remedies
   │   │   ├── remedy.rs               # Next, RemedyText, Remedy and its impls
   │   │   └── remedy_test.rs          # 6 remedy tests
   │   ├── output.rs                   # Format, FormatSwitch, Spacing, Encoded and the print helpers
   │   ├── output_test.rs              # 9 tests
   │   └── output/                     # how answers are printed
   │       ├── dry_run.rs              # DryRunSwitch, DryRun, planned
   │       ├── pager.rs                # the terminal pager
   │       ├── progress.rs             # ProgressLine, ProgressSlot, layer, and the private install of its subscriber
   │       ├── render.rs               # module file of render/
   │       ├── render/                 # the private Render (F9): interface.rs, types.rs, factory.rs, adapters.rs
   │       │   └── adapters/           # terminal, json, markdown, quiet: each `<name>.rs` and `<name>/adapter.rs`
   │       ├── schemas.rs              # RowsSchema: writes lint's RunReport (the old RowSinkPort, now private)
   │       └── *_test.rs               # dry_run 3, pager 5, progress 2, schemas 3 carried and 4 restated
   └── tests/                          # integration tests (no timings: `ryo` has no --timings, F10)
       ├── command_line.rs             # 7 generated command-line tests
       ├── command_tree.rs             # 11 generated command-tree tests
       ├── command_tree/               # the command-tree test's data
       │   └── surface.txt             # the command tree the tests compare with
       ├── readme.rs                   # the README test
       ├── smoke.rs                    # main's crates.io smoke, `test = false`, run at release
       ├── replay/                     # the replay suite through the SDK (decision 5)
       └── fixtures/                   # empty, manifest, manifests, replay, sample
   ```

2. MOVE THE CODE (moves.tsv, 288 rows)

   Counts by kind: path-only 110, signature 27, rewritten 25, restored-main 2, new 14, left-behind 110 = 288. All from
   2a207464c `crates/ryo/cli/` unless marked; destination under the crate folder unless it starts `crates/ryo/`. Check
   the totals with `awk -F'\t' 'NR>2{print $5}' C/edges/cli/moves.tsv | sort | uniq -c`.

   | Destination concept | Source -> destination | Kind | What changes |
   |---|---|---|---|
   | crate root (4) | Cargo.toml, build.rs (rewritten); LICENSE, README.md (path-only) | as kind | manifest of item 1; build.rs writes ONE language list (`connections<I>(I) -> Result<Languages, FixedNamesError>`, skips from each connection's `WalkEngine::skips`), from `../../languages/idiomatic-sh-ryo-<name>`, with no feature check |
   | binary (1) | src/main.rs (rewritten: the jemalloc and Windows mimalloc statics stay, row 37; passes `InstrumentsOff::new()` and `CommandLine(args_os())`, names no ryo_profile item) | rewritten 1 | the one binary |
   | src/ top level (6) | lib.rs, edge.rs, cases.rs, resources.rs, languages_test.rs (signature); languages.rs (rewritten: generated `linked()`, replacing `linked`, `linked_connections`, `linked_sdk`, `skipped`) | signature, rewritten | types to their owners (`RootPath`, `WorkerCount`, `CacheDirectory`); `run` takes `CommandLine`; 4 public lines plus 2 `fixtures` ones |
   | outcome (4) | outcome.rs, outcome/remedy.rs, remedy_test.rs (signature); outcome_test.rs (path-only) | signature 3, path-only 1 | `Outcome::code -> ExitStatus`; `Next::{Fix, Run}(RemedyText)`; `LintError`'s 16 variants named, no wildcard (decision 6); `RunError` and `FixedNamesError` remedies; no text names a dropped command |
   | output (22) | output.rs (rewritten); output/dry_run.rs, progress.rs, progress_test.rs (signature); timings.rs lines 92-99 -> progress.rs (signature: build 139's `Timings::Off` branch becomes the private `output::progress::install(&dyn Render)`, the progress layer on `Drawn`, nothing on `Silent`, no clock); dry_run_test.rs, pager.rs, pager_test.rs, output_test.rs (path-only); output/schemas.rs (rewritten); 2a207464c core/src/outbound/row_sink{.rs, interface, types, errors, factory, adapters.rs, adapters/collect.rs, collect/adapter.rs, collect/connection.rs} -> schemas.rs (rewritten); row_sink collect/adapter_test.rs, fixtures/fake_test.rs -> schemas_test.rs (rewritten); schemas_test.rs (signature) | rewritten 13, signature 5, path-only 4 | `DryRun { Planned, Performed }`; `ProgressLine { Drawn, Silent }` from `layer<S>(&dyn Render)`, no `QUIET` static (F8); the four `Format` matches become one private `Render` picked at composition (F9), which prints JSON through `Encoded::json` and answers `Document`; `static PROGRESS` becomes the run's `ProgressSlot`; `RowsSchema` writes lint's `RunReport` straight to the writer; core's `RowSinkPort` becomes private code here; its 4 tests restated |
   | output/render (13) | new: render.rs, render/{interface, types, factory, adapters}.rs, adapters/{terminal, json, markdown, quiet}.rs and each `<name>/adapter.rs` | new 13 | the private `Render` of F9, written from output.rs's `print`, `stream` and `markdown` (row 34 carries their lines) |
   | resources/query (59) | query.rs, run.rs, validate.rs (path-only); query/run/** (46 path-only: command_test and the frozen answers), run/composition.rs (f4ae3bd802, restored-main: main's shape on the new crates), run/command.rs (rewritten), 3 signature; query/validate/composition.rs (rewritten), 4 signature | path-only 49, restored-main 1, rewritten 2, signature 7 | `query run` composes as item 4; `query validate` composes `ValidateUseCaseImpl::new(ValidatePorts { .. })`; the texts are checked through schemas before anything is built |
   | tests (54) | command_line.rs, command_tree.rs (path-only); readme.rs (signature: reads `../../../README.md`); command_tree/surface.txt (signature: loses the four commands and every `--timings` line); smoke.rs (f4ae3bd802, restored-main); replay/*.rs (14 path-only; governing, languages, manifests, sdk signature; main.rs, snapshot.rs rewritten); fixtures/** (27 path-only; replay/base.rs signature; replay/fetch.rs rewritten) | path-only 43, signature 7, rewritten 3, restored-main 1 | replay suite over `linked()` in place of `linked_sdk()`; `sdk.rs` loses the SDK catalog walk |
   | benches (1) | new -> benches/performance.rs | new | one divan bench per command through the `ryo` binary (`env!("CARGO_BIN_EXE_ryo")`), at N and 4N, run by the Asymptote template `performance/{crate}` |
   | workspace files of crates/ryo (14) | crates/ryo/{.cargo/mutants.toml, .config/nextest.toml, clippy.toml, deny.toml, tastemaker/package.toml, tastemaker/templates/<6>/**} (path-only, same place: nothing to do); crates/ryo/{README.md, docs/README.md, scripts/routes-rerecord.sh} (rewritten) | path-only 11, rewritten 3 | the README's checked commands drop `ryo relation` and root at `crates/languages/idiomatic-sh-ryo-rust/..`; the docs index drops the dropped commands and `timings`; `scripts/routes-rerecord.sh`: its `languages/<language>/` paths become `crates/languages/idiomatic-sh-ryo-<language>/`. The workspace `Cargo.toml`, `Cargo.lock`, `release-plz.toml`, `tastemaker.toml` and `tastemaker.lock` are not this crate's: their rows are in BUILD.md (section 3, steps 1.4 and 4.3; beads .1 and .26) |

   Left behind (110 rows):

   | File or range | Why |
   |---|---|
   | src/resources/{operator,relation}.rs and ** (26 rows) | dropped: "crate? delete both." |
   | src/resources/query/run/rendering.rs | lint's `rows` answers the table (decision 2) |
   | src/timings.rs (lines 1-91, 100-112, 125-129, 137-398; 92-99 go to progress.rs, the rest to the tools package), src/timings/phases.rs, phases_test.rs, timings_test.rs (4 rows) | owner: "i dont want flags. i want different adapters": the `ryo` binary has no `--timings`; timing a run is the tools package's `ryo-profile` passing a `ryo_profile` adapter, whose lines it prints |
   | benches/performance/** (20 files: main.rs, measure.rs, operator, query, relation) | the never-run `commands` bench (main deleted it, cli spec 0.13.0); item 1's `performance` bench replaces it |
   | tests/call_count.rs, tests/fixtures/feature_contracts/** (44), the replay rule fixture, replay/counting.rs (main's) | main's tests not carried; scenarios.rs and the replay rule go to benchmarks (they read a Tastemaker rule) |
   | crates/ryo/distribution/** test files (smoke, target, proof, registries) | kept where they are (decision 7) |
   | crates/values domain rows (2), core row_sink fixtures | to their owners; the row sink's fixtures go with the port |

3. MATCH THE INTERFACE (api.txt, 6 public lines)

   | Group | Count | What |
   |---|---|---|
   | USE CASES (the edge's entries) | 4 | `pub mod ryo_cli::resources`; `resources::command() -> clap::Command`; `resources::run<I: Instruments>(RootPath, WorkerCount, CommandLine, I) -> std::process::ExitCode`; `resources::CommandLine(pub Vec<std::ffi::OsString>)` |
   | PORTS | 0 | none |
   | FACTORIES (under `fixtures`) | 2 | `ryo_cli::linked() -> Result<ryo_language::Languages, ryo_language::FixedNamesError>`; `resources::store_directory() -> ryo_cache::CacheDirectory` |

   Must NOT be public (166 lines under NO LONGER PUBLIC: 106 `pub(crate)`, 60 dropped or removed): `Edge`, `edge_at`,
   every `QueryCommand`, `*Arguments`, `command::run`, `Outcome`, `ExitStatus`, `Next`, `Remedy` and its impls,
   `RemedyText`, `Format` (now private renders), `Render`, `Document`, `DryRun`, `ProgressLine`, `ProgressSlot`,
   `output::progress::install`, the marker types `Cli*`, `CliRefusal`. Not built at all: every `ryo_cli::timings`
   item and `EventName` (removed: no `--timings`), every `operator`/`relation` item (dropped).

4. WIRE ITS DEPENDENCIES

   | Constructor | Takes | Composed by |
   |---|---|---|
   | `resources::run(RootPath, WorkerCount, CommandLine, I: Instruments)` | the start directory, the workers, the arguments, the adapter | `src/main.rs` (`InstrumentsOff::new()`, `args_os()`); outside the package, the tools package's `ryo-profile` (a `ryo_profile` adapter, the arguments less `--tool <name>`) |
   | `query run` composition (`src/resources/query/run/composition.rs`, sheet 5r, compiled in fit.rs `query_run`) | `pool(edge, kit)`: `WorkersToStartUseCaseImpl::new(edge.machine, kit).workers_to_start(WorkersAsked(0))`, `scheduler = Arc::new(ryo_scheduler::outbound::scheduler::factory::rayon(workers, kit))` once per process (private `Pool { scheduler, workers }`); `build(edge, languages, memory, pool, kit) -> Box<dyn RowsUseCase>`: `port = Arc::new(linked(languages, kit))` over the languages `run_from` built once with the kit, `stores = Stores::new(ColumnPoolService::new(), kit)` once (a clone to the scan, a clone to the population, the original to the cross-file), the eight private markers `CliSyntax<I>`, `CliCheck<I>`, `CliLower<I>`, `CliLoad<I>`, `CliBind<I>`, `CliScan<I>`, `CliCrossFile<I, B>`, `CliLint<I, B>`; `LintPorts<CliLint<I, B>>` field by field as lint's api.txt (`languages`, `load`, `population` held directly, `scan` (screening pass, run, stores, bind, prepare screens, locate, kit), `receive`, `cross_file` (port, stores, run, locate, `SpreadService::new(scheduler, workers, kit)`, the budget `resident_memory(sysinfo(memory))`, kit), `disk_corpus` over corpus `ignore(root, given, edge.skipped, kit)`, `given_corpus` over `memory(given, inventory, kit)`, `globs: globset()`, `kept_run: kept_run::factory::off()` (owner D4), `session_report: session_report::factory::off()`, `refusal: CliRefusal { validate }`, `spread: SpreadUseCaseImpl::new(scheduler, workers, kit)`, `scheduler`, `workers`, `instruments: kit`); `RowsUseCaseImpl::new(RowsPorts { lint: ports, memory: Arc::new(sysinfo(memory)) })` (`MemoryBudget::Machine` for `--memory-budget 0`, else `Bytes(n)`) | `query run`'s `command.rs`, which calls the private `answered(rows, request, edge, out)` |
   | `query validate` composition | the private `validate(port, kit)` `CliRefusal` holds: `ValidateUseCaseImpl::new(ValidatePorts { check, judge, language, instruments })` over `CliSyntax<I>`, `CliLower<I>`, `CliCheck<I>` (fit.rs `validate`) | `query validate`'s `command.rs` |

   Never built or reached for by the command line itself: the SDK (dev-dependency only); a second language list; a
   global or static (`QUIET` and `PROGRESS` go, F8); query run's table shape (lint's `rows` answers it); a session,
   cache store or hash of its own; `ryo_profile` anywhere in the package; a clock read (`std::time::Instant`,
   `SystemTime`, `cpu_time`) or a `tracing` span of its own anywhere in the crate (`no-local-timing` holds it). Only
   `composition.rs` files name a factory.

   No flags: no cargo feature but `fixtures`, no environment read for behaviour (the pager's `PAGER` is the user's
   choice of program, read as build 139 reads it: decision 10), no mode argument matched in many places, no cfg
   switch. Build 139's flags here and what replaced them (spec.md section 9):

   | Flag at build 139 | Replaced by |
   |---|---|
   | F8 `static QUIET: AtomicBool` (progress.rs:16, set by output.rs:256) | `layer<S>(&dyn Render)` and `planned(&dyn Render, ..)` take the render; `Silent` for quiet or a non-terminal stderr |
   | F9 `Format { Json, Markdown, Quiet, Terminal }` matched at five sites | one private `Render` (`TerminalRender`, `JsonRender`, `MarkdownRender`, `QuietRender`) picked in `resources.rs`'s composition; every command takes `&dyn Render` |
   | F10 `--timings` (`Timings { Off, Tree, Chrome, Phases }`, `TimingsGuard`, `phase-diagnostic` feature and cfgs) | nothing in `ryo`: no `--timings`, it passes `InstrumentsOff` and prints no timings; timing a run is the tools package's `ryo-profile` passing a `ryo_profile` adapter picked once at its edge (`tree` -> `--tool clock`, `chrome` -> `--tool trace`, `phases` -> `--tool run_counters`), whose `lines()` its output prints, with no clock read of its own |
   | F17 nine per-language cargo features | the `ryo` composition passes all nine languages' `linked(..)` connections; a per-registry build is its own binary |
   | the `profile` feature and `--profile` flag | the tools package's `ryo-profile` (owner D5), outside this package |

   Swappable parts it takes instead: the `Instruments` adapter `run<I>` is handed (`InstrumentsOff` in `ryo`, a
   `ryo_profile` adapter in the tools package's `ryo-profile`), the render, the global allocator (jemalloc, row 37).

5. WRITE THE TESTS (tests.tsv, 152 rows)

   All rows: carried 88, restated 32, new 4, dropped 28 = 152. In this crate: 146 rows (carried 82, restated 32, new 4,
   dropped 28). Kept in place: 6 distribution rows (crates/ryo/distribution, decision 7). Run by default here: 146 less
   28 dropped less 6 smoke rows (main's 3 tests, `test = false`, decision 8) = 112. No allocation test: nothing here runs
   per file (sheet 9).

   | Test | Proves | carried / restated / new |
   |---|---|---|
   | src/outcome_test.rs: success_succeeds_with_exit_code_zero, failure_refuses_with_exit_code_one, error_refuses_with_exit_code_two, outcomes_succeed_with_distinct_exit_codes | exit codes | carried (4) |
   | src/outcome/remedy_test.rs: next_run_succeeds_as_the_command_to_run, next_fix_succeeds_as_the_instruction, next_report_succeeds_with_where_to_report, a_blank_query_refuses_with_the_text_flag, only_a_kind_refusal_is_told_to_correct_the_kind, a_refused_query_is_fixed_in_the_query_text | remedies | restated (6); the relation and operator list remedies dropped (2) |
   | output_test.rs (9), output/dry_run_test.rs (3), pager_test.rs (5), progress_test.rs (2), schemas_test.rs (3 carried `succeeds`, `refuses`, `fails` + the row sink's 4 restated as `rows_succeed_as_the_collected_writer`, `rows_succeed_as_the_fake_writer`, `rows_refuse_as_the_fake_writer`, `rows_fail_as_the_fake_writer`) | output | tests.tsv rows |
   | src/languages_test.rs: the_walk_does_not_enter_the_directories_the_linked_languages_declare, the_linked_languages_declare_their_directories | one language list | restated (2) |
   | resources/query/run/command_test.rs: succeeds, refuses, fails, the_rows_shape_keeps_every_row_and_counts_past_the_limit, the_executor_answers_as_the_old_engine_does (the 45 frozen answers byte for byte); run/schemas_test.rs (3) | query run | restated (5), carried (3) |
   | resources/query/run/command_test.rs: query_run_names_no_sdk_type, query_run_composes_one_scheduler (strong count 4), the_refusal_port_spans_every_validate_refusal, query_run_crosses_lint_once (C7, F3: `answered`, `CliRefusal` and `composition::build` over fakes) | query run through its seam | new (4) |
   | validate/command_test.rs (2), validate/schemas_test.rs (2): succeeds, refuses | query validate | tests.tsv rows |
   | tests/command_line.rs (7), tests/command_tree.rs (11), tests/readme.rs (1) | the command tree and line | carried |
   | tests/replay/*.rs and tests/fixtures/replay/spans.rs (40 rows: coverage 7, damage 1, filesystem 3, finish 3, languages 2, linking 2, lowering 1, manifests_* 7, governing 1, manifests 2, sdk 2, snapshot 1, walked 6, spans 1) | correctness through the SDK, dev-dependency (decision 5) | tests.tsv rows |
   | tests/smoke.rs: installs_and_runs, publishes_dry_run, links_its_languages | smoke, run at release (decision 8) | carried 3, restated 3 |
   | operator and relation command and schema tests (12) | describe dropped | dropped: not built |
   | timings_test.rs (8), timings/phases_test.rs (6) | no `--timings` | dropped: not built; the tools package's `ryo-profile` prints the timing output |

6. PROFILE
   MAY IMPORT: measure, lint, validate, language, corpus, cache, scheduler, store, programs, ryoql, plan, operators,
      screen, execute, project, relations, table, tree, the nine languages; never profile (owner D5);
      and as dev-dependencies section 1's Dev row (idiomatic-sh-ryo-measure with features ["fixtures"]:
      RecordingInstruments)
   TAKES INSTRUMENTS: `run<I>` takes the adapter and hands a clone to every service's `new`; `ryo`'s main passes
      `ryo_measure::InstrumentsOff::new()` (the product and gate images); the tools package's `ryo-profile` passes a
      `ryo_profile` adapter
   POINTS: none (no point of its own); its two commands are measured at the SDK's and the engine crates' points in the
      `*_metered` images and in the tools package's `ryo-profile`, and out of process by crate
   NOT MEASURED AT A POINT: each place below is per cell, per row, per element or per token (or has no work of its
      own); measured out of process by crate
      one cell rendered: none: per-cell
   SWAPPABLE PARTS: the adapter `run<I>` is handed -> `ryo_measure::Instruments` (`InstrumentsOff` in `ryo`; a
      `ryo_profile` adapter in the tools package's `ryo-profile`, whose lines are the only timing output); `--format`
      -> the private `Render`; the global allocator -> the binary picks it, jemalloc (perf row 37)
   OWNS: P4 (`ryo` start-up)
   BENCH: benches/performance.rs (divan, harness = false) through the crate's public entry, the `ryo` binary it builds
      (`env!("CARGO_BIN_EXE_ryo")`, `resources::run` composing `InstrumentsOff`), and its `fixtures` (`linked`,
      `store_directory`): `query run` over N and 4N files, `query validate` over N and 4N query texts, each printing
      ns-per-element, ns-per-element-4n, growth-percent
   LANDING GATE: none (no per-step point)
   DO NOT: time, count or trace anything outside the injected adapter; name ryo_profile or depend on
      idiomatic-sh-ryo-profile; add a profiling feature or a second binary; build a real tool inside the crate; put a
      point inside a per-cell, per-row, per-element or per-token loop
   DONE WHEN: (INTEGRATOR: bead .26 runs these once benchmarks (.25) has joined; repeated in section 5)
      cargo bench -p idiomatic-sh-ryo --bench performance -- --sample-count 3   exits 0 and prints the three growth
         measures for each bench
      cargo metadata --format-version 1 --no-deps \
         --manifest-path crates/ryo/crates/edges/idiomatic-sh-ryo/Cargo.toml \
         | jq -c '.packages[] | select(.name == "idiomatic-sh-ryo")
            | [(.features | has("profile")), [.targets[] | select(.kind | index("bin")) | .name]]' \
         prints [false,["ryo"]] (no profiling feature; one binary)
      (cd crates/ryo && cargo build -p idiomatic-sh-ryo --release --bins) && test -x target/release/ryo \
         && nm --defined-only target/release/ryo \
         | grep -cE -e 'ryo_profile|idiomatic_sh_ryo_profile|profile_tools|InstrumentsOnAdapter' \
            -e 'InstrumentsClockAdapter|InstrumentsRunCountersAdapter|RecordingInstruments' \
         prints 0 (G5, G6), run from the repository root (build 139's `.cargo/config.toml` sets `target-dir = "target"`)
      benchmark-collector profile crate:ryo_cli --by-crate --observers all --out /tmp/ryo_cli-profile   exits 0 and
         writes /tmp/ryo_cli-profile/by-crate.json
      python3 $C/checks/profiling.py static edges/cli && python3 $C/checks/profiling.py outputs /tmp/ryo_cli-profile \
         --crate ryo_cli   prints nothing
      for p in fastapi dagster hono ripgrep; do PRICE_BY_CRATE=1 MECH_PROJECT=$p \
         python3 $EVIDENCE/build/one-engine/scripts/price-root-split.py "$(git rev-parse --short=9 HEAD)" \
         || echo "BREACH $p"; done   prints a CRATE ryo_cli line within +0.2% for each and no BREACH line

7. HOLD THE PERFORMANCE

   | Perf gain | Where | Depends on |
   |---|---|---|
   | 37, allocator swap (jemalloc -14 to -17%) | `#[global_allocator]` statics in src/main.rs (jemalloc, :22; mimalloc on Windows, :3-6) and tests/replay/main.rs:34; the `cli-main` template requires them | the binary |
   | 54, per-worker pool budget | one `Stores::new(ColumnPoolService::new(), kit.clone())`: a clone to the scan, a clone to the population, the original to the cross-file use case; lint hands each job's active worker count | the `query run` composition |
   | 52 (room, not carried) | `query run` is one call per process and hands lint `kept_run::factory::off()` (owner D4), so nothing waits on a teardown; one rayon pool per process | the composition |

   Mechanisms it must not change: M19 (the owner-thread session is lint's), M48 (the command line admits nothing), one
   language list (decision 4), the binary picks the allocator.

   How each perf criterion of section 2 is measured:

   | Criterion | Command and workload | Who |
   |---|---|---|
   | G1 crate and total | `PRICE_COMPARE_TAG=<tag> python3 $EVIDENCE/build/one-engine/scripts/price-line-run.py <rev> <images> cg fastapi dagster hono ripgrep root`, then the `PRICE_BY_CRATE=1` loop | Integrator |
   | G3 | `price-malloc-calls.py <tag> <project>` | Integrator |
   | G5, G6 | the `cargo build ... && nm` line and the `cargo metadata` line of section 5 | Integrator |
   | start-up cells | `gate-window.py gate<rev> b139=$R new=<images>@<rev>`, `gate-compare.py gate<rev>` (gate-outcome.md:71-78); the zero-file start-up is the median of 5 runs | Integrator (gate .27) |

   The benchmarks that prove it:

   | Benchmark | Proves | Command | Who |
   |---|---|---|---|
   | crate bench `performance` (divan through the `ryo` binary) | `query run` and `query validate` flat from N to 4N (three growth measures; the Asymptote `performance/{crate}` lock holds); replaces the never-run `commands` bench | `cargo bench -p idiomatic-sh-ryo --bench performance -- --sample-count 3` | Integrator |
   | Asymptote ratchet `performance query/validate cpu-ms best 0.022` | `query validate` end to end, no worse than best (crates/ryo/.asymptote/operations/bf77391c...lock:7) | Asymptote over the `performance` bench | Integrator |
   | the 45 frozen `query run` answers | findings byte-identical to build 139 | `cargo test -p idiomatic-sh-ryo --lib the_executor_answers_as_the_old_engine_does` | Integrator |
   | start-up (startup-nine inside window-nine) | the P4 cells: every start-up cell at build 139 or better beyond NF | `for r in 1 2 3; do bash $EVIDENCE/build/codex/lane.sh window bash $EVIDENCE/build/tm-int/scripts/window-nine.sh gate<rev>r$r "b139=$REFERENCE_IMAGES@2a207464c,new=<images>@<rev>"; done` | Integrator (gate .27) |
   | price line by crate | G1 for `ryo_cli`: CRATE ryo_cli within +0.2%, no BREACH | the `PRICE_BY_CRATE=1` loop | Integrator |
   | linter parity benches | n/a: no linter bench calls this crate (sheet 8) | n/a | n/a |
   | allocation tests | n/a: nothing per file | n/a | n/a |

8. TASTEMAKER

   | Entry | What it holds |
   |---|---|
   | `crate-cli` | `idiomatic.arch/crate`, package idiomatic-sh-ryo, library ryo_cli, binary ryo, distribution shipped |
   | `idiomatic.arch/cli@0.14.0` on `crates/edges/idiomatic-sh-ryo` | probe "`query run` of a comment query over one `smoke.rs`", languages "linked"; its templates write `ProgressLine`, `ExitStatus`, `DryRun`, `RemedyText` and the `pub(crate)` items, and no `cli-timings` template; locked by Ryo's tastemaker.lock alone (decision 9) |
   | `internal-package-allowlist` on `crates/edges/idiomatic-sh-ryo/Cargo.toml` | the Ryo crates of section 1 and the nine languages; never the SDK, never idiomatic-sh-ryo-profile |
   | the build-script template | `build.rs` |
   | `edges-apart`, `distribution-wiring` | re-pointed to the new folder; the `command` spec on the commands |
   | `instruments-composed-at-edge` | the package names no `ryo_profile`; `ryo`'s main passes `InstrumentsOff` |
   | `library-surface`, `import-directions` | no crate imports `ryo_cli`; only the listed items are public |
   | `no-negated-feature-cfg`, `test-only-features` | the two test-support functions stay behind `fixtures`, out of the release binary |
   | `no-language-names` | the nine languages are named in `src/languages.rs` alone |
   | `no-local-timing` | `crates/edges/idiomatic-sh-ryo/src/**/*.rs`: no clock read, no `tracing` span of its own |

## 4. Checklist

| Line | This crate's pass condition | How to verify | Who |
|---|---|---|---|
| A1 sections in order | api.txt:39 USE CASES, :49 PORTS, :52 FACTORIES, :110 NO LONGER PUBLIC | read the file and line named | Builder |
| A2 use cases are the edge's entries | `resources`, `command`, `run` and its `CommandLine`, not traits | read the built crate | Builder |
| A3 ports declared by their user | n/a: no port | n/a | n/a |
| A4 implementer needs public | the two `fixtures` test-support functions the replay suite calls; stub compile | stub workspace compile (BUILD.md section 3 step 3) | Builder |
| A5 everything else private | the 166 lines `pub(crate)`, dropped or removed | read the built crate | Builder |
| A6 factories only from edges | the edge; no adapter of its own | read the built crate | Builder |
| A7 built API equals api.txt | `listing-diff.py ryo_cli` with `--features fixtures` (section 5) | `listing-diff.py ryo_cli` | Builder |
| B1 no public Option | `check-plain.py` prints nothing for edges/cli (`ProgressLine { Drawn, Silent }`) | `check-plain.py` | Builder |
| B2 no bare primitives | same (`RootPath`, `WorkerCount`, `ExitStatus`, `RemedyText`) | read the built crate | Builder |
| B3 one definition per concept | `check-types.py`; `RowLimit::DEFAULT` read from lint | `check-types.py` | Builder |
| B4 variants and fields listed | stub compile | stub workspace compile (BUILD.md section 3 step 3) | Builder |
| B5 no layout word | api.txt:39-60 | read the file and line named | Builder |
| C1 deps injected once | `WorkersToStartUseCaseImpl::new(edge.machine, kit)`, one scheduler, one `Stores`, the languages built once | read the built crate | Builder |
| C2 no store in a method | `check-di.py` prints nothing | `check-di.py` | Builder |
| C3 methods take what they act on | `run(arguments, edge)` | read the built crate | Builder |
| C4 generic injected types | the eight marker types `Cli*`, generic over the kit | read the built crate | Builder |
| C5 `dyn` once per call | `Box<dyn Write + Send>` per answer, `Arc<dyn ..Port>` per run, `&dyn Render` per command | read the built crate | Builder |
| C6 only edges name concrete implementations | the edge | read the built crate | Builder |
| C7 a test through fakes | the 4 new `query run` tests drive `answered`, `CliRefusal` and `composition::build` with fakes | read the built crate | Builder |
| D1 spec matches namespace | `cli` 0.14.0, no nu-hex (tm-entries.md:192-193) | read the file and line named | Integrator |
| D2 concept + primitive paths | `check-files.py` prints nothing for edges/cli | `check-files.py` | Builder |
| D3 one trait per concept | n/a: the edge has no concept trait | n/a | n/a |
| D4 no catch-all names | sheet 5t Files | read the built crate | Builder |
| D5 imports per directions | `check-graph.py`; Cargo.toml as item 1 | `check-graph.py` | Builder |
| E1 no open violation | tm-entries.md section 5.15, :219-220 carried by tm-entries.md section 4 | read the file and line named | Integrator |
| E2 entries exist | tm-entries.md:192-196 (allowlist with tree and measure) | read the file and line named | Integrator |
| E3 old-path rules re-pointed | the 7 shared rows that hard-code `cli/` (tm-entries.md section 4) | read the file and line named | Integrator |
| E4 new rules drafted | `idiomatic.arch/cli` 0.14.0 (tm-entries.md:261, :623) | read the file and line named | Integrator |
| F1 live gains name an item | rows 37, 54 (item 7) | read the built crate | Builder |
| F2 hot data in the store | prints lint's decoded `RunReport` | read the built crate | Builder |
| F3 allocation and crossing tests | `query_run_crosses_lint_once`; nothing per file | read the built crate | Builder |
| F4 perf section complete | section 2 | read the built crate | Builder |
| G1 benchmarks still build | the `commands` bench is gone, replaced; no linter bench calls this crate | read the built crate | Integrator |
| G2 stderr keys and events | the progress line unchanged; no `--timings` output (removed, F10) | read the built crate | Integrator |
| H1 owns one thing | "one command line turned into one call, its answer printed" | read the built crate | Builder |
| H2 levers change in one crate | allocator in main.rs; teardown in each composition.rs | read the built crate | Builder |
| I1 no open choice; commands | `check-workorders.py` prints nothing for edges/cli | `check-workorders.py` | Builder |
| I2 moves cover the concept | `coverage.py` 0 failures | `coverage.py` | Builder |
| I3 tests carried or explained | `tests-coverage.py` prints nothing; item 5 | `tests-coverage.py` | Builder |
| I4 commands run as written | section 5 | section 5 commands | Builder |
| I5 contracts compile together | stub workspace 0/0 | read the built crate | Builder |
| J1 quotes match | `check-quotes.py` 0 failures | `check-quotes.py` | Builder |
| J2 ledger complete | `check-ledger.py` 0 failures | `check-ledger.py` | Builder |
| J3 spec matches listing | spec.md: `Stores::new(..kit..)`, one binary, `run(.., CommandLine, I)`, `InstrumentsOff` in `ryo` | read the file and line named | Builder |
| K1 dataflow nodes | dataflow.dot:13-18 (entries `command`, `run`; factories `linked`, `store_directory`) | read the file and line named | Builder |
| K2 `dataflow.py` passes | 0 failures | read the built crate | Builder |
| K3 probe type-checks | stub compile including the probe | stub workspace compile (BUILD.md section 3 step 3) | Builder |
| L1 no language concept | `leaks.py` 0 (the nine languages only in `languages.rs`, `no-language-names`' exception) | `leaks.py` | Builder |
| L2 no rule concept | `leaks.py` 0 | `leaks.py` | Builder |
| L3 relations declared by languages | `leaks.py` 0 | `leaks.py` | Builder |
| L4 no benchmark pack read | scenarios.rs and the replay rule left behind to benchmarks | read the built crate | Builder |
| M1 semantic relations fit | lint's `LintPorts` changes, filled here, not the cli's contract | read the built crate | Builder |
| M2 no parser assumption | as M1 | read the built crate | Builder |
| M3 repository-wide answers | as M1 | read the built crate | Builder |
| M4 earlier phase fits | as M1 | read the built crate | Builder |
| M5 nothing semantic dropped | as M1 | read the built crate | Builder |
| N1 wall P1 | crate profile `P1-wall` | `benchmark-collector profile crate:ryo_cli` (section 5) | Integrator |
| N2 CPU P2 | crate profile `P2-cpu` | `benchmark-collector profile crate:ryo_cli` (section 5) | Integrator |
| N3 phase clocks | n/a: P3 `n` for cli (profiling.md:231) | n/a | n/a |
| N4 start-up P4 | the start-up cells of section 2; `HARNESS_STARTUP` keeps its three keys | read the built crate | Integrator |
| N5 warm and one edit | n/a: P5 `n` for cli (profiling.md:233) | n/a | n/a |
| N6 CPU samples | `ryo_cli` in `P6-samples` | `benchmark-collector profile crate:ryo_cli` (section 5) | Integrator |
| N7 off-CPU | n/a: no point (settlement 6) | n/a | n/a |
| N8 call time | n/a: no point | n/a | n/a |
| N9 latency | n/a: no point | n/a | n/a |
| N10 thread utilisation | n/a: P11 `n` (profiling.md:238) | n/a | n/a |
| N11 start-up by crate | `ryo_cli` in `P12-startup-ir` | `benchmark-collector profile crate:ryo_cli` (section 5) | Integrator |
| N12 instructions | the `PRICE_BY_CRATE=1` loop | the `PRICE_BY_CRATE=1` loop (section 5) | Integrator |
| N13 inclusive | `ryo_cli` in `P14-inclusive` | `benchmark-collector profile crate:ryo_cli` (section 5) | Integrator |
| N14 cache misses | `P15-cache-misses` | `benchmark-collector profile crate:ryo_cli` (section 5) | Integrator |
| N15 branch misses | `P16-branch-misses` | `benchmark-collector profile crate:ryo_cli` (section 5) | Integrator |
| N16 hardware | cycles and IPC, or `unsupported` | read the built crate | Integrator |
| N17 peak RSS | `P18-peak-rss` | `benchmark-collector profile crate:ryo_cli` (section 5) | Integrator |
| N18 peak heap | `P19-peak-heap` | `benchmark-collector profile crate:ryo_cli` (section 5) | Integrator |
| N19 heap at peak | `P20-heap-at-peak` | `benchmark-collector profile crate:ryo_cli` (section 5) | Integrator |
| N20 allocator calls | `P21-alloc-calls`; G3 | `benchmark-collector profile crate:ryo_cli` (section 5) | Integrator |
| N21 allocated bytes | `P22-alloc-bytes` | `benchmark-collector profile crate:ryo_cli` (section 5) | Integrator |
| N22 allocations independent of N | n/a: cli `n` (profiling.md:273) | n/a | n/a |
| N23 cell crossings | n/a: P24 `n` (profiling.md:251) | n/a | n/a |
| N24 retained bytes | n/a: execute only | n/a | n/a |
| N25 page faults | crate profile | `benchmark-collector profile crate:ryo_cli` (section 5) | Integrator |
| N26 context switches | crate profile | `benchmark-collector profile crate:ryo_cli` (section 5) | Integrator |
| N27 migrations | crate profile | `benchmark-collector profile crate:ryo_cli` (section 5) | Integrator |
| N28 syscalls | `P29-syscalls` | `benchmark-collector profile crate:ryo_cli` (section 5) | Integrator |
| N29 file bytes | `P30-io-bytes` | `benchmark-collector profile crate:ryo_cli` (section 5) | Integrator |
| N30 kept-store size | n/a: cache only | n/a | n/a |
| N31 session counters | n/a: P32 `n` for cli (profiling.md:259) | n/a | n/a |
| N32 node counters | n/a: P33 `n` for cli (profiling.md:260) | n/a | n/a |
| N33 rows in and out | n/a: no point | n/a | n/a |
| N34 outcomes | n/a: no point; the exit `Outcome` is printed as build 139 prints it | n/a | n/a |
| N35 growth | bench at N and 4N, three measures | read the built crate | Integrator |
| N36 micro-bench | `performance` bench through the `ryo` binary and `fixtures` | read the built crate | Builder |
| N37 rule compile times | n/a (profiling.md:265) | n/a | n/a |
| N38 binary size | `ryo_cli` in `P39-binary-bytes` | `benchmark-collector profile crate:ryo_cli` (section 5) | Integrator |
| N39 compile time | `P40-compile-s` | `benchmark-collector profile crate:ryo_cli` (section 5) | Integrator |
| N40 tool: clock | n/a: no point | n/a | n/a |
| N41 tool: allocations | n/a: no point | n/a | n/a |
| N42 tool: counts | n/a: POINTS none, so no `<crate>_enters_every_point` | n/a | n/a |
| N43 tool: trace | n/a: no point | n/a | n/a |
| N44 tool: instructions | n/a: no point | n/a | n/a |
| N45 tool: samples | n/a: no point | n/a | n/a |
| N46 tool: heap | n/a: no point | n/a | n/a |
| N47 tool: hardware | n/a: no point | n/a | n/a |
| N48 tool: run counters | `ryo` passes `InstrumentsOff` (RunCounters Off); the tools package's `ryo-profile` passes the real adapters | read the built crate | Integrator |
| N49 the kit in every service | an edge composes it; `run<I: Instruments>` generic | read the built crate | Builder |
| N50 typed points | n/a: no point, so no `CliPoint` | n/a | n/a |
| N51 no point per element | one cell rendered: per cell | read the built crate | Builder |
| N52 swappable parts injected | SWAPPABLE PARTS of item 6 | read the built crate | Builder |
| N53 only edges pick tools | no `ryo_profile` in the package (B7); `profiling.py static edges/cli` prints nothing | `profiling.py static edges/cli` | Builder |
| N54 zero cost off | `ryo` passes `InstrumentsOff`; G4, G5, G6 | read the built crate | Integrator |
| N55 per-step landing-gate line | n/a: no per-step point | n/a | n/a |
| N56 PROFILE item complete | item 6; `profiling.py static edges/cli` prints nothing | `profiling.py static edges/cli` | Builder |
| N57 IMPORTS name measure | sheet IMPORTS and MAY IMPORT name `measure` | read the built crate | Builder |
| N58 no withdrawn design | `profiling.py static` prints nothing | `profiling.py static` | Builder |
| N59 crate in every measure | `profiling.py outputs /tmp/ryo_cli-profile --crate ryo_cli` prints no MISSING line | `profiling.py outputs /tmp/ryo_cli-profile --crate ryo_cli` | Integrator |

115 lines: 88 applicable, 27 n/a (A3, D3, N3, N5, N7, N8, N9, N10, N22, N23, N24, N30, N31, N32, N33, N34, N37,
N40-N47, N50, N55).

## 5. Done when

9. DONE WHEN:

### Builder checks (in your worktree, against the stubs; these finish the bead)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| B1 | the crate compiles with every warning as an error | `RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo --all-targets --all-features --offline` | exits 0 with no warning |
| B2 | the public interface equals api.txt | see B2 below | prints nothing and exits 0 |
| B3 | clippy is clean | `cargo clippy -p idiomatic-sh-ryo --all-targets --all-features --offline -- -D warnings` | exits 0 with no warning |
| B4 | every test that reaches no stub body passes | `cargo test -p idiomatic-sh-ryo --all-features --lib --bins --tests --no-fail-fast` | none ignored; each failing test panics at a stub's `todo!()` and build-notes.md lists it as STUB-GAP |
| B5 | main's 3 smoke tests build (they run at release, decision 8) | `cargo test -p idiomatic-sh-ryo --test smoke --no-run` | exits 0 |
| B6 | no SDK, old crate, flag, clock or timing span in the crate | see B6 below | prints nothing |
| B7 | the package names no `ryo_profile` and depends on no idiomatic-sh-ryo-profile (owner D5) | see B7 below | prints nothing |
| B8 | the frozen answers' index is build 139's | see B8 below | exits 0 |
| B9 | the PROFILE item and the listing agree | `python3 $C/checks/profiling.py static edges/cli` | prints nothing |

```bash
# B2: list the built crate's public items (with the test-only fixtures feature) and compare them with api.txt.
cargo public-api -p idiomatic-sh-ryo --features fixtures -sss > /tmp/ryo_cli.api && \
  python3 $C/checks/listing-diff.py ryo_cli /tmp/ryo_cli.api
# B6: the crate names no SDK or old crate, no second language list, no QUIET static, no profile feature, no clock.
# The test `query_run_names_no_sdk_type` builds its pattern with `concat!` so it does not match itself, and the moved
# row sink keeps no trait named `RowSinkPort` (its methods are `RowsSchema`'s own).
git grep -nE -e 'ryo_sdk|ryo_core|ryo_values|linked_sdk|linked_connections|RowSinkPort|static QUIET' \
  -e 'phase-diagnostic|feature = "profile"|mod timings|static PROGRESS|std::time::Instant|SystemTime|cpu_time' \
  -e 'tracing_chrome|info_span|tracing::span' -- crates/ryo/crates/edges/idiomatic-sh-ryo/src
# B7: no ryo_profile and no profile dependency anywhere in the package.
git grep -n -e 'ryo_profile' -e 'idiomatic-sh-ryo-profile' -- crates/ryo/crates/edges/idiomatic-sh-ryo
# B8: the 45 frozen answers' index is byte-identical to build 139's.
git diff --no-index --exit-code \
  <(git show 2a207464c:crates/ryo/cli/src/resources/query/run/command_test/frozen/index.txt) \
  crates/ryo/crates/edges/idiomatic-sh-ryo/src/resources/query/run/command_test/frozen/index.txt
```

### Integrator checks (bead .26, when the crate joins the integration branch; not yours)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| I1 | every default tests.tsv row passes against the real crates | `cargo test -p idiomatic-sh-ryo --all-features --lib --bins --tests --no-fail-fast` | exits 0; `test result:` lines sum to 112 passed, 0 failed, 0 ignored, each default row among the names |
| I2 | the program depends on no SDK and no profiling crate (G6) | `cargo tree -p idiomatic-sh-ryo -e normal --prefix none \| grep -cE 'idiomatic-sh-ryo-sdk\|idiomatic-sh-ryo-profile\|crabgrind\|perf-event2\|tracing-chrome\|dhat'` (in crates/ryo) | prints 0 |
| I3 | Tastemaker passes on the crate (edges-apart, cli, command, allowlist) | `(cd crates/ryo && ../../target/release/tm check)` | exits 0 with no finding under crates/ryo/crates/edges/idiomatic-sh-ryo |
| I4 | the crate bench runs at N and 4N | `cargo bench -p idiomatic-sh-ryo --bench performance -- --sample-count 3` | exits 0 and prints the three growth measures for each bench |
| I5 | no profiling feature; one binary | see I5 below | prints `[false,["ryo"]]` |
| I6 | the release `ryo` links no profile or test-only code (G4, G5, G6) | see I6 below | `test -x` passes and the count prints 0 |
| I7 | the crate appears in every per-crate measure | `benchmark-collector profile crate:ryo_cli --by-crate --observers all --out /tmp/ryo_cli-profile` | exits 0 and writes /tmp/ryo_cli-profile/by-crate.json |
| I8 | no per-crate measure is missing | `python3 $C/checks/profiling.py outputs /tmp/ryo_cli-profile --crate ryo_cli` | prints nothing |
| I9 | instructions within +0.2% of build 139 (gate G1) | see I9 below | prints a CRATE ryo_cli line within +0.2% for each and no BREACH line |
| I10 | allocator calls within +0.5% of build 139 (gate G3) | see I10 below | prints MALLOC lines within +0.5% and no BREACH line |

```bash
# I5: the package has no profile feature and builds exactly one binary.
cargo metadata --format-version 1 --no-deps --manifest-path crates/ryo/crates/edges/idiomatic-sh-ryo/Cargo.toml \
  | jq -c '.packages[] | select(.name == "idiomatic-sh-ryo")
      | [(.features | has("profile")), [.targets[] | select(.kind | index("bin")) | .name]]'
# I6: count profile and test-only symbols in the release ryo (0), from the repository root: cargo runs in crates/ryo and
# build 139's .cargo/config.toml puts the target in the repository's `target`; `test -x` refuses a missing binary.
(cd crates/ryo && cargo build -p idiomatic-sh-ryo --release --bins) && test -x target/release/ryo \
  && nm --defined-only target/release/ryo \
  | grep -cE -e 'ryo_profile|idiomatic_sh_ryo_profile|profile_tools|InstrumentsOnAdapter|InstrumentsClockAdapter' \
    -e 'InstrumentsRunCountersAdapter|RecordingInstruments|Crossings|CountingStore|CountingAllocator'
# I9: instruction counts by crate on each gate workload, compared with build 139.
for p in fastapi dagster hono ripgrep; do
  PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 $EVIDENCE/build/one-engine/scripts/price-root-split.py "$(git rev-parse --short=9 HEAD)" || echo "BREACH $p"
done
# I10: allocator calls on each gate workload, compared with build 139.
for p in fastapi dagster hono ripgrep; do
  python3 $EVIDENCE/build/one-engine/scripts/price-malloc-calls.py "$(git rev-parse --short=9 HEAD)" $p || echo "BREACH $p"
done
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
| use `Option` in a public signature, a bare primitive, or any lint suppression (`#[allow]`, `#[expect]`, an allow-list entry) |
| read a clock, an environment variable or a cargo feature to change behaviour |
| touch another crate, the workspace manifest or lock, `main`, CI, or the contracts |
| depend on the SDK outside `[dev-dependencies]` |
| shape `query run`'s table here (lint's `rows` answers it); keep a second language list |
| make an item public beyond api.txt; build `operator` or `relation` |
| restore the never-run `commands` bench (benches/performance/**); item 1's `performance` bench replaces it |
| add a cargo feature other than `fixtures` (no `profile`, no `phase-diagnostic`, no language features), a `static` switch or a cfg switch |
| name `ryo_profile`, depend on idiomatic-sh-ryo-profile or add a second binary (owner D5) |
| add `--timings` or any timing view, read a clock or open a `tracing` span in the crate: timing a run is the tools package's `ryo-profile` |
| write the workspace `Cargo.toml`, `Cargo.lock`, `release-plz.toml`, `tastemaker.toml` or `tastemaker.lock` (beads .26 and .1) |
| skip, ignore or record as known a failing test |
| edit Tastemaker code or a contracts page (fixes go in build-notes.md); `rm` with a glob |
