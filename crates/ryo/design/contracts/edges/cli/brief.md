# Build edges/cli

BEAD: ryo-fmx3.1.13.23.5.24            WORKTREE: /workspaces/ryo-build/cli
CRATE: crates/ryo/crates/edges/idiomatic-sh-ryo      (package idiomatic-sh-ryo, library ryo_cli, binaries ryo and ryo-profile)

Paths used below: C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts; $EVIDENCE = /workspaces/ryo-poc-evidence/next.

## What you are building

The command line is the product's `ryo` binary: one command line turned into one call, its answer printed. It has two
commands, `query run` and `query validate` (`operator` and `relation` are not built: owner, 29 Nov, "crate? delete both.").
It composes `query run` itself, as the released version did: lint's `RowsUseCaseImpl` over its own `LintPorts`, and
validate's `ValidateUseCaseImpl`, built in each command's `composition.rs`, with its own one language list (the nine languages,
always linked) and no SDK dependency. Its public surface is the edge's entry: `resources`, `resources::command()` and
`resources::run(RootPath, WorkerCount, I)`, plus two `fixtures`-gated test-support functions the replay suite calls. The
`ryo` binary's `main` passes `InstrumentsOff::new()` to `resources::run`; a second binary, `ryo-profile`, passes
`ryo_profile::outbound::instruments::factory::on()` or the one adapter `--tool <name>` names, and prints its `lines()`. The `ryo`
binary has no `--timings` and prints no timings: timing a run is `ryo-profile` (flags-audit.md F10). The command line also rewrites the workspace-level files of `crates/ryo` that moves.tsv names.

## Success: the crate passes when every row holds

| Criterion | Measure | Pass | Checked by | When |
|---|---|---|---|---|
| Compiles clean | `cargo check --all-targets --all-features` with `-Dwarnings` | exit 0, 0 warnings | Builder (stubs), Integrator | bead .24; bead .26 |
| Public interface equals api.txt | `listing-diff.py ryo_cli` with `--features fixtures` | prints nothing (5 public lines: 3 USE CASES, 0 PORTS, 2 FACTORIES under `fixtures`) | Builder | bead .24 |
| Every tests.tsv test passes | `cargo test -p idiomatic-sh-ryo --all-features --lib --bins --tests` | 114 passed by name (154 rows less 28 dropped, 6 smoke rows that run at release, 6 distribution rows kept in place), 0 failed, 0 ignored | Builder (stub-free), Integrator | bead .24; bead .26 |
| Checklist A-N | item 8 | every line PASS or `n/a` with its reason | Builder and Integrator | bead .24; bead .26 |
| Findings identical to build 139 | the 45 frozen `query run` answers | byte-identical (`command_test/frozen/index.txt` and the answers) | Builder (index), Integrator (answers) | bead .24; bead .26 |
| G1 instructions, this crate | `PRICE_BY_CRATE=1 price-root-split.py`, CRATE ryo_cli | +0.2% or less on fastapi, dagster, hono, ripgrep (gate-nocopy.md:13) | Integrator | bead .26 |
| G1 program total | TOTAL line of the same run | +0.2% or less | Integrator | bead .26 |
| G3 allocator calls | `price-malloc-calls.py` | +0.5% or less (gate-nocopy.md:15) | Integrator | bead .26 |
| G4 test-only code | `nm` over the release `ryo` | 0 `Crossings`, `CountingStore`, `CountingAllocator` | Integrator | bead .26 |
| G5, G6 the `ryo` binary | `nm --defined-only target/release/ryo` | 0 `ryo_profile`, `idiomatic_sh_ryo_profile`, `InstrumentsOnAdapter`, `InstrumentsClockAdapter`, `InstrumentsRunCountersAdapter`, `RecordingInstruments`; `ryo-profile` 1 or more; no `profile` feature (gate-nocopy.md:17-18, :112-120) | Integrator | bead .26 |
| Bar cells: start-up (owned, P4) | `startup_wall`, `startup_cpu` | <= b139 x (1 + NF), build 139 re-measured in the same window, medians of three passes (values below) | Integrator (gate .27) | bead .27 |
| Per-step seams | none (no per-step point) | n/a | n/a | n/a |
| Expected improvements | none of its own (gate-outcome.md) | n/a | n/a | n/a |

Start-up cells (build 139 median of the nf139 copy, NF, gate-outcome.md line). Python was 317.9 ms at the landing (gates.tsv:3);
TypeScript and Rust were first measured by nf139:

| bench | startup_wall | startup_cpu |
|---|---|---|
| django | 300.0 ms, NF 2.69% (:286) | 298.3 ms, NF 2.71% (:287) |
| pandas | 303.1 ms, NF 3.07% (:302) | 301.3 ms, NF 2.90% (:303) |
| fastapi | 312.4 ms, NF 6.51% (:318) | 312.1 ms, NF 6.50% (:319) |
| dagster | 298.5 ms, NF 2.21% (:334) | 298.2 ms, NF 2.21% (:335) |
| hono | 27.3 ms, NF 3.20% (:350) | 27.2 ms, NF 3.11% (:351) |
| vite | 27.5 ms, NF 1.43% (:366) | 27.3 ms, NF 1.40% (:367) |
| ripgrep | 21.8 ms, NF 1.65% (:382) | 21.6 ms, NF 1.68% (:383) |
| clap | 21.7 ms, NF 1.26% (:398) | 21.5 ms, NF 1.11% (:399) |

## Before you start

- Read: `api.txt` (5 public lines; 157 under NO LONGER PUBLIC: 98 `pub(crate)`, 59 dropped or removed), `sheet.md` sections 5t
  (Files), 5r (the `query run` and `query validate` compositions, field by field; it holds over 5, 5t, 5j, 6, 7), 7, 8,
  RECONCILE and PROFILING 29 Nov, and the NO-TIMINGS-FLAG 30 Nov paragraph at its top; flags-audit.md F8, F9, F10 (as settled 30 Nov), F17; `BUILD.md` step 3.
- Your dependencies are the generated stubs (BUILD.md step 3):
  `git -C /workspaces/idiomatic-public-benchmark show 2a207464c:crates/ryo/Cargo.lock > <scratch>/Cargo.lock`, then
  `STUB_LOCK=<scratch>/Cargo.lock python3 C/checks/stub-workspace.py C <out>`. The crate is its own workspace root, each Ryo
  dependency an absolute path into `<out>`, build 139's lock beside it, offline. Stubs have no `fixtures` feature.
- Ryo crates imported (18 and the nine languages): lint, validate, language, corpus, cache, scheduler, store, programs,
  ryoql, plan, operators, screen, execute, project (package `idiomatic-sh-ryo-cross_file`), relations, table, tree, measure;
  profile (`idiomatic-sh-ryo-profile`, named only by the `ryo-profile` binary); css, go, html, json, markdown, python, rust,
  toml, typescript.
- Outside crates, the tip's unchanged: anstream, clap, indicatif, serde, serde_json, tracing,
  tracing-subscriber (the progress line), thiserror; not tracing-chrome (only `--timings` used it); tikv-jemallocator under its target cfg. Dev: idiomatic-sh-ryo-sdk (replay suite only), divan.

1. CREATE THE CRATE

   Cargo.toml (package `idiomatic-sh-ryo`, library `ryo_cli`):
   - `[dependencies]`: the Ryo crates above, `idiomatic-sh-ryo-profile`, the nine languages (always linked: no per-language
     feature, F17), the outside crates above.
   - `[features]`: `fixtures` only (makes `linked()` and `resources::store_directory()` public for the replay suite). No
     `profile`, no `phase-diagnostic`, no language features.
   - `[[bin]] name = "ryo"` (src/main.rs); `[[bin]] name = "ryo-profile"` (path `src/bin/ryo_profile/entry.rs`).
   - `[dev-dependencies]`: `idiomatic-sh-ryo-sdk` (replay suite only; never a normal dependency), divan,
     `idiomatic-sh-ryo-measure` with `features = ["fixtures"]`.
   - `[[bench]] name = "performance"`, `harness = false`. `build.rs` writes `src/languages.rs`.

   Source tree (sheet 5t Files, per the `cli` and `command` specs):
   ```
   Cargo.toml  build.rs  LICENSE  README.md
   src/main.rs                      cli-main: the jemalloc #[global_allocator]; passes InstrumentsOff::new() to resources::run
   src/bin/ryo_profile/entry.rs     ryo-profile: passes ryo_profile::outbound::instruments::factory::on() or the --tool adapter, then prints its lines()
   src/lib.rs  src/edge.rs (Edge)  src/cases.rs  src/languages.rs (generated: linked(), the one file naming the nine languages) + languages_test.rs
   src/resources.rs                 command, edge_at, run, the store constant, store_directory
   src/resources/query.rs           QueryCommand and its run
   src/resources/query/run.rs, validate.rs                         mod lines only
   src/resources/query/run/         command.rs composition.rs schemas.rs command_test.rs schemas_test.rs command_test/frozen/** (the 45 answers and index.txt)
   src/resources/query/validate/    command.rs composition.rs schemas.rs command_test.rs schemas_test.rs
   src/outcome.rs (Outcome, ExitStatus) + outcome_test.rs   src/outcome/remedy.rs (Next, RemedyText, Remedy) + remedy_test.rs
   src/output.rs + output_test.rs   src/output/{dry_run,pager,progress,schemas}.rs and their _test.rs (the private Render adapters, F9;
                                    progress.rs also holds the private install of the progress line's subscriber)
   no src/timings.rs, no src/timings/: the `ryo` binary has no `--timings` (F10)
   tests/command_line.rs tests/command_tree.rs tests/command_tree/surface.txt tests/readme.rs tests/smoke.rs tests/profile.rs
   tests/replay/*.rs  tests/fixtures/{empty,manifest,manifests,replay,sample}/**
   benches/performance.rs
   ```

2. MOVE THE CODE (moves.tsv, 277 rows)

   Counts by kind: path-only 113, signature 26, rewritten 23, restored-main 2, new 3, left-behind 110 = 277. All from
   2a207464c `crates/ryo/cli/` unless marked; destination under the crate folder unless it starts `crates/ryo/`.

   | Destination concept | Source -> destination | Kind | What changes |
   |---|---|---|---|
   | crate root (4) | Cargo.toml, build.rs (rewritten); LICENSE, README.md (path-only) | as kind | manifest of item 1; build.rs writes ONE language list (`connections()` building `ryo_language::Languages`, skips from each connection's `WalkEngine::skips`) |
   | binaries (3) | src/main.rs (rewritten: the jemalloc statics stay, row 37); new src/main.rs (passes `InstrumentsOff::new()`, names no ryo_profile item); new src/bin/ryo_profile/entry.rs | rewritten 1, new 2 | the two binaries, no cfg |
   | src/ top level (6) | lib.rs, edge.rs, cases.rs, resources.rs, languages_test.rs (signature); languages.rs (rewritten: generated `linked()`, replacing `linked`, `linked_connections`, `linked_sdk`, `skipped`) | signature, rewritten | types to their owners (`RootPath`, `WorkerCount`, `CacheDirectory`); SURFACE: 3 public lines plus 2 `fixtures` ones |
   | outcome (4) | outcome.rs, outcome/remedy.rs, remedy_test.rs (signature); outcome_test.rs (path-only) | signature 3, path-only 1 | `Outcome::code -> ExitStatus`; `Next::{Fix, Run}(RemedyText)`; one catch-all arm for `#[non_exhaustive]` `LintError` (decision 21.6) |
   | output (22) | output.rs (rewritten); output/dry_run.rs, progress.rs, progress_test.rs (signature); timings.rs lines 92-99 -> progress.rs (signature: build 139's `Timings::Off` branch becomes the private `output::progress::install(&dyn Render)`, the progress layer on `Drawn`, nothing on `Silent`, no clock); dry_run_test.rs, pager.rs, pager_test.rs, output_test.rs (path-only); output/schemas.rs (rewritten); 2a207464c core/src/outbound/row_sink{.rs, interface, types, errors, factory, adapters.rs, adapters/collect.rs, collect/adapter.rs, collect/connection.rs} -> schemas.rs (rewritten); row_sink collect/adapter_test.rs, fixtures/fake_test.rs -> schemas_test.rs (rewritten); schemas_test.rs (signature) | rewritten 13, signature 5, path-only 4 | `DryRun { Planned, Performed }`; `ProgressLine { Drawn, Silent }` from `layer<S>(Format)`, no `QUIET` static (F8); the four `Format` matches become one private `Render` picked at composition (F9); `RowsSchema` writes lint's `RunReport` straight to the writer; core's `RowSinkPort` becomes private code here; its 4 tests restated |
   | resources/query (59) | query.rs, run.rs, validate.rs (path-only); query/run/** (46 path-only: command_test and the frozen answers), run/composition.rs (f4ae3bd802, restored-main: main's shape on the new crates), run/command.rs (rewritten), 3 signature; query/validate/composition.rs (rewritten), 4 signature | path-only 49, restored-main 1, rewritten 2, signature 7 | `query run` composes as item 4 a; `query validate` composes `ValidateUseCaseImpl::new(ValidatePorts { .. })`; the texts checked through schemas before anything is built |
   | tests (54) | command_line.rs, command_tree.rs, readme.rs (path-only); command_tree/surface.txt (signature: loses the four commands and every `--timings` line); smoke.rs (f4ae3bd802, restored-main); replay/*.rs (14 path-only; governing, languages, manifests, sdk signature; main.rs, snapshot.rs rewritten); fixtures/** (27 path-only; replay/base.rs signature; replay/fetch.rs rewritten) | path-only 44, signature 6, rewritten 3, restored-main 1 | replay suite over `linked()` in place of `linked_sdk()`; `sdk.rs` loses the SDK catalog walk |
   | benches (1) | new -> benches/performance.rs | new | one divan bench per command through the `ryo` binary (`env!("CARGO_BIN_EXE_ryo")`), at N and 4N, run by the Asymptote template `performance/{crate}` |
   | workspace files of crates/ryo (14) | crates/ryo/{.cargo/mutants.toml, .config/nextest.toml, README.md, clippy.toml, deny.toml, docs/README.md, tastemaker/package.toml, tastemaker/templates/<6>/**} (path-only, same place: nothing to do); crates/ryo/scripts/routes-rerecord.sh (rewritten) | path-only 13, rewritten 1 | `scripts/routes-rerecord.sh`: its `languages/<language>/` paths become `crates/languages/idiomatic-sh-ryo-<language>/` (yours). The workspace `Cargo.toml`, `Cargo.lock`, `release-plz.toml`, `tastemaker.toml` and `tastemaker.lock` are not this crate's: their rows are in BUILD.md (steps 1 and 4, beads .1 and .26), and you do not touch them |

   (Per-group kind totals sum to the tsv's; check with `awk -F'\t' 'NR>2{print $5}' C/edges/cli/moves.tsv | sort | uniq -c`.)

   LEFT BEHIND (110 rows):
   | Source | Why |
   |---|---|
   | src/resources/{operator,relation}.rs and ** (26 rows) | dropped: "crate? delete both." |
   | src/resources/query/run/rendering.rs | lint's `rows` answers the table (decision 2) |
   | src/timings.rs (all but lines 92-99), src/timings/phases.rs, phases_test.rs, timings_test.rs (4 rows) | owner, 30 Nov: "i dont want flags. i want different adapters": the `ryo` binary has no `--timings`; timing a run is `ryo-profile` passing a `ryo_profile` adapter, whose lines it prints |
   | benches/performance/** (20 files: main.rs, measure.rs, operator, query, relation) | the never-run `commands` bench (main deleted it, cli spec 0.13.0); item 1's `performance` bench replaces it |
   | tests/call_count.rs, tests/fixtures/feature_contracts/** (44), the replay rule fixture, replay/counting.rs (main's) | main's tests not carried; scenarios.rs and the replay rule go to benchmarks (they read a Tastemaker rule) |
   | crates/ryo/distribution/** test files (smoke, target, proof, registries) | kept where they are (decision 7) |
   | crates/values domain rows (2), core row_sink fixtures | to their owners; the row sink's fixtures go with the port |

3. MATCH THE PUBLIC INTERFACE (api.txt, 5 lines)

   | Group | Count | What |
   |---|---|---|
   | USE CASES (the edge's entries) | 3 | `pub mod ryo_cli::resources`; `resources::command() -> clap::Command`; `resources::run<I: Instruments>(RootPath, WorkerCount, I) -> std::process::ExitCode` |
   | PORTS | 0 | none |
   | FACTORIES (under `fixtures`) | 2 | `ryo_cli::linked() -> ryo_language::Languages`; `resources::store_directory() -> ryo_cache::CacheDirectory` |

   Must NOT be public (157 lines under NO LONGER PUBLIC: 98 `pub(crate)`, 59 dropped or removed): `Edge`, `edge_at`, every
   `QueryCommand`, `*Arguments`, `command::run`, `Outcome`, `ExitStatus`, `Next`, `Remedy` and its impls, `RemedyText`,
   `Format` (now private renders), `DryRun`, `ProgressLine`, `output::progress::install`, the marker types `Cli*`.
   Not built at all: every `ryo_cli::timings` item and `EventName` (removed: no `--timings`), every `operator`/`relation` item (dropped).

4. DEPENDENCY INJECTION AND NO FLAGS

   a) What the edge composes

   | Constructor / entry | What it is handed | Who calls it |
   |---|---|---|
   | `resources::run(RootPath, WorkerCount, I: Instruments)` | the start directory, the workers, the adapter | `src/main.rs` (`InstrumentsOff::new()`), `src/bin/ryo_profile/entry.rs` (`ryo_profile::outbound::instruments::factory::on()` or `--tool`) |
   | `query run` composition (`src/resources/query/run/composition.rs`, sheet 5r) | `pool(edge)`: `WorkersToStartUseCaseImpl::new(edge.machine).workers_to_start(WorkersAsked(0))`, `scheduler = Arc::new(ryo_scheduler::outbound::scheduler::factory::rayon(workers))` once per process (private `Pool { scheduler, workers }`); `build(edge, budget, pool)`: `languages = crate::languages::linked()`, `port = Arc::new(linked(languages))`, `stores = Stores::new(ColumnPoolService::new(), kit.clone())` once (a clone to the scan, the original to the cross-file), the six private marker types `CliSyntax`, `CliLower`, `CliLoad`, `CliCheck`, `CliScan`, `CliLint`; `LintPorts<CliLint>` field by field as lint's api.txt (`load`, `population` held directly, `scan` with `LocateService::new(kit.clone())`, `receive`, `cross_file`, `disk_corpus` over corpus `ignore(root, given, edge.skipped)`, `given_corpus` over `memory(..)`, `globs: globset()`, `kept_run: kept_run::factory::off()` (keeps nothing), `session_report: session_report::factory::off()`, `refusal: CliRefusal(validate)`, `scheduler`, `workers`, `spread`, `instruments: kit`); `rows = RowsUseCaseImpl::new(RowsPorts { lint: ports, memory: Arc::new(sysinfo(budget)) })` (`MemoryBudget::Machine` for `--memory-budget 0`, else `Bytes(n)`); `validate = ValidateUseCaseImpl::new(ValidatePorts { check, judge, language, instruments })`; private `Composed { rows, validate }` | `query run`'s `command.rs`, which calls the private `answered(rows, validate, texts, request, edge, out)` |
   | `query validate` composition | the same `CliSyntax`, `CliLower`, `CliCheck` reached as `crate::resources::query::run::composition::{..}` | `query validate`'s `command.rs` |

   b) What the command line must never build or reach for: the SDK (dev-dependency only); a second language list; a
   global or static (`QUIET` goes, F8); query run's table shape (lint's `rows` answers it); a session, cache or hash of its
   own; `ryo_profile` outside `src/bin/ryo_profile/entry.rs`; a clock read (`std::time::Instant`, `SystemTime`, `cpu_time`) or a
   `tracing` span of its own anywhere in the crate, both binaries included (`no-local-timing` holds it). Only `composition.rs`
   files name a factory.

   c) No config flags: no cargo feature but `fixtures`, no environment read for behaviour, no mode argument matched in
   many places, no cfg switch. Build 139's flags here and what replaced them (flags-audit.md):
   | Flag at build 139 | Replaced by |
   |---|---|
   | F8 `static QUIET: AtomicBool` (progress.rs:16, set by output.rs:256) | `layer<S>(Format)` and `planned(Format, ..)` take the choice; `Silent` for quiet or a non-terminal stderr |
   | F9 `Format { Json, Markdown, Quiet, Terminal }` matched at five sites | one private `Render` (`TerminalRender`, `JsonRender`, `MarkdownRender`, `QuietRender`) picked in `resources.rs`'s composition; every command takes `&dyn Render` |
   | F10 `--timings` (`Timings { Off, Tree, Chrome, Phases }`, `TimingsGuard`, `phase-diagnostic` feature and cfgs) | nothing in `ryo`: no `--timings`, it passes `InstrumentsOff` and prints no timings; timing a run is `ryo-profile` passing a `ryo_profile` adapter chosen once at its edge (`tree` -> `--tool clock`, `chrome` -> `--tool trace`, `phases` -> `--tool run_counters`), whose `lines()` its output prints, with no clock read of its own |
   | F17 nine per-language cargo features | the `ryo` composition passes all nine languages' `linked(..)` connections; a per-registry build is its own binary later |
   | the `profile` feature and `--profile` flag | the second binary `ryo-profile` (no feature) |
   Swappable parts it takes instead: the `Instruments` adapter (`InstrumentsOff` in `ryo`, `InstrumentsOnAdapter` or one tool in
   `ryo-profile`), the render, the global allocator (jemalloc, row 37).

   d) Measuring

   4. PROFILE (item 4 d)
      MAY IMPORT: lint, validate, language, corpus, cache, scheduler, store, programs, ryoql, plan, operators, screen, execute, project, relations, table, tree, measure, profile (the ryo-profile binary only), the nine languages; dev: idiomatic-sh-ryo-sdk, idiomatic-sh-ryo-measure with features ["fixtures"] (RecordingInstruments, CountingAllocator)
      TAKES INSTRUMENTS: none: it composes the adapter: `ryo`'s main passes `ryo_measure::InstrumentsOff::new()` (the product and gate images), a clone to every service's `new`; `ryo-profile`'s main passes `ryo_profile::outbound::instruments::factory::on()` or the one adapter `--tool <name>` names
      POINTS: none (no point of its own); its two commands are measured at the SDK's and the engine crates' points in the `*_metered` images and in `ryo-profile`, and out of process by crate
      NOT MEASURED AT A POINT: each place below is per cell, per row, per element or per token (or has no work of its own); measured out of process by crate
         one cell rendered: none: per-cell
      SWAPPABLE PARTS: the adapter the command line composes -> `ryo_measure::Instruments` (`InstrumentsOff` in `ryo`; `InstrumentsOnAdapter` or the `--tool` adapter in `ryo-profile`, whose lines are the only timing output); `--format` -> the private `Render`; the global allocator -> the binary picks it, jemalloc (perf row 37)
      OWNS: P4 (`ryo` start-up)
      BENCH: benches/performance.rs (divan, harness = false) through the crate's public entry, the `ryo` binary it builds (`env!("CARGO_BIN_EXE_ryo")`, `resources::run` composing `InstrumentsOff`), and its `fixtures` (`linked`, `store_directory`): `query run` over N and 4N files, `query validate` over N and 4N query texts, each printing ns-per-element, ns-per-element-4n, growth-percent
      LANDING GATE: none (no per-step point)
      DO NOT: time, count or trace anything outside the injected adapter; name ryo_profile outside the `ryo-profile` binary; add a profiling feature; build a real tool inside the crate; put a point inside a per-cell, per-row, per-element or per-token loop
      DONE WHEN: (INTEGRATOR: bead .26 runs these once benchmarks (.25) has joined; repeated in item 9)
         cargo bench -p idiomatic-sh-ryo --bench performance -- --sample-count 3   exits 0 and prints the three growth measures for each bench
         cargo metadata --format-version 1 --no-deps --manifest-path crates/ryo/crates/edges/idiomatic-sh-ryo/Cargo.toml | python3 -c 'import json,sys; p=[x for x in json.load(sys.stdin)["packages"] if x["name"]=="idiomatic-sh-ryo"][0]; print("profile" in p["features"], sorted(t["name"] for t in p["targets"] if "bin" in t["kind"]))'   prints False ['ryo', 'ryo-profile'] (no profiling feature; two binaries)
         cargo build -p idiomatic-sh-ryo --release --bins && nm --defined-only target/release/ryo | grep -cE 'ryo_profile|idiomatic_sh_ryo_profile|InstrumentsOnAdapter|InstrumentsClockAdapter|InstrumentsRunCountersAdapter|RecordingInstruments'   prints 0 (G5, G6), and the same over target/release/ryo-profile prints 1 or more
         benchmark-collector profile crate:ryo_cli --by-crate --observers all --out /tmp/ryo_cli-profile   exits 0 and writes /tmp/ryo_cli-profile/by-crate.json
         python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py static edges/cli && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py outputs /tmp/ryo_cli-profile --crate ryo_cli   prints nothing
         for p in fastapi dagster hono ripgrep; do PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price-root-split.py "$(git rev-parse --short=9 HEAD)" || echo "BREACH $p"; done   prints a CRATE ryo_cli line within +0.2% for each and no BREACH line

5. WRITE THE TESTS (tests.tsv, 154 rows)

   All rows: carried 88, restated 32, new 6, dropped 28 = 154. In this crate: 148 rows (carried 82, restated 32, new 6,
   dropped 28). Kept in place: 6 distribution rows (crates/ryo/distribution, decision 7). Run by default here: 148 less 28
   dropped less 6 smoke rows (main's 3 tests, `test = false`, decision 8) = 114.

   | What it proves | File | Tests |
   |---|---|---|
   | exit codes | src/outcome_test.rs (4, carried) | success_succeeds_with_exit_code_zero, failure_refuses_with_exit_code_one, error_refuses_with_exit_code_two, outcomes_succeed_with_distinct_exit_codes |
   | remedies | src/outcome/remedy_test.rs (6 restated, 2 dropped) | next_run_succeeds_as_the_command_to_run, next_fix_succeeds_as_the_instruction, next_report_succeeds_with_where_to_report, a_blank_query_refuses_with_the_text_flag, only_a_kind_refusal_is_told_to_correct_the_kind, a_refused_query_is_fixed_in_the_query_text (dropped: the relation and operator list remedies) |
   | output | output_test.rs (9), output/dry_run_test.rs (3), pager_test.rs (5), progress_test.rs (2), schemas_test.rs (3 carried + the row sink's 4 restated) | tests.tsv rows |
   | languages (one list) | src/languages_test.rs (2, restated) | the_walk_does_not_enter_the_directories_the_linked_languages_declare, the_linked_languages_declare_their_directories |
   | query run | resources/query/run/command_test.rs (5 restated, 4 new), run/schemas_test.rs (3) | succeeds, refuses, fails, the_rows_shape_keeps_every_row_and_counts_past_the_limit, the_executor_answers_as_the_old_engine_does (the 45 frozen answers byte for byte); new: query_run_names_no_sdk_type, query_run_composes_one_scheduler, an_unrunnable_query_is_worded_by_validate, query_run_crosses_lint_once (C7, F3: `answered` and `composition::build` over fakes) |
   | query validate | validate/command_test.rs (2), validate/schemas_test.rs (2) | succeeds, refuses; succeeds, refuses |
   | the command tree and line | tests/command_line.rs (7), tests/command_tree.rs (11), tests/readme.rs (1) | tests.tsv rows |
   | replay suite (correctness through the SDK, dev-dependency) | tests/replay/*.rs and tests/fixtures/replay/spans.rs (40 rows) | tests.tsv rows (coverage 7, damage 1, filesystem 3, finish 3, languages 2, linking 2, lowering 1, manifests_* 7, governing 1, manifests 2, sdk 2, snapshot 1, walked 6, spans 1) |
   | the two binaries (new) | tests/profile.rs (2) | ryo_profile_binary_prints_meter_rows, ryo_binary_links_no_profile_code |
   | smoke (run at release, decision 8) | tests/smoke.rs (6) | installs_and_runs, publishes_dry_run, links_its_languages (carried 3, restated 3) |
   | dropped (describe) | operator and relation command and schema tests (12) | not built |
   | dropped (no `--timings`) | timings_test.rs (8), timings/phases_test.rs (6) | not built: `ryo` has no `--timings`; `ryo-profile`'s adapter lines are the timing output |

   No allocation test: nothing here runs per file (sheet 9).

6. HOLD THE PERFORMANCE

   | Perf gain it carries (perf row, what it is) | Where it lives in this crate | What in the interface it depends on |
   |---|---|---|
   | 37, allocator swap (jemalloc -14 to -17%) | `#[global_allocator]` jemalloc statics in src/main.rs:22 and tests/replay/main.rs:34, path-only; the `cli-main` template requires them | the binaries |
   | 54, per-worker pool budget | one `Stores::new(ColumnPoolService::new(), kit.clone())` handed to the scan (a clone) and the cross-file use case; lint hands each job's active worker count | the `query run` composition |
   | 52 (room, not carried) | `query run` composes `kept_run::factory::off()`, so nothing waits on a teardown; one rayon pool per process | the composition |

   Mechanisms it must not change: M19 (the owner-thread session is lint's), M48 (the command line admits nothing), one
   language list (decision 21.4), the binary picks the allocator.

   How each perf criterion of the Success table is measured:
   | Criterion | Command and workload | Who |
   |---|---|---|
   | G1 crate and total | `PRICE_COMPARE_TAG=<tag> python3 $EVIDENCE/build/one-engine/scripts/price-line-run.py <rev> <images> cg fastapi dagster hono ripgrep root`, then the `PRICE_BY_CRATE=1` loop | Integrator |
   | G3 | `price-malloc-calls.py <tag> <project>` | Integrator |
   | G5, G6 | the `cargo build ... && nm` line and the `cargo metadata` line of item 9 | Integrator |
   | start-up cells | `gate-window.py gate<rev> b139=$R new=<images>@<rev>`, `gate-compare.py gate<rev>` (gate-outcome.md:71-78); the zero-file start-up is the median of 5 runs | Integrator (gate .27) |

6b. THE BENCHMARKS THAT PROVE IT

   | Benchmark | What it proves for this crate | Command | Pass | Who |
   |---|---|---|---|---|
   | crate bench `performance` (divan through the `ryo` binary) | `query run` and `query validate` flat from N to 4N; replaces the never-run `commands` bench | `cargo bench -p idiomatic-sh-ryo --bench performance -- --sample-count 3` | exits 0, three growth measures; Asymptote `performance/{crate}` lock holds | Integrator |
   | Asymptote ratchet `performance query/validate cpu-ms best 0.022` | `query validate` end to end (crates/ryo/.asymptote/operations/bf77391c...lock:7) | Asymptote over the `performance` bench | no worse than best | Integrator |
   | the 45 frozen `query run` answers | findings byte-identical to build 139 | `cargo test -p idiomatic-sh-ryo --lib the_executor_answers_as_the_old_engine_does` | passes | Integrator |
   | start-up (startup-nine inside window-nine) | the P4 cells | `for r in 1 2 3; do bash $EVIDENCE/build/codex/lane.sh window bash $EVIDENCE/build/tm-int/scripts/window-nine.sh gate<rev>r$r "b139=$REFERENCE_IMAGES@2a207464c,new=<images>@<rev>"; done` | every start-up cell at build 139 or better beyond NF | Integrator (gate .27) |
   | price line by crate | G1 for `ryo_cli` | the `PRICE_BY_CRATE=1` loop | CRATE ryo_cli within +0.2%, no BREACH | Integrator |
   | linter parity benches | n/a: no linter bench calls this crate (sheet 8) | n/a | n/a | n/a |
   | allocation tests | n/a: nothing per file | n/a | n/a | n/a |

7. TASTEMAKER ENTRIES

   - `crate-cli` (idiomatic.arch/crate, package idiomatic-sh-ryo, library ryo_cli, binary ryo, distribution shipped).
   - `idiomatic.arch/cli@0.14.0` on `crates/edges/idiomatic-sh-ryo` (probe "`query run` of a comment query over one `smoke.rs`", languages "linked"; its templates write `ProgressLine`, `ExitStatus`, `DryRun`, `RemedyText` and the `pub(crate)` items, and no `cli-timings` template; locked by Ryo's tastemaker.lock alone; decision 21.9).
   - `internal-package-allowlist` on `crates/edges/idiomatic-sh-ryo/Cargo.toml`: the Ryo crates of "Before you start", the nine languages, `idiomatic-sh-ryo-profile`; never the SDK.
   - The build-script template on `build.rs`.
   - `edges-apart` and `distribution-wiring` re-pointed to the new folder; the `command` spec on the commands.
   - `instruments-composed-at-edge` holds it: only the `ryo-profile` binary names `ryo_profile`.
   - `no-local-timing` holds it (`crates/edges/idiomatic-sh-ryo/src/**/*.rs`, both binaries): no clock read, no `tracing` span of its own.

8. CHECKLIST: verify every line before you say done

   | # | Check | This crate's pass condition and how to verify it | Who |
   |---|---|---|---|
   | A1 | sections in order | api.txt:48 USE CASES, :53 PORTS, :56 FACTORIES, NO LONGER PUBLIC after | Builder |
   | A2 | use cases are the edge's entries | `resources`, `command`, `run`, not traits | Builder |
   | A3 | ports declared by their user | n/a: no port | n/a |
   | A4 | implementer needs public | the two `fixtures` test-support functions the replay suite calls; stub compile | Builder |
   | A5 | everything else private | the 156 lines `pub(crate)` or dropped | Builder |
   | A6 | factories only from edges | the edge; no adapter of its own | Builder |
   | A7 | built API equals api.txt | `listing-diff.py ryo_cli` with `--features fixtures` (item 9) | Builder |
   | B1 | no public Option | `check-plain.py` prints nothing for edges/cli (`ProgressLine { Drawn, Silent }`) | Builder |
   | B2 | no bare primitives | same (`RootPath`, `WorkerCount`, `ExitStatus`, `RemedyText`) | Builder |
   | B3 | one definition per concept | `check-types.py`; `RowLimit::DEFAULT` read from lint | Builder |
   | B4 | variants and fields listed | stub compile | Builder |
   | B5 | no layout word | api.txt:49-61 | Builder |
   | C1 | deps injected once | `WorkersToStartUseCaseImpl::new(edge.machine)`, one scheduler, one `Stores` | Builder |
   | C2 | no store in a method | `check-di.py` prints nothing | Builder |
   | C3 | methods take what they act on | `run(arguments, edge)` | Builder |
   | C4 | generic injected types | the marker types `Cli*` | Builder |
   | C5 | `dyn` once per call | `Box<dyn Write + Send>` per answer, `Arc<dyn ..Port>` per run, `&dyn Render` per command | Builder |
   | C6 | only edges name concrete implementations | the edge | Builder |
   | C7 | a test through fakes | the 4 new `query run` tests drive `answered` and `composition::build` with fakes | Builder |
   | D1 | spec matches namespace | `cli` 0.14.0, no nu-hex (tm-entries.md:192-193) | Integrator |
   | D2 | concept + primitive paths | `check-files.py` prints nothing for edges/cli | Builder |
   | D3 | one trait per concept | n/a: the edge has no concept trait | n/a |
   | D4 | no catch-all names | sheet 5t Files | Builder |
   | D5 | imports per directions | `check-graph.py`; Cargo.toml as item 1 | Builder |
   | E1 | no open violation | tm-violations.md:200, :219-220 carried by tm-entries.md section 4 | Integrator |
   | E2 | entries exist | tm-entries.md:192-196 (allowlist with tree and measure) | Integrator |
   | E3 | old-path rules re-pointed | the 7 shared rows that hard-code `cli/` (tm-entries.md section 4) | Integrator |
   | E4 | new rules drafted | `idiomatic.arch/cli` 0.14.0 (tm-entries.md:261, :623) | Integrator |
   | F1 | live gains name an item | rows 37, 54 (item 6) | Builder |
   | F2 | hot data in the store | prints lint's decoded `RunReport` | Builder |
   | F3 | allocation and crossing tests | `query_run_crosses_lint_once`; nothing per file | Builder |
   | F4 | perf section complete | the Success table | Builder |
   | G1 | benchmarks still build | the `commands` bench is gone, replaced; no linter bench calls this crate | Integrator |
   | G2 | stderr keys and events | the progress line unchanged; no `--timings` output (removed, F10) | Integrator |
   | H1 | owns one thing | "one command line turned into one call, its answer printed" | Builder |
   | H2 | levers change in one crate | allocator in main.rs; teardown in each composition.rs | Builder |
   | I1 | no open choice; commands | `check-workorders.py` prints nothing for edges/cli | Builder |
   | I2 | moves cover the concept | `coverage.py` 0 failures | Builder |
   | I3 | tests carried or explained | `tests-coverage.py` prints nothing; item 5 | Builder |
   | I4 | commands run as written | item 9 | Builder |
   | I5 | contracts compile together | stub workspace 0/0 | Builder |
   | J1 | quotes match | `check-quotes.py` 0 failures | Builder |
   | J2 | ledger complete | `check-ledger.py` 0 failures | Builder |
   | J3 | summary matches listing | summary.md: `Stores::new(..kit..)`, two binaries, `InstrumentsOff` in `ryo` | Builder |
   | K1 | dataflow nodes | dataflow.dot:13-18 (entries `command`, `run`; factories `linked`, `store_directory`) | Builder |
   | K2 | `dataflow.py` passes | 0 failures | Builder |
   | K3 | probe type-checks | stub compile including the probe | Builder |
   | L1 | no language concept | `leaks.py` 0 (the nine languages only in `languages.rs`, `no-language-names`' exception) | Builder |
   | L2 | no rule concept | `leaks.py` 0 | Builder |
   | L3 | relations declared by languages | `leaks.py` 0 | Builder |
   | L4 | no benchmark pack read | scenarios.rs and the replay rule left behind to benchmarks | Builder |
   | M1 | semantic relations fit | lint's `LintPorts` changes, filled here, not the cli's contract | Builder |
   | M2 | no parser assumption | as M1 | Builder |
   | M3 | repository-wide answers | as M1 | Builder |
   | M4 | earlier phase fits | as M1 | Builder |
   | M5 | nothing semantic dropped | as M1 | Builder |
   | N1 | wall P1 | crate profile `P1-wall` | Integrator |
   | N2 | CPU P2 | crate profile `P2-cpu` | Integrator |
   | N3 | phase clocks | n/a: P3 `n` for cli (profiling.md:231) | n/a |
   | N4 | start-up P4 | the start-up cells of the Success table; `HARNESS_STARTUP` keeps its three keys | Integrator |
   | N5 | warm and one edit | n/a: P5 `n` for cli (profiling.md:233) | n/a |
   | N6 | CPU samples | `ryo_cli` in `P6-samples` | Integrator |
   | N7 | off-CPU | n/a: no point (settlement 6) | n/a |
   | N8 | call time | n/a: no point | n/a |
   | N9 | latency | n/a: no point | n/a |
   | N10 | thread utilisation | n/a: P11 `n` (profiling.md:238) | n/a |
   | N11 | start-up by crate | `ryo_cli` in `P12-startup-ir` | Integrator |
   | N12 | instructions | the `PRICE_BY_CRATE=1` loop | Integrator |
   | N13 | inclusive | `ryo_cli` in `P14-inclusive` | Integrator |
   | N14 | cache misses | `P15-cache-misses` | Integrator |
   | N15 | branch misses | `P16-branch-misses` | Integrator |
   | N16 | hardware | cycles and IPC, or `unsupported` | Integrator |
   | N17 | peak RSS | `P18-peak-rss` | Integrator |
   | N18 | peak heap | `P19-peak-heap` | Integrator |
   | N19 | heap at peak | `P20-heap-at-peak` | Integrator |
   | N20 | allocator calls | `P21-alloc-calls`; G3 | Integrator |
   | N21 | allocated bytes | `P22-alloc-bytes` | Integrator |
   | N22 | allocations independent of N | n/a: cli `n` (profiling.md:273) | n/a |
   | N23 | cell crossings | n/a: P24 `n` (profiling.md:251) | n/a |
   | N24 | retained bytes | n/a: execute only | n/a |
   | N25 | page faults | crate profile | Integrator |
   | N26 | context switches | crate profile | Integrator |
   | N27 | migrations | crate profile | Integrator |
   | N28 | syscalls | `P29-syscalls` | Integrator |
   | N29 | file bytes | `P30-io-bytes` | Integrator |
   | N30 | kept-store size | n/a: cache only | n/a |
   | N31 | session counters | n/a: P32 `n` for cli (profiling.md:259) | n/a |
   | N32 | node counters | n/a: P33 `n` for cli (profiling.md:260) | n/a |
   | N33 | rows in and out | n/a: no point | n/a |
   | N34 | outcomes | n/a: no point; the exit `Outcome` is printed as build 139 prints it | n/a |
   | N35 | growth | bench at N and 4N, three measures | Integrator |
   | N36 | micro-bench | `performance` bench through the `ryo` binary and `fixtures` | Builder |
   | N37 | rule compile times | n/a (profiling.md:265) | n/a |
   | N38 | binary size | `ryo_cli` in `P39-binary-bytes` | Integrator |
   | N39 | compile time | `P40-compile-s` | Integrator |
   | N40 | tool: clock | n/a: no point | n/a |
   | N41 | tool: allocations | n/a: no point | n/a |
   | N42 | tool: counts | n/a: POINTS none, so no `<crate>_enters_every_point` | n/a |
   | N43 | tool: trace | n/a: no point | n/a |
   | N44 | tool: instructions | n/a: no point | n/a |
   | N45 | tool: samples | n/a: no point | n/a |
   | N46 | tool: heap | n/a: no point | n/a |
   | N47 | tool: hardware | n/a: no point | n/a |
   | N48 | tool: run counters | `ryo` passes `InstrumentsOff` (RunCounters Off); `ryo-profile` composes the real adapters | Integrator |
   | N49 | the kit in every service | an edge composes it; `run<I: Instruments>` generic | Builder |
   | N50 | typed points | n/a: no point, so no `CliPoint` | n/a |
   | N51 | no point per element | one cell rendered: per cell | Builder |
   | N52 | swappable parts injected | SWAPPABLE PARTS of item 4 d | Builder |
   | N53 | only edges pick tools | `ryo_profile` only in `src/bin/ryo_profile/entry.rs`; `profiling.py static edges/cli` prints nothing | Builder |
   | N54 | zero cost off | `ryo` passes `InstrumentsOff`; G4, G5, G6 | Integrator |
   | N55 | per-step landing-gate line | n/a: no per-step point | n/a |
   | N56 | PROFILE item complete | item 4 d; `profiling.py static edges/cli` prints nothing | Builder |
   | N57 | IMPORTS name measure | sheet IMPORTS and MAY IMPORT name `measure` | Builder |
   | N58 | no withdrawn design | `profiling.py static` prints nothing | Builder |
   | N59 | crate in every measure | `profiling.py outputs /tmp/ryo_cli-profile --crate ryo_cli` prints no MISSING line | Integrator |

   115 lines: 88 applicable, 27 n/a (A3, D3, N3, N5, N7, N8, N9, N10, N22, N23, N24, N30, N31, N32, N33, N34, N37, N40-N47,
   N50, N55).

9. DONE WHEN:
   BUILDER (in your worktree, against the generated stubs; these and only these finish the bead):
      RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo --all-targets --all-features --offline   exits 0 with no warning
      cargo public-api -p idiomatic-sh-ryo --features fixtures -sss > /tmp/ryo_cli.api && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_cli /tmp/ryo_cli.api   prints nothing and exits 0
      cargo clippy -p idiomatic-sh-ryo --all-targets --all-features --offline -- -D warnings   exits 0 with no warning
      cargo test -p idiomatic-sh-ryo --all-features --lib --bins --tests --no-fail-fast   every test that reaches no stub body passes, none ignored; each failing test panics at a stub's `todo!()` and build-notes.md lists it as STUB-GAP
      cargo test -p idiomatic-sh-ryo --test smoke --no-run   exits 0 (main's 3 smoke tests build; they run at release, decision 8)
      git grep -nE 'ryo_sdk|ryo_core|ryo_values|linked_sdk|linked_connections|RowSinkPort|static QUIET|phase-diagnostic|feature = "profile"|mod timings|std::time::Instant|SystemTime|cpu_time|tracing_chrome|info_span|tracing::span' -- crates/ryo/crates/edges/idiomatic-sh-ryo/src   prints nothing
      git grep -n 'ryo_profile' -- crates/ryo/crates/edges/idiomatic-sh-ryo/src ':!crates/ryo/crates/edges/idiomatic-sh-ryo/src/bin/ryo_profile'   prints nothing
      git diff --no-index --exit-code <(git show 2a207464c:crates/ryo/cli/src/resources/query/run/command_test/frozen/index.txt) crates/ryo/crates/edges/idiomatic-sh-ryo/src/resources/query/run/command_test/frozen/index.txt   exits 0
      python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py static edges/cli   prints nothing
   INTEGRATOR (bead .26 runs these when the crate joins; not yours):
      cargo test -p idiomatic-sh-ryo --all-features --lib --bins --tests --no-fail-fast   exits 0; its `test result:` lines sum to 114 passed, 0 failed, 0 ignored, each default row of tests.tsv among the names (`ryo_profile_binary_prints_meter_rows` and `ryo_binary_links_no_profile_code` included)
      cargo tree -p idiomatic-sh-ryo -e normal --depth 1 --prefix none | grep -c idiomatic-sh-ryo-sdk   prints 0
      (cd crates/ryo && ../../target/release/tm check)   exits 0 with no finding under crates/ryo/crates/edges/idiomatic-sh-ryo (edges-apart, cli, command, allowlist)
      cargo bench -p idiomatic-sh-ryo --bench performance -- --sample-count 3   exits 0 and prints the three growth measures for each bench
      cargo metadata --format-version 1 --no-deps --manifest-path crates/ryo/crates/edges/idiomatic-sh-ryo/Cargo.toml | python3 -c 'import json,sys; p=[x for x in json.load(sys.stdin)["packages"] if x["name"]=="idiomatic-sh-ryo"][0]; print("profile" in p["features"], sorted(t["name"] for t in p["targets"] if "bin" in t["kind"]))'   prints False ['ryo', 'ryo-profile']
      cargo build -p idiomatic-sh-ryo --release --bins && nm --defined-only target/release/ryo | grep -cE 'ryo_profile|idiomatic_sh_ryo_profile|InstrumentsOnAdapter|InstrumentsClockAdapter|InstrumentsRunCountersAdapter|RecordingInstruments|Crossings|CountingStore|CountingAllocator'   prints 0 (G4, G5, G6), and the profile half of the pattern over target/release/ryo-profile prints 1 or more
      benchmark-collector profile crate:ryo_cli --by-crate --observers all --out /tmp/ryo_cli-profile   exits 0 and writes /tmp/ryo_cli-profile/by-crate.json
      python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py outputs /tmp/ryo_cli-profile --crate ryo_cli   prints nothing
      for p in fastapi dagster hono ripgrep; do PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price-root-split.py "$(git rev-parse --short=9 HEAD)" || echo "BREACH $p"; done   prints a CRATE ryo_cli line within +0.2% for each and no BREACH line
      for p in fastapi dagster hono ripgrep; do python3 $EVIDENCE/build/one-engine/scripts/price-malloc-calls.py "$(git rev-parse --short=9 HEAD)" $p || echo "BREACH $p"; done   prints MALLOC lines within +0.5% and no BREACH line

10. DO NOT
   - Depend on the SDK outside `[dev-dependencies]`.
   - Shape `query run`'s table here (lint's `rows` answers it); keep a second language list.
   - Make an item public beyond api.txt; build `operator` or `relation`.
   - Restore the never-run `commands` bench (benches/performance/**); item 1's `performance` bench replaces it.
   - Add a cargo feature other than `fixtures` (no `profile`, no `phase-diagnostic`, no language features), an environment read, a `static` switch or a cfg switch.
   - Name `ryo_profile` outside `src/bin/ryo_profile/entry.rs`.
   - Add `--timings` or any timing view, read a clock or open a `tracing` span in the crate: timing a run is `ryo-profile`'s adapter.
   - Write the workspace `Cargo.toml`, `Cargo.lock`, `release-plz.toml`, `tastemaker.toml` or `tastemaker.lock` (beads .26 and .1).
   - Remove a contract; skip, ignore or record as known a failing test.
   - Edit any other crate, Tastemaker code, CI or a contracts page (fixes go in build-notes.md); `rm` with a glob; touch `main`.

Decisions in force (DECISIONS.md, accepted 29 Nov): 21.1 the command line composes `query run` itself, as the released
version did; 21.3 keep the surface the cli spec writes, as api.txt lists it, no new `idiomatic.arch/cli` version beyond
0.14.0; 21.4 one language list; 21.6 `LintError` stays `#[non_exhaustive]`, one catch-all arm in remedy.rs; 21.9 the
`idiomatic.arch/cli` 0.14.0 spec (pick 10); sheet decisions 2 (lint's `rows` answers the table), 5 (the replay suite stays
here), 7 (distribution tests stay in place), 8 (smoke tests run at release) settled.
