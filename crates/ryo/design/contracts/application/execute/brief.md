# Build execute

BEAD: ryo-fmx3.1.13.23.5.13            WORKTREE: /workspaces/ryo-build/execute
BRANCH: claude/ryo-tree-execute            PR BASE: claude/ryo-tree-screen
CRATE: crates/ryo/crates/application/idiomatic-sh-ryo-execute  (library ryo_execute)

C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts (the evidence repository). S =
/workspaces/ryo-poc-evidence/next/build/one-engine/scripts (instruction pricing, BUILD.md "Paths").

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.5.13 | this build (the BEAD line above) | open |
| ryo-fmx3.1.13.23.4.171.14 | the spec this build follows (spec.md section 0) | open |
| none yet | a follow-up found while building (one per item in build-notes.md) | - |

## 1. Inputs

| File | What it gives you |
|---|---|
| C/application/execute/spec.md | what the crate is: contract, requirements, behaviour, decisions |
| C/application/execute/api.txt | the exact public interface (public lines grouped by use case, port and factory) |
| C/application/execute/moves.tsv | every file or range to move, from where, and how it changes (126 rows) |
| C/application/execute/tests.tsv | every test that must pass (202 rows: 189 in the crate, 13 in its checks crate) |
| C/application/execute/sheet.md | the evidence: sections 5b-5e (the calls, what `open` and `scan` take and hand up, the ports and failures), 5j (injection), 5r (no method hands out the store), 5t (files), 6n (hot data stays in the store), 7 (perf gains), 9 (checks), and the reconcile, row 13 seam and profiling sections at the end |
| C/BUILD.md | the shared rules, the stubs (section 3 step 3), the lint settings, the PR stack |
| C/upgrades.md | The speed upgrades this crate carries are in `upgrades.md` sections 2 and 4; they are part of this build, not later. |
| C/mechanisms.md | M1, M8, M12, M14, M15 and M16 govern the move; injected observations supersede M18 |

What the crate does: execute owns one file's scan: a request's prepared programs run over one source file, and that
file's answers handed up once. It takes the file and the rules enabled for it, runs the rules that could match, and
returns the file's findings and what it carries to the cross-file phase. Build 139 did this mostly in `visit` in the
executor (check_session.rs, 790 lines, 17 parameters); execute keeps only "run one file" and every other part goes to
   the
crate that owns it. inbound/lint calls it: `share` once per call, `open` once per worker, `scan` once per file version,
`close` once per worker. Everything long-lived comes in once through `ScanUseCaseImpl::new`: the screening pass, the
operators' run, the store factory, programs' binder, screen's preparer, tree's locate, relation terms and the `I:
Instruments` adapter.

Your dependencies are the generated stubs (BUILD.md section 3 step 3):

1. `git -C /workspaces/idiomatic-public-benchmark show 2a207464c:crates/ryo/Cargo.lock > <scratch>/Cargo.lock`
2. `STUB_LOCK=<scratch>/Cargo.lock python3 "$C"/checks/stub-workspace.py C <out>`
3. Use ordinary dependencies and private local mocks for execute’s tests.

Ryo crates you import (11): idiomatic-sh-ryo-table, -tree, -symbols, -relations, -operators, -plan, -programs, -screen,
-language, -corpus, -measure. Outside crates: rustc-hash =2.1.3 (build 139's workspace version). Dev: divan (bench) and
dhat (allocation tests).

## 2. Success criteria

| ID | Criterion | Pass | Command | Who |
|---|---|---|---|---|
| S1 | compiles clean | 0 errors, 0 warnings; clippy clean; release build | B1, B5, B6 | Builder (in the worktree, against the stubs) |
| S2 | interface | the built listing equals api.txt (204 public lines) | B2 | Builder |
| S3 | tests | every test that reaches no stub passes, none ignored; each stub failure listed as STUB-GAP in build-notes.md; no MISSING line; the full run passes | B3, B4; I2, I3 | Builder; Integrator (bead .26) for the full run |
| S4 | checklist | every line of section 4 PASS, or n/a with its reason | section 4 | Builder and Integrator per row |
| S5 | findings identical to build 139 | identical findings on all twelve workloads | `short-check.sh` | Integrator, gate (after the layer joins) |
| S6 | instructions in this crate (G1) | At >=1% reference Ir share, Callgrind exclusive Ir of `ryo_execute::` no more than +0.2% against build 139 on fastapi, dagster, hono, ripgrep, root (gate-nocopy.md G1) | I5, after gate-nocopy.md G1 step 1 traced HEAD | Integrator |
| S7 | program total instructions (G1) | total Ir no more than +0.2% on the same five (gate-nocopy.md G1) | the same traces | Integrator, gate |
| S8 | allocator calls (G3) | no workload above build 139's count +0.5% (gate-nocopy.md G3) | `price-malloc-calls.py` over the same traces (gate-nocopy.md G3) | Integrator, gate |
| S9 | peak memory (G2) | heap high water of the nine benches of `window-nine.sh` at build 139 or better beyond each bench's noise floor, median of three passes (gate-nocopy.md G2) | `window-nine.sh`, quiet window | gate |
| S10 | test-only symbols (G4) | 0 symbols matching `Crossings`, `CountingStore`, `dhat` in tm, vec, vec_ts, vec_rust (gate-nocopy.md G4) | `nm --defined-only "$image_dir"/{tm,vec,vec_ts,vec_rust} \| grep -cE 'Crossings\|CountingStore\|dhat'` prints 0 (gate-nocopy.md G4) | Integrator, gate |
| S11 | dagster total CPU, one worker | Beat the fresh same-window single-worker CPU floor on dagster (§2.4). | window-nine | gate |
| S12 | fastapi total CPU, one worker | Beat the fresh same-window single-worker CPU floor on fastapi (§2.4). | window-nine | gate |
| S13 | ten-worker wall | Apply S20 to wall10 on each of the eight workloads. | window-nine | gate |
| S14 | start-up (row 6, held) | Beat the individual fresh Python startup floors (§2.4). | startup-nine | gate |
| S15 | dagster peak, one worker (rows 7, 18 held) | fresh matched reference median times (1 + cell NF); orientation: b139 419.3 MiB, NF 0.00% (gate-outcome.md §8.4, corresponding workload and cell) | heap observer high water | gate |
| S16 | row 18 bar (spec decision 5) | peak no more than 1,510.0 MiB; retained answer bytes at the end of the run (P25) no more than 58,324,039 | I9 | Integrator (after benchmarks, bead .25, joined) |
| S17 | per-step landing gate | `execute.scan` and its `execute.scan.*` points, the `execute.rule.*` points, `execute.carry.gather`, and the injected `ScreeningPass::pass` seam: each +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff | the G1 traces with `InstrumentsOff` | Integrator |
| S18 | expected improvement: no column copies | 119,471 `owned_column_into` calls and 2,007,200 copied cells on dagster go; not timed (gate-outcome.md:608) | G1 on dagster and G3 | Integrator, gate |
| D2 | named relations after screening | Compare dagster/noqa_ranges_cpu at its fresh floor, identical suppression rows; sum disjoint once-per-file, per-rule and clean RUF100 work. Match manifest, receipts, unknowns and refusals for idiomatic-arch-digest-not-stamp-alone and idiomatic-arch-no-env-reads | gate-outcome.md, named-relation cells | gate |
| S19 | one lowering per load | fastapi lowering/admission 544,088,380 Ir; target zero SharedSteps::append from 282,041, record split remainder; expansion::lets 594,731 to 272,001; Python start-up and single-worker CPU beyond the noise floor | upgrades.md §2.4 | gate |
| S20 | frozen set | fastapi: 412 requirement bindings at one and six shards, prep 0.351 CPU-s at ten; requirement programs equal at one and ten workers on all eight corpora. Absolute six-versus-one median Ir difference divided by the one-shard median must fit the matched one-shard self-pair floor. Measure wall10, cpu10 and heap10 separately on all eight. Beat each fresh floor on fastapi, Django, pandas and dagster; hold hono, vite, clap and ripgrep at their individual floors. Python ten-worker walls: fastapi 0.276 s, Django 0.842 s, pandas 1.090 s, dagster 1.668 s. Preserve the 7.3% Tastemaker gain. | upgrades.md §4.4 | gate |
| S21 | bar-cell rule | no cell worse than build 139 beyond that cell's measured noise floor; build 139 re-measured in the same window, medians of three passes, fresh matched self-pair floors; an expected improvement that does not show is OWED (gate-outcome.md "The rule") | every cell | gate |
| S22 | counters and events kept (checklist G2, N31, N32) | the `ryo::node_counters` event keeps its target and its fields `runs`, `nodes` (lint sums `step_runs`, `nodes_made`: the nodes made for the first time in the worker during each file); `distinct_pairs` is build 139's `exact_inputs[0]`; `productive` and `empty` count screen-answered rules too; the `CHECK_SESSION live` keys keep their names and meaning (item 7) | lint's output | Integrator (after lint joins) |

## 3. Steps

1. CREATE THE CRATE
   Cargo.toml: [package] name = "idiomatic-sh-ryo-execute"; [lib] name = "ryo_execute"; [lints] workspace = true (the
   executor's own narrower lint table is not carried) [dependencies] exactly: idiomatic-sh-ryo-table,
   idiomatic-sh-ryo-tree, idiomatic-sh-ryo-symbols, idiomatic-sh-ryo-relations, idiomatic-sh-ryo-operators,
   idiomatic-sh-ryo-plan, idiomatic-sh-ryo-programs, idiomatic-sh-ryo-screen, idiomatic-sh-ryo-language,
   idiomatic-sh-ryo-corpus, idiomatic-sh-ryo-measure, rustc-hash (`plan` for the cut's `Crossing`; `StepCount` is
   operators'; `tree` only for the reused `FileTree` and `Locate`, the one locate code) [dev-dependencies]
   dhat = "=0.3.3" for allocation counts and divan for benchmarks, and the checks crates
   `idiomatic-sh-ryo-operators-test` and `idiomatic-sh-ryo-screen-test` (dev-dependencies only; not in IMPORTS).
   All Ryo dependencies use their normal APIs.
   Build the checks crate `crates/ryo/crates/application/idiomatic-sh-ryo-execute-test` (package
   `idiomatic-sh-ryo-execute-test`, library `ryo_execute_test`, `publish = false`, one dependency,
   `idiomatic-sh-ryo-execute`; `src/lib.rs`): one `pub fn` per check of spec 5.5 and the macros
   `project_tables_cases!`, `cross_file_sink_cases!` and `host_tables_cases!`, each taking `<make>` and expanding to one
   `#[test]` per check of its trait; the promises table of spec 5.5 is the list. It has no fake, mock or helper.
   Project and lint depend on it as a dev-dependency only. In `file_inputs/value_test.rs` call `plan_inputs_cases!` and
   `ryo_screen_test::screen_file_cases!`; in `scanning/service_test.rs` call `resources_cases!` (spec 5.5).
   [[bench]] name = "performance", harness = false
   Nothing else: no store, project, scheduler, cache, ryoql, cpu-time, rayon, serde, core, execution_domain, matching,
   query_language, values, bumpalo, postcard. The tree (sheet 5t; every file named by its primitive):

   ```text
   idiomatic-sh-ryo-execute/
   ├── Cargo.toml                      # the manifest above
   ├── LICENSE                         # the licence, as is
   ├── benches/                        # benchmarks only; never built into the product
   │   └── performance.rs              # share, open, scan and the screening pass at N and 4N (item 6 BENCH)
   ├── tests/                          # integration tests with private mocks
   │   ├── support/mocks.rs             # local port, reader, writer and instrument doubles
   │   ├── allocations.rs              # scan allocates nothing per cell (dhat::Alloc as global allocator)
   │   ├── worker.rs                   # independent scan implementation owns the worker
   │   ├── crossings.rs                # crossings equal the cells read
   │   ├── ../src/domain/scanning/file_inputs/value_test.rs              # screen's ScreenFile contract run against FileInputs
   │   └── points.rs                   # every point entered and left
   └── src/                            # the crate's code, laid out by concept
       ├── lib.rs                      # pub mod inbound; pub mod domain; flat pub use of api.txt's types and errors
       ├── inbound.rs                  # pub mod use_cases;
       ├── inbound/                    # the use case this crate offers
       │   ├── use_cases.rs            # pub mod scan;
       │   └── use_cases/                # one folder per use case
       │       ├── scan.rs             # mod lines only
       │       └── scan/               # the one use case: scan one file
       │           ├── interface.rs    # ScanUseCase, ScanWorkers, WorkerState
       │           ├── use_case.rs     # ScanUseCaseImpl<E>, ScanEnv (form B, beside the struct)
       │           ├── use_case_test.rs # plus use_case_test/<group>.rs and use_case_test/<group>/test.rs per group of item 5
       │           ├── types.rs        # ProjectTables, CrossFileSink, HostTables, ScanInputs, ScanTarget, ScanLanguage, EnabledRule(s),
       │           │                   # FileLanguage, ProjectNotes, ManifestRole, RequestPlace, ScanFile, SyntaxGate,
       │           │                   # RowKeeping, CarriedBlock, CarriedInput, CutFrontier, FileLend, ScanCounters,
       │           │                   # RuleCount, OpenCounters, WholeFileOpeners, WholeFileWorker, WorkerFile
       │           ├── errors.rs       # ScanError
       │           ├── acceptance.feature # the eleven scenarios tests.tsv names
       │           └── acceptance.rs   # their runner over ScanUseCaseImpl::<TestEnv>
       ├── domain.rs                   # pub mod scanning; and the five private concepts
       └── domain/                     # the concepts the use case composes
           ├── scanning.rs             # mod lines only
           ├── scanning/               # the per-file scan's own concept
           │   ├── interface.rs        # Scanning { reads, answer, publish } (crate-private)
           │   ├── service.rs          # ScanningService; the PlanInputs, Resources, ScreenFile impls for FileInputs
           │   ├── service_test.rs     # its tests
           │   ├── types.rs            # RuleAnswer, RuleOutcome, PartialRead, PartialCause, ProviderFault, BindingRefusal,
           │   │                       # ExecutePoint
           │   ├── constants.rs        # the OutcomeName constants (the unknown texts are lint's)
           │   ├── errors.rs           # FileRefusal
           │   ├── scan_scratch.rs     # mod lines
           │   ├── scan_scratch/       # ScanScratch: value.rs, value_test.rs
           │   ├── file_answers.rs     # mod lines
           │   ├── file_answers/       # FileAnswers: value.rs, value_test.rs
           │   ├── answer_words.rs     # mod lines
           │   ├── answer_words/       # AnswerWords (Words, Layout, typed): value.rs
           │   ├── file_inputs.rs      # mod lines
           │   ├── file_inputs/        # FileInputs (crate-private): value.rs, value_test.rs
           │   ├── file_columns.rs     # mod lines
           │   └── file_columns/       # the file's columns (crate-private): value.rs
           ├── screening_pass.rs       # mod lines
           ├── screening_pass/         # the public port ScreeningPass: interface.rs, service.rs, service_test.rs
           ├── carrying.rs             # mod lines
           ├── carrying/               # what crosses files: interface.rs, service.rs, service_test.rs
           ├── crossing_origins.rs     # mod lines
           ├── crossing_origins/       # the per-file half of the carry: interface.rs, service.rs, service_test.rs
           ├── completeness.rs         # mod lines
           ├── completeness/           # partial reads that matter: interface.rs, service.rs, service_test.rs,
           │                           # relation_read.rs, relation_read/{value.rs, value_test.rs}
           ├── file_relations.rs       # mod lines
           └── file_relations/         # shared and restricted frames: interface.rs, service.rs, service_test.rs
   ```

   Each private concept: `<concept>.rs` (mod lines), `interface.rs` (one `pub(crate)` trait named for the directory),
   `service.rs` (its `<Dir>Service`, the build 139 code moved as it is). `ScreeningPass` alone is `pub` (a PORT).

2. MOVE THE CODE (moves.tsv, 126 rows)
   Counts by kind: 72 rewritten + 28 left-behind + 12 path-only + 8 restored-133 + 6 signature = 126. Revisions: X =
   2a207464c:crates/ryo/crates/executor/src (build 139), E = f0219b3b3:crates/ryo/crates/engine/src (133), V =
   2a207464c:crates/ryo/crates/values/src, D = 2a207464c:crates/ryo/crates/execution_domain/src. Destinations are
   under src/ unless shown. "new" rows (source `-`) are files this crate creates.

   | Destination | Source -> kind | What changes |
   |---|---|---|
   | Cargo.toml, LICENSE | X/../Cargo.toml rewritten; X/../LICENSE path-only | the manifest of item 1; the licence as is |
   | lib.rs, inbound.rs, inbound/use_cases.rs, inbound/use_cases/scan.rs | X/lib.rs:1-26 rewritten; three new | module files only; no use case re-exported at the root |
   | inbound/use_cases/scan/interface.rs | E/inbound/use_cases/scan/interface.rs:1-39 restored-133; X/check_session.rs:864-882 signature | name `ScanUseCase` and `Send + Sync` kept; `visit`'s 17 parameters become `scan(file, scratch, findings, cross_file)` per file, `ScanWorkers::{share, open}` per call and per worker |
   | inbound/use_cases/scan/use_case.rs | check_session.rs and upgrades.md §§2, 4 | Before spread, share binds the admitted WorkerRules and prepares screens once per compatible load and target. Open seeds from the group's frozen dictionary, clones the locator and fills only referenced host tables. |
   | inbound/use_cases/scan/errors.rs | E/.../scan/errors.rs:1-45 restored-133; X/check_session.rs:1637-1645 rewritten | `ScanError::{NotDelivered, Walk(WalkError), ProjectTables(FileRefusal)}`, no `String` |
   | inbound/use_cases/scan/types.rs | X/check_session.rs:146-176 rewritten; E/domain/findings/types.rs:172-183 restored-133; X/check_session/project.rs:159-182 signature; X/check_session.rs:1526, 1563 signature; one new | `Clock` (26 fields) becomes `ScanCounters` (six `RuleCount`s, `step_runs`, `nodes_made`, `distinct_pairs`, `literal_positions`, `visit_projects`); the slice shape becomes `ProjectTables::file_tables`; `world.insert_empty` becomes `CrossFileSink::frontier(.., CutFrontier::Empty)`; `shared.contribute` becomes `CrossFileSink::rows(file, CarriedBlock, packed)` per distinct block, packed here first (`Tables::pack`, M3), then `frontier(.., CutFrontier::Rows)` per cut rule (decision 15); the rest of the types are new on api.txt |
   | tests/support/mocks.rs | new | Private local project, sink and host collaborators for scan tests. |
   | inbound/use_cases/scan/acceptance.feature, acceptance.rs, use_case_test.rs | E/.../scan/ three files restored-133 | the eleven scenarios tests.tsv names; the runner over `ScanUseCaseImpl::<TestEnv>`; `growth` and `runs` restated |
   | domain.rs, domain/scanning.rs, scanning/interface.rs | three new | crate-internal `Scanning { reads, answer, publish }` |
   | domain/scanning/service.rs | finish/session.rs and finish/answer.rs | Type and validate every admitted candidate before deduplication. EveryRow retains duplicates; OnePerKey keeps the lexicographically first typed payload. Prepare per emit at first publication and locate with the injected worker locator. |
   | domain/scanning/types.rs | X/check_session/refusal.rs:77-100 path-only; V/domain/stored_facts/types.rs:6-8 path-only; V/.../types.rs:44 rewritten; X/finish/answer/report.rs rewritten; D/domain/coverage/types.rs signature; D/domain/trust/types.rs signature | `ProviderFault` and `PartialCause` verbatim; `ReadInPart` becomes `PartialRead`; `Reported` becomes `RuleAnswer::{Rows, Empty, Refused, SyntaxRejected}` and `RuleOutcome`; `BindingRefusal`; coverage and trust words crate-private |
   | domain/scanning/constants.rs | one new | the skipped/certified checks outcomes and productive/empty/refused evaluate outcomes; build 139's unknown texts (D/domain/coverage/constants.rs) and `unknown_message` go to inbound/lint |
   | domain/scanning/errors.rs | refusal.rs | Preserve all ten FileRefusal variants, including Answer, Fill and Provider with language. |
   | domain/scanning/scan_scratch/value.rs | check_session.rs | Open seeds from the group's frozen dictionary, clones the locator and fills only referenced host tables. |
   | domain/scanning/file_inputs/value.rs | reader_run/packet.rs | FileInputs implements PlanInputs and ScreenFile. FileResources owns the mutable run dictionary. The driver lends it to fill. Open write_filled(&prepared, rows), lend filler and file dictionary, validate with filled(filler); bind_words on first eligible column, then bound. |
   | domain/scanning/file_columns.rs, value.rs | X/reader_run/packet.rs:241-595, X/reader.rs:1-32, 42-60, X/host_columns.rs:1-11, 17-37 rewritten | the file's columns; `ReaderFacts`; `supplies`; host rows filled from the corpus's `FileVersion` and `ScanInputs.paths`, never a disk read |
   | domain/scanning/service_test.rs | X/check_session/refusal_test.rs, X/finish/answer.rs:342-356, X/finish/session.rs:627-671, D/domain/trust/service_test.rs path-only | the five provider-fault tests, the closed-span test, the two row-keeping tests, the trust rows |
   | domain/screening_pass/ interface.rs, service.rs | new interface; X/check_session.rs:1095-1178, 1184-1320 rewritten | `ScreeningPass` (pub, a PORT), handed the lend as `FileLend` (decision 17): contents screen, the up-front fill (decision 25), checks screen (any up-front partial prevents certification on the file, :1301), publication of a verified ExactCandidate (M15) |
   | domain/carrying/ interface.rs, service.rs | new interface; X/finish/session.rs:573-626, X/check_session/frontier.rs:10-185, X/finish/session/certificate.rs rewritten | `gather`; `ColumnDemand`, `column_demand`, `contribute`: one packed block per distinct crossing (`CrossFileSink::rows`), each cut rule's inputs as `CrossFileSink::frontier`; a file proved empty becomes `CutFrontier::Empty` (decision 15) |
   | domain/crossing_origins/ interface.rs, service.rs | new interface; X/finish/session/contribution.rs:1-320, 321-414, X/finish/session/demand.rs:408-540 rewritten | the carry's projections, made at the first use of the prepared group from plan's `Cut` facts and numbered by the moved `Registry::identify` into `CrossingOutput` (decision 27); the per-file half of the carry; origin rows read from plan's `Crossing.bound`, each `NodeDemand::{Children, Below, Above}` extent passed through `Catalog::effective_extent` first (finish.rs:595-601) |
   | domain/completeness/service.rs | completeness.rs:1-15,63-86; finish/session.rs:302-397 | Read the admission descriptor. Apply restrict_uncertain before publication. |
   | domain/file_relations/service.rs | named.rs:58-119; host.rs | Build per-file host facts from ScanFile.read; validate named cells against the producing language. |
   | tests/allocations.rs, tests/crossings.rs, src/domain/scanning/file_inputs/value_test.rs | three new | NOCOPY 6n; `dhat::Alloc` as `#[global_allocator]` |
   | domain/scanning/answer_words.rs, answer_words/value.rs | X/finish/answer.rs:1-58, 268-340, X/finish/session.rs:523-544 rewritten; one new | `Value`, `Words` (public as `AnswerWords`, carried beside each `RuleAnswer::Rows`; `new` per run), `Layout`, `Words::{symbol, path}`, `typed`, and `publish_table` as the public `AnswerTable::<S>::publish`, the one publish of an answer table that `scan` and project's cross-file run call once per answer (store decision 9; decisions 20, 30); answer.rs:101-105 is the store's `AnswerRows`, 107-198 and 232-260 lint's decoding |

   LEFT BEHIND (28 rows; leave each in place for its owner):

   | Source | Goes to |
   |---|---|
   | E/.../scan/fixtures.rs | gone: built over 133's `EnginePort`, `FoundRows`, pattern port; replaced by tests/support/mocks.rs |
   | X/check_session.rs:1-42, 46-55 | the executor's module tree and re-exports; replaced by lib.rs |
   | X/check_session.rs:70-71, 86, 134-143 | application/screen (`Requirements`, `Program::requirements`) |
   | X/check_session.rs:548 | programs supplies Bind under share |
   | X/check_session.rs:180-230 | inbound/lint (per-file selection), outbound/corpus (permission) |
   | X/check_session.rs:246-249, 264-283, 299-312, 360-531 | `Schedule`: programs, lint (284-298 is project's `locate_closed`) |
   | X/check_session.rs:532-547; :857-863 | inbound/lint (answer slots; `worker`, `Slots`) |
   | X/check_session.rs:907-908,950 | Before spread, share binds the admitted WorkerRules and prepares screens once per compatible load and target. |
   | X/check_session.rs:992-995 | gone: `carried_symbols`, no translation between dictionaries (symbols decision 3) |
   | X/check_session.rs:996-1008 | the per-path-group read (`versions`): lint groups, corpus reads |
   | X/check_session/worker.rs (four ranges); jobs.rs; file_programs.rs | inbound/lint, outbound/scheduler (`SchedulerPort::run`), application/project; `PoolBudget::for_workers` to the store's constructor |
   | X/check_session/query.rs:1-39, 81-82, 98 | domain/programs, domain/ryoql; `every_row` arrives as `EnabledRule.rows` |
   | X/check_session/replay/batch.rs (three ranges); replay.rs:1-221, 223-324 | inbound/lint, application/project (`finish_projects`), edges/cli (replay.rs:222 is outbound/profile's) |
   | X/check_session/project.rs:1-20, 277-283, 338-341, 649-651 | application/project (`Layout`, `collect`, `Population`); outbound/corpus (`Authority`, `Environment`) |
   | X/finish/session.rs:1-32 | application/project (`evaluate_covered`, the cross-file evaluation) |
   | X/finish/session/demand.rs:1-10, 191-298 | domain/plan's `src/partition/service.rs` (`origin`, the cut's domains at load) |
   | X/finish/fill_len.rs | domain/operators' stop leaf: a relation with no row is found by its one whole fill through `PlanInputs::fill` (operators decision 11) |
   | X/bench_support.rs:1-2 | the module doc; `thread_cpu` (3-6) is outbound/profile's run-counters tool; no engine code reads a clock |
   | D/domain/coverage.rs; D/domain/trust.rs; V/domain/stored_facts.rs | module files of dissolved crates; `scanning.rs` declares what moved |
   | X/../README.md | each of screen, execute, project writes its own |
   | X/languages.rs | execute names ryo_language, ryo_tree, ryo_relations directly |

   Also left (named in moves.tsv rows above as other crates' code): finish/{known,frame,emptyprop,lazy_view}.rs to
   domain/operators (`Run::run`); finish/answer.rs `Row`'s cells to outbound/store `AnswerRows` (M1), `RestoredRows` and
   the decoding to inbound/lint (`Words` and `Layout` are this crate's `AnswerWords`, decision 20); frontier.rs:186-555,
   project.rs, finish/session.rs:1-284 to application/project; check_session.rs:56-143, 548-705 (`Program`) to
   domain/programs; check_session.rs:706-839, host_columns.rs:12-16 (std::fs) to outbound/corpus (FileVersion carries
   bytes and permission).

3. MATCH THE INTERFACE (api.txt, 204 public lines)
   The built listing must equal the USE CASES, PORTS and FACTORIES sections of api.txt
   (derive-generated impls are omitted; `[derives: ..]` lines become `#[derive(..)]`).

   | Group | Lines | Items |
   |---|---|---|
   | USE CASES | see listing | ScanWorkers, WorkerState, ScanUseCase, results, qualified bindings and shared restriction |
   | PORTS | see listing | WholeFileOpeners, WholeFileWorker, ScreeningPass, ProjectTables, CrossFileSink and HostTables |
   | FACTORIES | see listing | ScanEnv, ScanUseCaseImpl, ScreeningPassEnv and ScreeningPassService |

**Call preparation.** Lint supplies ScanLoad pairs, canonical bindings and ScanInputs.targets.
A BindingPlace resolves to the load,
rule, slice, actual HostSource pairs and BindingLayout. Assign a distinct BaseAlias to each distinct supplied table
or layout part in that load. Map the place to its per-load BindingNumber and pass WorkerRule records to Bind.
For each ScanTarget, partition only its BindingPlaces by load. Include a target for unclaimed files.
Seed each group from Programs::symbols(),
use Programs::absent_word(), reserve unknown reasons in canonical order and intern ordinary kind spellings by actual
kind code. Lend the same kind_words to Bind and Prepare.
Bind, then call prepare_screens(programs, requirements, bound, admitted, target, symbols) for admitted roots.
Freeze after both operations. Borrow BoundPrograms and Screens from FrozenScan for the call.

**Worker state.** A homogeneous job keeps its qualified places. Open clones the injected locator by value,
seeds from the frozen dictionary and takes its WorkerShare from active shards. One thread-local pool serves host
buffers and separate evaluator buffers per active plan, including unclaimed. Share completed matcher-free recipes
across workers. Keep each worker's 4096-slot tagged
text memo and first-ask records across files. Clone prepared literal patterns on first use. Keep constants worker-local.
Charge shared preparation counts once across shards, including requirement-cache insertion only on a miss.

**File dispatch.** Fill only host sources referenced by this job. Copy distinct_pairs and literal_positions once per
file. HostTables::fill validates actual cells and width,
retaining a refusal for dependent bindings only. Select supplied tables by alias. Memoize demand for Common and
discard Individual demand with the file. Record initial refusals before testing for work. If no runnable binding or
project contribution remains, return without a lend. For a notes-only file, still deliver requested notes and manifest.
Union reads_in_visit() over active layouts with contribution intent before requesting notes.
Checks uses witness only on precollected rows; Known includes typed empty. Discard Unavailable output.
Filter by bound.reads(binding) before emit or crossings. Union Render and screen needs by binding.
Keep one visit across loads. Populate each live BindingLayout once, with the actual path, observer and notes.
A successful in-visit layout read counts one regardless of relation count, a slice counts zero. On a layout fault
fail the entire file. Return accumulated ScanResult.counters on either status. Lint merges them before handling status.

**Driver state.** FileInputs implements PlanInputs and ScreenFile. FileResources owns the only mutable run dictionary.
Pass both views to run. The driver lends resources.symbols() to fill. They share the numbered supplier by scoped
interior borrow, held only during synchronous fill or render. Open write_filled(&prepared, rows), lend the filler and
file dictionary to the provider, then keep buffers.filled(filler)? in the slot. For an answered whole bind,
walk catalog.columns(relation) in order. Check Node, Span and File extents against raw(slot) at their position.
On the first nonempty Symbol, bind_words initializes the slot map once. Preserve interning before later faults.
On success use bound(slot). A partial, empty or nonsymbol fill builds no map. Cache base Half translations by identity,
clear the own prefix per file and extend by exclusive u64 offsets with checked TextId reads. Keep each slot snapshot.
A malformed lazy fill overwrites affected job slots late; eager refusal retains its provider and relation.
Keep file and named dictionaries separate. Clear file indexes at the boundary and retain worker-bound records.

The SDK keeps checked metadata and its typed opener at the same ordinal; CLI registers pairs in provider order.
Pass Openers to new between Terms and Instruments. Open each active claimed ordinal once at worker open.
Keep the boxed WholeFileWorker in job scratch. Unclaimed files use the no-lend path.
Scan lends a WorkerFile to the selected worker once per file. Its visit_with enters the retained TypedReader.
Borrow the active state separately from the worker entry; restore the entry on every returned status.
Inside WorkerFile, erase only whole carry operations: the pack callback captures the concrete sink,
obtains its concrete numbers and completes the pack before returning. Cell reads and render stay generic.
TypedReader visits a NumberedConsumer; consume<F: FactSource> retains F through the lend, pass and renderer.
Pull one request, render through F, intern by spelling, emit immediately, and stop before the tail on error.

**Native and rendered values.** Prefer an actual reader table for Nodes, Edges, Places and TokenLinks.
Use the injected Catalog for effective extent and tree reading.
Check token order before native access. Render and FitsRendered demand a native tree even with no native base. Size
tree writers by vocabulary width. Expose Fixed field
words only for fixed vocabularies, otherwise rebuild File words per visit. Union screens.tree_needs(binding) with
bound.reads(binding)?.tree by BindingNumber.
Supply ScreenFile::find, field_words and projection_domain from this binding's actual state. Only a successfully
prepared, demanded projection needs its domain. A step-scoped renderer borrows disjoint provider, file words and run
words; translate Rendered by spelling. NotApplicable adds no row. Unsupported returns its context and reason. Keep the
owned CapturePath stable while capture interns; check path membership and symbol range, preserving present empty text.

**Partial evaluation.** Read Programs::coverage(rule, slice) from admission. Preserve positive rows and the first
partial of a fill. For incomplete inputs, evaluate and publish inside FileBuffers::with_restricted_frame.
It restores the shared results in the same store. Unrestricted bindings reuse them. Propagate
repository/file uncertainty from input nodes before publication. Withhold uncertain negative/group results; exclude
affected right partitions before as-of ranking. A fault calls ended then request_ended, retaining bound records.
Host current-file, executable and read-failure facts come from ScanFile.read and independent ScanFile.executable. Filesystem.file
is partial for a missing file, complete for a present unreadable file; filesystem.read-failure stays complete.
Bypass contents exclusion on failed reads and cut bindings. ExactCandidate needs scratch proof; a failed candidate
runs. DeferredEmpty commits only after coverage.
Certify only eligible projected rows with no cut, layout
or partials, after late unknowns. Read surviving unique named schemas once in name order.
Refuse each requested schema with "provider returned the wrong number of named tables" on length mismatch.
Otherwise retain each result, error and partial separately.

**Publication.** Match buffers.table(node) after run. Materialized supplies an owned cheap handle, so publish or pack
can borrow the same buffers mutably. Prepare each emit layout on first ordinary or certified publication. Every admits
all rows. Only Listed skips null
File/Node subjects, tests other File/Node subjects against admitted files, and admits primitive subjects even for an
empty list. Convert the source absent identity to NULL before ordinary symbol interning. Type candidates in source
order, interning texts and paths before deduplication. EveryRow
retains duplicates; OnePerKey retains the lexicographically first typed payload. Write each retained row once with
writer.answer(values.into_boxed_slice(), place). Return the same run's AnswerWords with Rows for decoding.
Answer preserves conversion diagnostics. Fill preserves relation and width/length errors. Provider preserves the
producing language, actual named or catalog spelling and ProviderFault. Ordinary supplier errors remain Relation.

**Frontiers.** Register only projections without demands or tree filters. Reuse a registered output only for empty
local coverage; share base tables independently. Pack using the current home, retained columns and sink.numbers
over the source paths, dictionary, reserved reasons and absent word. During pack read each source path with
SourcePath::as_ref and map its spelling to the destination file number. End the borrow before rows. Send one
frontier per binding and request, preserving Rows, Empty with partials, Refused and SyntaxRejected. Finalize the
transfer world once at shard end.

   Keep implementation-only types under NO
   LONGER PUBLIC): `CrossingOutput` (`pub(crate)`, decision 27); `ExecutePoint` (26 variants) and its
   `From<ExecutePoint> for PointName` stay `pub(crate)` in scanning/types.rs; `ScanClocks`, `ThreadSeconds`,
   `ScanEnv::{Screen, Profile}`, the six-argument `new`, `ScanScratch::{store, parts, open}`, `ScratchParts`,
   `RelationTable`, `ScanUseCase::{open, close}`, execute's own `LanguageNumber` and the old `CrossFileSink::{rows,
   none, notes}` are removed; every main, 133 and executor item listed there stays
   gone. The five unit services and `FileInputs` are crate-private.

4. WIRE ITS DEPENDENCIES
   Constructors:

   | Constructor / factory | What it is handed | Who calls it |
   |---|---|---|
   | `ScanUseCaseImpl::<E: ScanEnv>::new(E::ScreeningPass, E::Run, E::Stores, E::Bind, E::PrepareScreens, E::Locate, E::Catalog, E::Terms, E::Openers, E::Instruments)` | the screening pass (`ScreeningPass<Store>`), the operators' run (`ryo_operators::Run<Store>`), the store factory (`ryo_table::StoreFactory`), programs' binder (`ryo_programs::Bind`), screen's preparer (`PrepareScreensUseCase`), tree's locate (`ryo_tree::Locate + Clone`, cloned into each scratch), the relation catalog, term conversion, the ordinal opener registry, the adapter `I: ryo_measure::Instruments` | the edges (`ryo_cli::resources::run`, `ryo::linter::Linter::new`, `ryo::query::run`), handed to inbound/lint |
   | `ScreeningPassService::<PassEnv>::new(PassEnv::Screen, PassEnv::Instruments)` | screen's `ScreenUseCase`, the adapter `I` (a clone of the edge's) | the same edges |
   | `ScanWorkers::share(inputs)` / `open(&shared, WorkerShare, JobRules)` | per call / per worker and job; `open` keeps the job's rules and makes the host buffers from the injected factory | inbound/lint (it computes each job's `JobRules` from the files it gave the job, and numbers each distinct selection into `EnabledRules.selection`) |

   Form B: one environment trait `ScanEnv` (ten collaborators, more than three). Every collaborator is a generic
   parameter; dispatch each WholeFileWorker once per file. Other borrowed interfaces are `&mut dyn TableFill` (per
   filled column), `&dyn ProjectTables`, `&dyn HostTables`, `&dyn
   FileProject` (once per call or file). Never built or reached for here: a store (made only by
   `FileBuffers::open(&stores, share)`, in `open` and at open for each active graph, owned by the buffers), a store
   type by
   name, a scheduler, thread, clock, cache or external service. The edge supplies Catalog, Terms, Openers and Instruments.
   Within one call, the dictionary and store writers are lent within one call and never kept (PATTERN.md
   section 7; `check-di.py` passes as written). No flags. No Cargo features; no environment
   read; no mode or boolean argument that picks an algorithm; no `cfg` switch.

   | Build 139 flag in this code | Replaced by |
   |---|---|
   | clocks always taken (`thread_cpu` from `cpu-time`, in every build) | none: the adapter passed in measures; `InstrumentsRunCountersAdapter` reads build 139's phases at execute's points (only `*_metered` images) |
   | the `VEC_STEP_TIME` environment read and print (check_session.rs:1653) | dropped (spec.md section 9); the `execute.rule.evaluate` point replaces the ledger scope |
   | `ryo::node_counters` emitted unconditionally | lint's injected report adapter; execute only returns `ScanCounters::{step_runs, nodes_made}` |
   | `TM_CORPUS_INVENTORIES`, `TM_CORPUS_PROJECTS` environment reads (replay.rs) | left behind with replay.rs (inbound/lint, edges/cli) |

   Kept as data, not switches: `EnabledRule.syntax: SyntaxGate`, `.rows: RowKeeping` (each rule's own property, set
   at load); `FileLanguage::{Claimed, Unclaimed}`; `ProjectNotes::{Wanted, Unwanted}` (lint's per-file word). Swappable
   part taken instead: `ScreeningPass` (through `ScanEnv`).
   Measuring: default compositions pass `InstrumentsOff`; item 6 lists the points.

5. WRITE THE TESTS (tests.tsv, 202 rows)
   Counts: 131 restated, 14 carried, 57 new = 202 (13 of the new rows have the checks crate as destination).
   Where the restated tests come from: main's boundary suite by
   group, run through `scan`; main's execution use case (here only the empty request, `capability` and `dispatch`;
   the 48 that prove an operator's meaning are domain/operators', `edge_columns` and `errored_rule` are
   inbound/lint's, project_input and manifest application/project's, file analysis replay outbound/cache's,
   program/preparation and request_identity domain/programs'); core's file analysis; file-pass; fact-lookup;
   rendering; 133's scan tests and eleven scenarios (133's operator-meaning, keyed-fill, tree, field and
   work-allowance scenarios are not carried: fills are whole). Main's two observer tests (decision 7) and
   `public_open_refuses_file_outside_request` (lint enables a file's rules, so no file outside the request reaches
   `scan`) are not restated; build 139's `versions` grouping test is inbound/lint's. Carried (14): 5 provider-fault, 4
   fill, 3 answer and row-keeping, the trust rows
   (`succeeds`), and the relation-read case. The private FileInputs test checks execute’s ScreenFile implementation. New
   (42): an independent worker case, 28
   seam tests, 3 NOCOPY tests, the value tests, the private interaction tests, the points test, the
   two checks rows. The relation-read case goes in the domain's completeness/relation_read/value_test.rs. Fakes:
   private port mocks live in tests/support/mocks.rs.

   | Test | File | Kind | Proves |
   |---|---|---|---|
   | `combined::dependency_order::a_producer_runs_before_the_consumer_written_before_it` | src/inbound/use_cases/scan/use_case_test/combined/test.rs | restated | through `scan`: rules combined in one request keep their dependency order and text kinds per rule |
   | `combined::dependency_order::a_consumer_reads_the_rows_its_producers_capture_answered` | src/inbound/use_cases/scan/use_case_test/combined/test.rs | restated | through `scan`: rules combined in one request keep their dependency order and text kinds per rule |
   | `combined::shared_node_with_a_skipped_and_a_failed_rule` | src/inbound/use_cases/scan/use_case_test/combined/test.rs | restated | through `scan`: rules combined in one request keep their dependency order and text kinds per rule |
   | `combined::a_failing_first_rule_ends_the_file` | src/inbound/use_cases/scan/use_case_test/combined/test.rs | restated | through `scan`: rules combined in one request keep their dependency order and text kinds per rule |
   | `combined::partial_read_with_an_antijoin_and_an_absence` | src/inbound/use_cases/scan/use_case_test/combined/test.rs | restated | through `scan`: rules combined in one request keep their dependency order and text kinds per rule |
   | `combined::observation_only_demand_beside_a_running_rule` | src/inbound/use_cases/scan/use_case_test/combined/test.rs | restated | through `scan`: rules combined in one request keep their dependency order and text kinds per rule |
   | `combined::capture_storage_failure_after_a_shared_node` | src/inbound/use_cases/scan/use_case_test/combined/test.rs | restated | through `scan`: rules combined in one request keep their dependency order and text kinds per rule |
   | `combined::failing_pipeline_stage_with_an_earlier_failing_stage_on_a_later_row` | src/inbound/use_cases/scan/use_case_test/combined/test.rs | restated | through `scan`: rules combined in one request keep their dependency order and text kinds per rule |
   | `combined::project_root_shared_by_two_consumers_with_one_failing` | src/inbound/use_cases/scan/use_case_test/combined/test.rs | restated | through `scan`: rules combined in one request keep their dependency order and text kinds per rule |
   | `combined::text_kinds::an_unbound_rank_over_no_rows` | src/inbound/use_cases/scan/use_case_test/combined/test.rs | restated | through `scan`: rules combined in one request keep their dependency order and text kinds per rule |
   | `combined::text_kinds::ordered_match_over_two_failing_inputs` | src/inbound/use_cases/scan/use_case_test/combined/test.rs | restated | through `scan`: rules combined in one request keep their dependency order and text kinds per rule |
   | `combined::text_kinds::source_matches_absent_span_with_an_invalid_pattern` | src/inbound/use_cases/scan/use_case_test/combined/test.rs | restated | through `scan`: rules combined in one request keep their dependency order and text kinds per rule |
   | `combined::text_kinds::a_shared_render_refuses_every_rule_with_the_engine_s_reason` | src/inbound/use_cases/scan/use_case_test/combined/test.rs | restated | through `scan`: rules combined in one request keep their dependency order and text kinds per rule |
   | `combined::text_kinds::a_reader_of_a_short_batch_answers_its_shape_after_an_unrenderable_one` | src/inbound/use_cases/scan/use_case_test/combined/test.rs | restated | through `scan`: rules combined in one request keep their dependency order and text kinds per rule |
   | `combined::text_kinds::a_reader_of_an_unrenderable_node_answers_its_reason_after_a_short_batch` | src/inbound/use_cases/scan/use_case_test/combined/test.rs | restated | through `scan`: rules combined in one request keep their dependency order and text kinds per rule |
   | `combined::text_kinds::each_reader_answers_the_reason_of_the_node_it_reads` | src/inbound/use_cases/scan/use_case_test/combined/test.rs | restated | through `scan`: rules combined in one request keep their dependency order and text kinds per rule |
   | `compiled_rules::independent_compilation_preserves_unused_steps_and_original_frontier_order` | src/inbound/use_cases/scan/use_case_test/compiled_rules/test.rs | restated | through `scan`: independently compiled rules keep their own declarations and frontier order; unused steps are dropped by the per-query split, as build 139's lowering drops them (`reached` from the emit, lower.rs:186-196 at 2a207464c; mechanisms.md M9) |
   | `completion::a_region_reading_a_partial_relation_is_blocked_before_it_reads` | src/inbound/use_cases/scan/use_case_test/completion/test.rs | restated | Positive rows survive with the relevant partial; suppress uncertain negative results. A refused supplier gives its own fault. |
   | `completion::an_empty_publication_keeps_the_partial_coverage_of_its_reads` | src/inbound/use_cases/scan/use_case_test/completion/test.rs | restated | through `scan`: evaluate with private coverage; positive rows and relevant partials survive; an empty answer keeps its partial coverage |
   | `completion::a_recognised_ordered_existence_answers_as_its_declined_twin` | src/inbound/use_cases/scan/use_case_test/completion/test.rs | restated | through `scan`: evaluate with private coverage; positive rows and relevant partials survive; an empty answer keeps its partial coverage |
   | `file_intents::delivery::diagnostic_disabled_observation_producer_runs_and_captures_only_named_frontiers` | src/inbound/use_cases/scan/use_case_test/file_intents/test.rs | restated | through `scan`: what a file is asked for (intents) and the order its answers are delivered in |
   | `file_intents::delivery::file_start_refusal_preserves_unknown_readiness_without_a_skip_proof` | src/inbound/use_cases/scan/use_case_test/file_intents/test.rs | restated | through `scan`: what a file is asked for (intents) and the order its answers are delivered in |
   | `file_intents::delivery::diagnostic_delivery_is_bound_before_admission_and_cannot_switch_after_publication` | src/inbound/use_cases/scan/use_case_test/file_intents/test.rs | restated | through `scan`: what a file is asked for (intents) and the order its answers are delivered in |
   | `file_intents::every_prepared_rule_requires_exactly_one_file_start_intent` | src/inbound/use_cases/scan/use_case_test/file_intents/test.rs | restated | through `scan`: what a file is asked for (intents) and the order its answers are delivered in |
   | `file_intents::absent_skipped_and_refused_rules_cannot_acquire_any_root` | src/inbound/use_cases/scan/use_case_test/file_intents/test.rs | restated | through `scan`: what a file is asked for (intents) and the order its answers are delivered in |
   | `file_intents::rule_demand_is_immutable_and_capture_cannot_be_added_after_open` | src/inbound/use_cases/scan/use_case_test/file_intents/test.rs | restated | through `scan`: what a file is asked for (intents) and the order its answers are delivered in |
   | `file_run::recorded::three_rules_over_three_files_answer_the_recorded_file_rules` | src/inbound/use_cases/scan/use_case_test/file_run/test.rs | restated | through `scan`: one file run answers every enabled rule in rule order, recorded and counted |
   | `file_run::public_file_run_publishes_once_and_finishes` | src/inbound/use_cases/scan/use_case_test/file_run/test.rs | restated | through `scan`: one file run answers every enabled rule in rule order, recorded and counted |
   | `file_run::public_file_start_skipped_rule_cannot_be_executed` | src/inbound/use_cases/scan/use_case_test/file_run/test.rs | restated | through `scan`: one file run answers every enabled rule in rule order, recorded and counted |
   | `file_run::public_skip_of_one_shared_rule_preserves_the_other_rules_reader` | src/inbound/use_cases/scan/use_case_test/file_run/test.rs | restated | through `scan`: one file run answers every enabled rule in rule order, recorded and counted |
   | `file_run::a_file_reads_only_the_relations_its_rules_read` | src/inbound/use_cases/scan/use_case_test/file_run/test.rs | restated | through `scan`: one file run answers every enabled rule in rule order, recorded and counted |
   | `public_group_reduction_and_emission_use_the_admitted_semantic_path` | src/inbound/use_cases/scan/use_case_test/boundary/test.rs | restated | through `scan`: group reduction and emission take the admitted semantic path |
   | `mode_order::axis::empty_axis_has_identical_admission_for_both_delivery_apis` | src/inbound/use_cases/scan/use_case_test/mode_order/test.rs | restated | through `scan`: axis and collected modes run in their order, within bounds, for every reader |
   | `mode_order::axis::axis_error_order_is_identical_for_both_delivery_apis_and_source_shapes` | src/inbound/use_cases/scan/use_case_test/mode_order/test.rs | restated | through `scan`: axis and collected modes run in their order, within bounds, for every reader |
   | `mode_order::collected::collected_reductions_validate_the_resource_operand_before_the_output_keys` | src/inbound/use_cases/scan/use_case_test/mode_order/test.rs | restated | through `scan`: axis and collected modes run in their order, within bounds, for every reader |
   | `mode_order::collected::collected_schema_first_follows_actual_source_admission` | src/inbound/use_cases/scan/use_case_test/mode_order/test.rs | restated | through `scan`: axis and collected modes run in their order, within bounds, for every reader |
   | `mode_order::collected::collected_antijoin_empty_left_precedes_unused_right_key_validation` | src/inbound/use_cases/scan/use_case_test/mode_order/test.rs | restated | through `scan`: axis and collected modes run in their order, within bounds, for every reader |
   | `mode_order::collected::collected_axis_empty_domain_gate_is_specific_to_computed_representation` | src/inbound/use_cases/scan/use_case_test/mode_order/test.rs | restated | through `scan`: axis and collected modes run in their order, within bounds, for every reader |
   | `mode_order::collected::empty_axis_and_antijoin_carry_the_final_fused_projection_layout` | src/inbound/use_cases/scan/use_case_test/mode_order/test.rs | restated | through `scan`: axis and collected modes run in their order, within bounds, for every reader |
   | `mode_order::collected::an_empty_gate_schema_error_is_not_erased_by_a_valid_zero_column_continuation` | src/inbound/use_cases/scan/use_case_test/mode_order/test.rs | restated | through `scan`: axis and collected modes run in their order, within bounds, for every reader |
   | `mode_order::collected_bounds::collected_empty_rank_and_span_bounds_keep_layout_without_demanding_row_errors` | src/inbound/use_cases/scan/use_case_test/mode_order/test.rs | restated | through `scan`: axis and collected modes run in their order, within bounds, for every reader |
   | `mode_order::collected_bounds::row_by_row_refusals_and_their_readers_answer_as_the_interpreter` | src/inbound/use_cases/scan/use_case_test/mode_order/test.rs | restated | through `scan`: axis and collected modes run in their order, within bounds, for every reader |
   | `mode_order::collected_readers::multi_column_readers_of_a_row_by_row_refusal_answer_as_the_interpreter` | src/inbound/use_cases/scan/use_case_test/mode_order/test.rs | restated | through `scan`: axis and collected modes run in their order, within bounds, for every reader |
   | `preflight::a_schema_error_is_refused_before_an_input_physical_refusal` | src/inbound/use_cases/scan/use_case_test/preflight/test.rs | restated | through `scan`: a schema error is refused before a physical refusal of an input |
   | `publication::axis::held_axis_buffers_late_native_predicate_failure_and_commits_success_in_order` | src/inbound/use_cases/scan/use_case_test/publication/test.rs | restated | through `scan`: answers are published once per rule and file, with their axis and frames |
   | `publication::axis::ordinary_select_does_not_publish_a_prefix_before_late_predicate_failure` | src/inbound/use_cases/scan/use_case_test/publication/test.rs | restated | through `scan`: answers are published once per rule and file, with their axis and frames |
   | `publication::frames::captured_name_frames_do_not_inherit_previous_frame_place_numbers` | src/inbound/use_cases/scan/use_case_test/publication/test.rs | restated | through `scan`: answers are published once per rule and file, with their axis and frames |
   | `publication::semantic_failure_discards_every_after_success_row` | src/inbound/use_cases/scan/use_case_test/publication/test.rs | restated | through `scan`: answers are published once per rule and file, with their axis and frames |
   | `publication::committed_rows_keep_order_and_delivery_refusal_remains_retryable` | src/inbound/use_cases/scan/use_case_test/publication/test.rs | restated | through `scan`: answers are published once per rule and file, with their axis and frames |
   | `refusal_order::generated::generated_readers_of_refusals_answer_as_the_interpreter_in_each_pass` | src/inbound/use_cases/scan/use_case_test/refusal_order/test.rs | restated | through `scan`: refusals are answered in the interpreter's order, generated and by shape |
   | `refusal_order::generated::generated_readers_of_a_frontier_answer_as_the_interpreter_across_the_files` | src/inbound/use_cases/scan/use_case_test/refusal_order/test.rs | restated | through `scan`: refusals are answered in the interpreter's order, generated and by shape |
   | `refusal_order::generated::generated_readers_of_a_frontier_and_another_refusal_answer_as_the_interpreter` | src/inbound/use_cases/scan/use_case_test/refusal_order/test.rs | restated | through `scan`: refusals are answered in the interpreter's order, generated and by shape |
   | `refusal_order::shapes::reviewed_refused_reader_shapes_answer_as_the_interpreter` | src/inbound/use_cases/scan/use_case_test/refusal_order/test.rs | restated | through `scan`: refusals are answered in the interpreter's order, generated and by shape |
   | `refusal_order::refusals_around_refused_steps_answer_as_the_interpreter_in_each_pass` | src/inbound/use_cases/scan/use_case_test/refusal_order/test.rs | restated | through `scan`: refusals are answered in the interpreter's order, generated and by shape |
   | `refusal_order::a_refused_step_reading_a_node_and_a_relation_answers_as_the_interpreter` | src/inbound/use_cases/scan/use_case_test/refusal_order/test.rs | restated | through `scan`: refusals are answered in the interpreter's order, generated and by shape |
   | `resources::a_first_row_resource_is_acquired_only_when_a_row_reaches_it` | src/inbound/use_cases/scan/use_case_test/resources/test.rs | restated | through `scan`: a per-row resource is acquired only when a row reaches it |
   | `scheduler::delivery::a_second_run_of_a_file_reads_its_own_facts_and_never_a_cached_row` | src/inbound/use_cases/scan/use_case_test/scheduler/test.rs | restated | through `scan`: delivery, physical order and sources of the files do not change the answers |
   | `scheduler::delivery::an_unbound_rule_cannot_schedule_an_independent_provider_after_a_failed_sibling` | src/inbound/use_cases/scan/use_case_test/scheduler/test.rs | restated | through `scan`: delivery, physical order and sources of the files do not change the answers |
   | `scheduler::physical::ordered_hosted_inputs_are_scheduled_once_before_collected_or_forwarded_delivery` | src/inbound/use_cases/scan/use_case_test/scheduler/test.rs | restated | through `scan`: delivery, physical order and sources of the files do not change the answers |
   | `scheduler::sources::direct_bound_root_and_union_share_the_actual_member_before_producer_delivery` | src/inbound/use_cases/scan/use_case_test/scheduler/test.rs | restated | through `scan`: delivery, physical order and sources of the files do not change the answers |
   | `scheduler::sources::a_refused_named_member_cannot_be_replaced_with_a_typed_empty_or_provider_retry` | src/inbound/use_cases/scan/use_case_test/scheduler/test.rs | restated | through `scan`: delivery, physical order and sources of the files do not change the answers |
   | `shared_walk::cohort::only_admitted_classes_allocate_scratch_and_result_slots` | src/inbound/use_cases/scan/use_case_test/shared_walk/test.rs | restated | through `scan`: one walk of the file serves every rule: cohort, compact visits, order, projection, readiness |
   | `shared_walk::cohort::a_failed_dependency_does_not_prepare_a_later_class_of_the_same_rule` | src/inbound/use_cases/scan/use_case_test/shared_walk/test.rs | restated | through `scan`: one walk of the file serves every rule: cohort, compact visits, order, projection, readiness |
   | `shared_walk::cohort::later_cohorts_add_only_the_new_class_and_aliases_replay_both_results` | src/inbound/use_cases/scan/use_case_test/shared_walk/test.rs | restated | through `scan`: one walk of the file serves every rule: cohort, compact visits, order, projection, readiness |
   | `shared_walk::cohort::full_rule_count_shares_source_decoding_and_ordered_predicate_prefixes` | src/inbound/use_cases/scan/use_case_test/shared_walk/test.rs | restated | through `scan`: one walk of the file serves every rule: cohort, compact visits, order, projection, readiness |
   | `shared_walk::cohort::shared_prefixes_preserve_distinct_parameter_bindings_and_first_errors` | src/inbound/use_cases/scan/use_case_test/shared_walk/test.rs | restated | through `scan`: one walk of the file serves every rule: cohort, compact visits, order, projection, readiness |
   | `shared_walk::compact::dependency_positions::grouped_dependency_and_original_source_join_in_both_input_positions` | src/inbound/use_cases/scan/use_case_test/shared_walk/test.rs | restated | through `scan`: one walk of the file serves every rule: cohort, compact visits, order, projection, readiness |
   | `shared_walk::compact::index_visits::indexed_join_counts_actual_matching_rhs_visits_and_does_no_work_on_replay` | src/inbound/use_cases/scan/use_case_test/shared_walk/test.rs | restated | through `scan`: one walk of the file serves every rule: cohort, compact visits, order, projection, readiness |
   | `shared_walk::compact::selected_frontiers::selected_join_shares_work_preserves_counts_and_exports_owned_frontiers` | src/inbound/use_cases/scan/use_case_test/shared_walk/test.rs | restated | through `scan`: one walk of the file serves every rule: cohort, compact visits, order, projection, readiness |
   | `shared_walk::order::delivery_orders::frontier_and_callback_share_the_same_atomic_semantic_failure` | src/inbound/use_cases/scan/use_case_test/shared_walk/test.rs | restated | through `scan`: one walk of the file serves every rule: cohort, compact visits, order, projection, readiness |
   | `shared_walk::order::delivery_orders::identical_join_diagnostics_have_equal_errors_for_both_delivery_orders` | src/inbound/use_cases/scan/use_case_test/shared_walk/test.rs | restated | through `scan`: one walk of the file serves every rule: cohort, compact visits, order, projection, readiness |
   | `shared_walk::order::delivery_orders::callback_and_frontier_use_one_dependency_contract_in_both_orders` | src/inbound/use_cases/scan/use_case_test/shared_walk/test.rs | restated | through `scan`: one walk of the file serves every rule: cohort, compact visits, order, projection, readiness |
   | `shared_walk::order::error_order::an_earlier_dynamic_regex_error_is_not_hidden_by_a_later_false_kind_test` | src/inbound/use_cases/scan/use_case_test/shared_walk/test.rs | restated | through `scan`: one walk of the file serves every rule: cohort, compact visits, order, projection, readiness |
   | `shared_walk::order::error_order::an_earlier_false_kind_test_still_short_circuits_the_later_invalid_regex` | src/inbound/use_cases/scan/use_case_test/shared_walk/test.rs | restated | through `scan`: one walk of the file serves every rule: cohort, compact visits, order, projection, readiness |
   | `shared_walk::order::error_order::a_fused_child_error_precedes_a_later_head_error_and_is_terminal` | src/inbound/use_cases/scan/use_case_test/shared_walk/test.rs | restated | through `scan`: one walk of the file serves every rule: cohort, compact visits, order, projection, readiness |
   | `shared_walk::order::error_order::semantic_failure_precedes_delivery_and_is_terminal_for_every_retry` | src/inbound/use_cases/scan/use_case_test/shared_walk/test.rs | restated | through `scan`: one walk of the file serves every rule: cohort, compact visits, order, projection, readiness |
   | `shared_walk::order::join_dependency::shared_walk_uses_the_same_join_dependency_contract_for_callback_delivery` | src/inbound/use_cases/scan/use_case_test/shared_walk/test.rs | restated | through `scan`: one walk of the file serves every rule: cohort, compact visits, order, projection, readiness |
   | `shared_walk::order::join_dependency::independent_semantic_relation_selectors_share_one_source_walk` | src/inbound/use_cases/scan/use_case_test/shared_walk/test.rs | restated | through `scan`: one walk of the file serves every rule: cohort, compact visits, order, projection, readiness |
   | `shared_walk::projection::native_heads::distinct_native_heads_keep_reordered_duplicate_columns_and_source_row_order` | src/inbound/use_cases/scan/use_case_test/shared_walk/test.rs | restated | through `scan`: one walk of the file serves every rule: cohort, compact visits, order, projection, readiness |
   | `shared_walk::projection::native_heads::fused_select_reads_projected_ordinals_and_forwards_exact_rows_in_source_order` | src/inbound/use_cases/scan/use_case_test/shared_walk/test.rs | restated | through `scan`: one walk of the file serves every rule: cohort, compact visits, order, projection, readiness |
   | `shared_walk::projection::native_heads::mixed_intents_keep_excluded_errors_unreachable_while_an_active_neighbor_walks` | src/inbound/use_cases/scan/use_case_test/shared_walk/test.rs | restated | through `scan`: one walk of the file serves every rule: cohort, compact visits, order, projection, readiness |
   | `shared_walk::projection::native_heads::a_run_intent_with_no_enabled_roots_does_not_evaluate_its_predicates` | src/inbound/use_cases/scan/use_case_test/shared_walk/test.rs | restated | through `scan`: one walk of the file serves every rule: cohort, compact visits, order, projection, readiness |
   | `shared_walk::projection::tree_positions::shared_tree_positions_keep_native_join_projection_refusal_and_replay` | src/inbound/use_cases/scan/use_case_test/shared_walk/test.rs | restated | through `scan`: one walk of the file serves every rule: cohort, compact visits, order, projection, readiness |
   | `shared_walk::projection::tree_positions::direct_pure_projections_share_source_scan_including_zero_columns_and_repeats` | src/inbound/use_cases/scan/use_case_test/shared_walk/test.rs | restated | through `scan`: one walk of the file serves every rule: cohort, compact visits, order, projection, readiness |
   | `shared_walk::readiness::diamond_deep_chains_and_duplicate_inputs_wake_only_actual_waiters` | src/inbound/use_cases/scan/use_case_test/shared_walk/test.rs | restated | through `scan`: one walk of the file serves every rule: cohort, compact visits, order, projection, readiness |
   | `shared_walk::readiness::failed_producers_wake_their_roots_without_erasing_independent_output` | src/inbound/use_cases/scan/use_case_test/shared_walk/test.rs | restated | through `scan`: one walk of the file serves every rule: cohort, compact visits, order, projection, readiness |
   | `shared_walk::two_distinct_singleton_selectors_share_one_actual_native_walk` | src/inbound/use_cases/scan/use_case_test/shared_walk/test.rs | restated | through `scan`: one walk of the file serves every rule: cohort, compact visits, order, projection, readiness |
   | `shared_walk::inactive_file_has_zero_shared_walk_work` | src/inbound/use_cases/scan/use_case_test/shared_walk/test.rs | restated | through `scan`: one walk of the file serves every rule: cohort, compact visits, order, projection, readiness |
   | `shared_walk::skipping_all_demanded_rules_does_not_start_the_walk` | src/inbound/use_cases/scan/use_case_test/shared_walk/test.rs | restated | through `scan`: one walk of the file serves every rule: cohort, compact visits, order, projection, readiness |
   | `shared_walk::equal_predicates_with_different_parameters_have_independent_native_results` | src/inbound/use_cases/scan/use_case_test/shared_walk/test.rs | restated | through `scan`: one walk of the file serves every rule: cohort, compact visits, order, projection, readiness |
   | `shared_walk::a_fault_in_another_active_class_is_delayed_until_that_rule_is_requested` | src/inbound/use_cases/scan/use_case_test/shared_walk/test.rs | restated | through `scan`: one walk of the file serves every rule: cohort, compact visits, order, projection, readiness |
   | `shared_walk::the_second_file_starts_with_fresh_walk_state_and_its_own_source_rows` | src/inbound/use_cases/scan/use_case_test/shared_walk/test.rs | restated | through `scan`: one walk of the file serves every rule: cohort, compact visits, order, projection, readiness |
   | `shared_walk::the_fixture_tree_has_four_real_elements_and_its_whole_vocabulary_named` | src/inbound/use_cases/scan/use_case_test/shared_walk/test.rs | restated | through `scan`: one walk of the file serves every rule: cohort, compact visits, order, projection, readiness |
   | `submission::controls::census::answers` | src/inbound/use_cases/scan/use_case_test/submission/test.rs | restated | through `scan`: the census of controls a submission answers |
   | `union_rows::union_consumes_both_populations_in_order_with_one_distinct_scope` | src/inbound/use_cases/scan/use_case_test/union_rows/test.rs | restated | through `scan`: union rows of several rules are each answered once |
   | `union_rows::union_preserves_left_source_refusal_and_demands_right_after_empty_left` | src/inbound/use_cases/scan/use_case_test/union_rows/test.rs | restated | through `scan`: union rows of several rules are each answered once |
   | `request::succeeds` | src/inbound/use_cases/scan/use_case_test/request/test.rs | restated | an empty rule set scans a file and answers nothing (main's "An empty request begins and finishes") |
   | `language_source::succeeds` | src/inbound/use_cases/scan/use_case_test/file_analysis/test.rs | restated | the file's language is the one that claims it (`FileLanguage`) |
   | `file_analysis::succeeds` | src/inbound/use_cases/scan/use_case_test/file_analysis/test.rs | restated | the per-file driver's case table |
   | `file_analysis::refuses` | src/inbound/use_cases/scan/use_case_test/file_analysis/test.rs | restated | the per-file driver's case table |
   | `file_analysis::fails` | src/inbound/use_cases/scan/use_case_test/file_analysis/test.rs | restated | the per-file driver's case table |
   | `capture::succeeds` | src/inbound/use_cases/scan/use_case_test/file_analysis/test.rs | restated | captured rows of a file reach its answers |
   | `failure::succeeds` | src/inbound/use_cases/scan/use_case_test/file_analysis/test.rs | restated | a file that cannot be read is still scanned as a host-only file, its rules answered with the failure |
   | `gating::succeeds` | src/inbound/use_cases/scan/use_case_test/file_analysis/test.rs | restated | accepted-syntax rules are skipped on a rejected file with the reason (applicability stays in execute, screen decision 9.5) |
   | `recovery::succeeds` | src/inbound/use_cases/scan/use_case_test/file_analysis/test.rs | restated | a parse with recovery marks the reads it affects as partial |
   | `resident::succeeds` | src/inbound/use_cases/scan/use_case_test/file_analysis/test.rs | restated | nothing of a file stays resident after its scan |
   | `visit::succeeds` | src/inbound/use_cases/scan/use_case_test/file_analysis/test.rs | restated | a file is visited once and every enabled rule answered |
   | `fact_lookup::succeeds` | src/inbound/use_cases/scan/use_case_test/file_pass/test.rs | restated | facts are read only through the per-file lookup (fill on first use behind `PlanInputs::facts`) |
   | `fact_lookup::refuses` | src/inbound/use_cases/scan/use_case_test/file_pass/test.rs | restated | facts are read only through the per-file lookup (fill on first use behind `PlanInputs::facts`) |
   | `file_pass::counters::succeeds` | src/inbound/use_cases/scan/use_case_test/file_pass/test.rs | restated | per-file counts equal the steps run and nodes made (`ScanCounters`) |
   | `file_pass::demand::succeeds` | src/inbound/use_cases/scan/use_case_test/file_pass/test.rs | restated | a relation no running rule reads is not asked for (perf row 12) |
   | `file_pass::lifetimes::succeeds` | src/inbound/use_cases/scan/use_case_test/file_pass/test.rs | restated | rows are released after their last reader in the file |
   | `file_pass::roots::succeeds` | src/inbound/use_cases/scan/use_case_test/file_pass/test.rs | restated | each emitted root is run once per file |
   | `rendering::succeeds` | src/inbound/use_cases/scan/use_case_test/request/test.rs | restated | Exercise execute’s FileResources and renderer with a local provider at N and 4N. Check duplicate, skipped, unsupported and refused rows, immediate emission, untouched tail and zero per-row output allocations. |
   | `succeeds` | src/inbound/use_cases/scan/use_case_test.rs | restated | the scan use case's case table over `ScanUseCaseImpl::<TestEnv>` |
   | `growth::succeeds` | src/inbound/use_cases/scan/use_case_test.rs | restated | per-file work does not grow with the files scanned before it |
   | `runs::succeeds` | src/inbound/use_cases/scan/use_case_test.rs | restated | step runs counted per file equal the steps evaluated |
   | `Scenario: an empty rule set scans a file and runs nothing` | src/inbound/use_cases/scan/acceptance.feature | restated | no rule, no step, no fill |
   | `Scenario: a file without a rule's anchor costs that rule no step` | src/inbound/use_cases/scan/acceptance.feature | restated | the screen's Skip costs the rule nothing |
   | `Scenario: a relation no enabled program reads is never filled` | src/inbound/use_cases/scan/acceptance.feature | restated | fill on first use (perf row 12) |
   | `Scenario: a node whose input is empty in the file is never evaluated` | src/inbound/use_cases/scan/acceptance.feature | restated | known-empty holds through `scan` (perf rows 38, 41) |
   | `Scenario: a table is made on its first read and once, however many programs read it` | src/inbound/use_cases/scan/acceptance.feature | restated | one fill per relation per file, one shared step per file (rows 12, 20) |
   | `Scenario: scan faults the rules reading a partial relation` | src/inbound/use_cases/scan/acceptance.feature | restated | positive rows survive with partials; withhold uncertain negatives and report a refused supplier separately |
   | `a_node_of_the_file_within_its_table_is_no_fault` | src/domain/scanning/service_test.rs | carried | a provider cell is checked against the file (`ProviderFault`, moved verbatim) |
   | `a_node_of_another_file_is_a_fault` | src/domain/scanning/service_test.rs | carried | a provider cell is checked against the file (`ProviderFault`, moved verbatim) |
   | `a_node_past_the_last_position_is_a_fault_and_a_diagnostic_identity_is_not` | src/domain/scanning/service_test.rs | carried | a provider cell is checked against the file (`ProviderFault`, moved verbatim) |
   | `a_span_must_lie_in_the_bytes_of_the_file` | src/domain/scanning/service_test.rs | carried | a provider cell is checked against the file (`ProviderFault`, moved verbatim) |
   | `the_file_column_names_the_file_visited` | src/domain/scanning/service_test.rs | carried | a provider cell is checked against the file (`ProviderFault`, moved verbatim) |
   | `resolving_published_terms_leaves_room_only_for_file_symbols` | src/domain/scanning/file_inputs/value_test.rs | carried | the file's fill on first use: published words, reset after a failed visit, an unadvertised relation is partial never absent, a diagnostic identity is file-local |
   | `reset_reclaims_a_local_population_even_if_the_visit_failed_before_index` | src/domain/scanning/file_inputs/value_test.rs | carried | the file's fill on first use: published words, reset after a failed visit, an unadvertised relation is partial never absent, a diagnostic identity is file-local |
   | `a_relation_the_provider_does_not_advertise_is_recorded_as_unavailable_in_part_never_as_an_absence` | src/domain/scanning/file_inputs/value_test.rs | carried | the file's fill on first use: published words, reset after a failed visit, an unadvertised relation is partial never absent, a diagnostic identity is file-local |
   | `a_diagnostic_identity_is_local_to_its_file_without_a_tree_position` | src/domain/scanning/file_inputs/value_test.rs | carried | the file's fill on first use: published words, reset after a failed visit, an unadvertised relation is partial never absent, a diagnostic identity is file-local |
   | `closed_span_after_an_unlocated_node_places_the_finding` | src/domain/scanning/service_test.rs | carried | locating rows while the tree is lent: a closed span after an unlocated node places the finding |
   | `the_default_shape_makes_rows_that_share_a_key_one` | src/domain/scanning/service_test.rs | carried | `RowKeeping::OnePerKey` makes rows sharing a key one; `EveryRow` keeps every row |
   | `the_rows_shape_keeps_every_row` | src/domain/scanning/service_test.rs | carried | `RowKeeping::OnePerKey` makes rows sharing a key one; `EveryRow` keeps every row |
   | `scan_crosses_the_language_once_per_file` | src/inbound/use_cases/scan/use_case_test/seams/test.rs | new | Register two providers in ordinal order. Scan two files of the second provider with one open, two visits and zero visits to the first. Preserve reader reuse after a file refusal. One visit for runnable bindings across loads, zero for empty or all-refused without project work; preserve the initial refusal even if a walk would fail. Notes-only project work still visits. |
   | `a_relation_is_filled_up_front_or_on_first_read_once` | src/inbound/use_cases/scan/use_case_test/seams/test.rs | new | finding 3, build 139's fill (check_session.rs:1209-1243): with a fixture language whose fills are complete, the relations the screen asks first, a relation the language never answers (`Coverage::Absent`) and a node-table relation are filled before the checks screen, every other read relation on its first read and an unread one never; with fills that are not complete, every demanded relation is filled before the checks screen; in both, each relation is filled whole at most once per file, and a partial read the up-front fill records keeps the checks screen from certifying a rule that reads it |
   | `one_fill_serves_the_screen_and_the_steps_whichever_reads_first` | src/inbound/use_cases/scan/use_case_test/seams/test.rs | new | sheet decision 4 (not on DECISIONS.md): screen first then step, and step first then screen, each fill a relation once [promise 3] |
   | `owner_prepares_each_compatible_group_once` | src/inbound/use_cases/scan/use_case_test/seams/test.rs | new | Give claimed and unclaimed targets distinct places across two loads. Record bind and screen preparation before spread, exactly once per admitted load/target and only for its places. Open two jobs: seed both from the frozen IDs, clone one locator per job, fill only referenced host tables and leave preparation counts unchanged. Reuse each plan's evaluator across files; reuse Common demand and discard Individual demand at file end. |
   | `file_answers_are_the_only_output` | src/inbound/use_cases/scan/use_case_test/seams/test.rs | new | a scan writes only `FileAnswers` and the `CrossFileSink` it is handed (recording fakes); nothing else is touched [promises 1, 6] |
   | `scan_allocates_nothing_per_cell` | tests/allocations.rs | new | NOCOPY 6n: with local CrossingRun and LocalOff, allocations of `scan` equal at N = 1,000, 4,000 and 100,000; findings equal the expected table |
   | `scan_crossings_equal_the_cells_read` | tests/crossings.rs | new | Use local CrossingRun and LocalOff; owned_cell and owned_at are zero; fact_cell + fact_at equals 3*N; cell_reads equals fact_cell. Compare set_calls at 1,000, 4,000 and 100,000. |
   | `replacement_owns_its_worker` | tests/worker.rs | new | A local scan shares its binding count, opens its own job state, reports the selected count, returns enabled outcomes in order and closes after one visit. |
   | `screen_file_cases` | src/domain/scanning/file_inputs/value_test.rs | new | `ryo_screen_test::screen_file_cases!` on `FileInputs`: every promise of `ScreenFile` |
   | `plan_inputs_cases` | src/domain/scanning/file_inputs/value_test.rs | new | `ryo_operators_test::plan_inputs_cases!` on `FileInputs` |
   | `resources_cases` | src/domain/scanning/service_test.rs | new | `ryo_operators_test::resources_cases!` on `FileResources` |
   | `close_returns_the_pool_on_the_worker` | src/domain/scanning/scan_scratch/value_test.rs | new | the scratch is closed on the thread that opened it and gives the store's share back (perf row 37) [promise 4] |
   | `open_fills_only_referenced_host_tables` | src/inbound/use_cases/scan/use_case_test/seams/test.rs | new | Only referenced supplied tables are filled. An unused malformed table is untouched; a used malformed table refuses only dependent bindings in its request. |
   | `clear_drops_every_outcome` | src/domain/scanning/file_answers/value_test.rs | new | `FileAnswers::clear` leaves no outcome of the previous file |
   | `scan_requests_project_reads_once` | src/inbound/use_cases/scan/use_case_test/seams/test.rs | new | Scan with a local ProjectTables mock: distinguish unavailable from known empty; skip suppresses late reads; charge once per successful visit and zero for a slice. |
   | `scan_sends_rows_before_frontiers` | src/inbound/use_cases/scan/use_case_test/seams/test.rs | new | Record scan calls with a local sink. Send each distinct block once before its frontier, preserve all four frontier outcomes and forward only requested notes or manifests. |
   | `open_resolves_host_source_and_propagates_refusal` | src/inbound/use_cases/scan/use_case_test/seams/test.rs | new | Open with two local suppliers sharing a table number. Check the selected supplier, ordered deposited columns and the refusal from a malformed fill. |
   | `file_inputs_lend_consistent_rows` | src/domain/scanning/file_inputs/value_test.rs | restated | Check repeated lends, unknown partials and ordinary and reserved spellings on execute’s FileInputs with local providers. |
   | `capability::succeeds` | src/inbound/use_cases/scan/use_case_test/request/test.rs | restated | recursive producers and roots run through the injected run service; its refusal is the rule's terminal fault (`FileRefusal::Operator`) |
   | `dispatch::succeeds` | src/inbound/use_cases/scan/use_case_test/request/test.rs | restated | a file-valued rule over a hosted schema answers both declared files apart |
   | `succeeds` | src/domain/scanning/service_test.rs | carried | succeeds: its 4 succeeds case rows, unchanged |
   | `a_whole_read_is_of_its_relation_narrowed_by_nothing` | src/domain/completeness/relation_read/value_test.rs | carried | a whole read is of its relation narrowed by nothing |
   | `listing: nothing is optional` | checks (every gate) | new | the built listing equals api.txt, and no public signature has an Option or a defaulted parameter: every input of open, scan and close is always handed [promise 5] |
   | `tastemaker: io-at-boundary` | Tastemaker (pre-commit) | new | the rule on this crate's source: no std::fs, std::net, std::thread, rayon or cache crate is named; file bytes come in through the scan request and cross-file rows leave through CrossFileSink only [promise 6] |
   | `Scenario: written rows are made once for the run` | src/inbound/use_cases/scan/acceptance.feature | restated | written rows are made once per run |
   | `Scenario: a field test compares the field's name` | src/inbound/use_cases/scan/acceptance.feature | restated | a field test compares the field's name |
   | `Scenario: a join that is empty by its keys, though neither input is, runs no candidate` | src/inbound/use_cases/scan/acceptance.feature | restated | a join empty by its keys runs no candidate |
   | `Scenario: a definition asked the same key twice is evaluated once` | src/inbound/use_cases/scan/acceptance.feature | restated | a node asked twice in one file is evaluated once |
   | `Scenario: the file's own tree leaves embedded elements out` | src/inbound/use_cases/scan/acceptance.feature | restated | the file's own tree leaves its embedded elements out |
   | `share_freezes_before_spread` | src/inbound/use_cases/scan/use_case_test/seams/test.rs | new | share freezes one bound preparation per admitted load/target before workers open; all opens seed the same IDs. Count shared work once across shards. |
   | `execute_enters_every_point` | tests/points.rs | new | Drive ScanUseCase with the local PointRecorder. Assert one skipped and one certified Answered event at checks and one productive, empty and refused event at evaluate for the five corresponding fixture bindings. Check every declared point locally and pair every enter with a leave. |
   | `screening_pass_orders_contents_fill_and_checks` | src/domain/screening_pass/service_test.rs | new | Drive ScreeningPassService with a local screen recorder. Assert contents before fill and checks after fill, one fill per relation, skipped rules suppressed, failed candidates evaluated and deferred empties resolved after coverage. |
   | `scan_calls_the_injected_screening_pass_once_per_file` | src/inbound/use_cases/scan/use_case_test.rs | new | a recording `ScreeningPass` fixture swapped in through a test `ScanEnv`: `scan` calls `pass` once per file and runs only the rules it leaves (spec.md section 9, Done when) |
   | `a_rule_that_needs_accepted_syntax_answers_syntax_rejected` | src/inbound/use_cases/scan/use_case_test/seams/test.rs | new | a file whose syntax was rejected: a rule with `SyntaxGate::AcceptedOnly` answers `RuleAnswer::SyntaxRejected` and counts as skipped, a cut rule of that kind sends `CutFrontier::SyntaxRejected`, and an `AnySyntax` rule runs (build 139's `rejected_syntax`, check_session.rs:1161-1168) [promise 1] |
   | `an_unbound_rule_is_refused_in_every_file_of_its_language` | src/inbound/use_cases/scan/use_case_test/seams/test.rs | new | a rule whose `BoundPrograms::reads` answers a `RuleRefusal` answers `FileRefusal::Unbound` with the refusal's `Display` sentence byte for byte in each file of that language, the other rules normally (check_session.rs:1041, :1054-1056) [promise 1] |
   | `notes_and_manifest_go_up_only_when_wanted` | src/inbound/use_cases/scan/use_case_test/seams/test.rs | new | `ProjectNotes::Wanted { manifest: Manifest }` on a claimed file with no rule: `notes(file, language, notes)` and `manifest` are called once; `Unwanted`: neither, and the language is asked for notes only when a rule reads a project relation in the file (check_session.rs:1075-1092, :1115-1124) [promise 1] |
   | `equal_crossings_of_two_cut_rules_share_one_block` | src/inbound/use_cases/scan/use_case_test/seams/test.rs | new | Identical unrestricted registered projections share; restricted coverage, demanded or tree-filtered projections keep distinct blocks. Verify independent base sharing. |
   | `the_screening_pass_is_handed_the_lend` | src/inbound/use_cases/scan/use_case_test/seams/test.rs | new | a recording `ScreeningPass` sees `FileLend::Lent` for a claimed, read file inside the language's callback, and `FileLend::NotLent` for an unclaimed file and for a failed read (check_session.rs:1095, :1637-1639; decision 17) [promise 1] |
   | `a_named_relation_read_in_part_carries_its_reason` | src/inbound/use_cases/scan/use_case_test/seams/test.rs | new | a language that gives a named relation's rows in part: each rule reading it carries `PartialRead { relation: PartialRelation::Named(name), cause: the language's reason }` (build 139's `named_partials`, check_session.rs:1514-1523; decision 21) [promise 1] |
   | `a_store_refusal_of_a_fill_refuses_the_file_s_rules` | src/inbound/use_cases/scan/use_case_test/seams/test.rs | new | Assert invalid column count in R and unequal column lengths in R for both named and catalog fills. Malformed provider cells report language, relation spelling and exact ProviderFault. |
   | `answer_rows_carry_the_words_they_name` | src/inbound/use_cases/scan/use_case_test/seams/test.rs | new | a kept row with a Symbol and a File cell is typed and written once through `FileBuffers::write_answers` (a counting store sees one write per kept row and no second copy, table decision 13), and `RuleAnswer::Rows.words.read()` answers both cells as `AnswerWord::Known`, as build 139's `typed` numbered them into `Layout.words` (answer.rs:268-340; decision 20) [promise 1] |
   | `qualified_job_selects_only_its_bindings` | src/inbound/use_cases/scan/use_case_test/seams/test.rs | new | Only canonical referenced bindings enter share. Open selects the subset for its job by BindingPlace and distinct host/layout addresses. |
   | `a_file_demand_is_made_once_per_selection` | src/inbound/use_cases/scan/use_case_test/seams/test.rs | new | Repeated Common reuses one demand; many unique Individual files leave the worker map size unchanged. |
   | `each_prepared_group_runs_over_its_own_file_buffers` | src/inbound/use_cases/scan/use_case_test/seams/test.rs | new | Two loads for one language have colliding node and word numbers. Distinct graphs have distinct worker buffers and seeded dictionaries; repeated files reuse only their own first-ask records. |
   | `a_walk_failure_or_no_delivery_is_a_scan_error` | src/inbound/use_cases/scan/use_case_test/seams/test.rs | new | note 11: a fixture language whose visit fails answers `ScanError::Walk` with its error, and one that calls back other than once answers `ScanError::NotDelivered` (build 139's check_session.rs:1628, :1637-1645) |
   | `a_refused_project_table_is_a_scan_error` | src/inbound/use_cases/scan/use_case_test/seams/test.rs | new | A delivered file followed by a project refusal retains files_lent, distinct_pairs and literal_positions. All enabled outcomes receive the layout fault. |
   | `an_unread_file_carries_the_read_s_cause` | src/inbound/use_cases/scan/use_case_test/seams/test.rs | new | Missing and present unreadable files retain their original read failures. With failed contents and successful executable metadata, emit executable row. With failed metadata assert filesystem.executable: <rooted path>: <OS text>. |
   | `a_certified_rule_is_published_not_evaluated` | src/inbound/use_cases/scan/use_case_test/seams/test.rs | new | note 11: a rule the checks screen answers with located nodes and no partial read is published from those nodes, counted `certified`, and a counting `Run` sees no `run` for it (build 139's check_session.rs:1290-1307, :1534) |
   | `one_publish_types_scan_and_cross_file_answers` | src/inbound/use_cases/scan/use_case_test/seams/test.rs | new | Call AnswerTable::<S>::publish from local and joined runs with the same configured backend. Publish identical null File/Node subjects under Every and Listed: retain only under Every. Only absent identity becomes NULL when ordinary text spells the same. Admit primitive subjects with empty Listed. Validate and intern losing duplicates before EveryRow/lexicographic OnePerKey. |
   | `two_loads_one_file_two_inventories` | src/inbound/use_cases/scan/use_case_test/seams/test.rs | new | On one file use two same-language loads with colliding node, symbol, host-table and layout-part ordinals. Distinct aliases, independent words and answers, one visit, one fill per active layout and enabled binding order. |
   | `restricted_frame_is_private` | src/inbound/use_cases/scan/use_case_test/seams/test.rs | new | Run unrestricted and partial bindings in both orders; positive rows survive with partials; with_restricted_frame restores the shared results; private empty seeds never leak. A fault discards the shared frame and memo. |
   | `coverage_reused_across_workers_and_calls` | src/inbound/use_cases/scan/use_case_test/seams/test.rs | new | Count one description per admitted rule and slice across workers and repeated calls. |
   | `skipped_emits_prepare_no_answer_layout` | src/inbound/use_cases/scan/use_case_test/seams/test.rs | new | Skip all bound rules and count zero ordinary and certified preparations. Repeated publications reuse each emit layout. |
   | `native_reader_precedence` | src/inbound/use_cases/scan/use_case_test/seams/test.rs | new | Pass a recording Catalog through new. Verify its effective extent and tree reading govern the scan. Compare native and table answers for Nodes, Edges, Places and TokenLinks, reader table for each, with and without token order. |

6. PROFILE
   Locked spec: spec.md section 9; `checks/profiling.py` reads this item.
   `Instruments` has `enter`, `leave`, `outcome` only, so this crate reads no thread CPU: build 139's clock keys it fed
   (`Clock`'s timings, `child_cpu`/`worker_cpu`, `workers_cpu`, the `CHECK_SESSION` clock keys) are
      `ryo_profile::outbound::instruments::adapters::run_counters::adapter::InstrumentsRunCountersAdapter`'
   readings at this crate's points, printed by that adapter as one `CHECK_SESSION clocks` line under build 139's names.
   TAKES INSTRUMENTS: `ScanUseCaseImpl::new`, `ScreeningPassService::new`: each `I:
      ryo_measure::instruments::interface::Instruments` (generic, never dyn), or `E::Instruments` of its environment;
      the edge hands a clone of its adapter (`ryo_measure::InstrumentsOff` in the product and gate images)
   POINTS: `execute.open` (`Open`); `execute.open.host_tables` (`OpenHostTables`); `execute.share` (`Share`);
      `execute.scan` (`Scan`) (per file); `execute.scan.bind` (`ScanBind`); `execute.scan.demand` (`ScanDemand`); `execute.scan.read_parse`
      (`ScanReadParse`); `execute.scan.contents` (`ScanContents`); `execute.scan.fill` (`ScanFill`);
      `execute.scan.checks` (`ScanChecks`); `execute.scan.publish` (`ScanPublish`); `execute.scan.named` (`ScanNamed`);
      `execute.scan.evaluation` (`ScanEvaluation`); `execute.scan.project_tables` (`ScanProjectTables`);
      `execute.rule.frame` (`RuleFrame`); `execute.rule.coverage`
      (`RuleCoverage`); `execute.rule.evaluate` (`RuleEvaluate`); `execute.rule.carry` (`RuleCarry`);
      `execute.carry.gather` (`CarryGather`) (per step); `execute.rule.reachable_partials` (`RuleReachablePartials`);
      `execute.rule.covered_empty` (`RuleCoveredEmpty`); `execute.rule.locate` (`RuleLocate`); `execute.close`
      (`Close`); `execute.open.seeded` (`OpenSeeded`); `execute.open.tree` (`OpenTree`); `execute.scan.clear`
      (`ScanClear`); `execute.scan.next_file` (`ScanNextFile`)
   CLOCKS: each point belongs to a Clock window (`Clock.prepare`: `execute.open`,
      `.scan.bind`, `.scan.demand`; `Clock.read_parse`: `.scan.read_parse`, `.scan.fill`, `.scan.named`; `Clock.screen`:
      `.scan.contents`, `.scan.checks`; `Clock.bound_proofs`: `.scan.checks`; `Clock.evaluate`: `.scan.project_tables`,
      `.scan.next_file` and every `execute.rule.*`), the run-counters key table's source (outbound/profile spec.md 9)
      Use execute.scan.evaluation around all evaluation subpoints. Emit charged before leave at :1611 only;
      discard staged time at :1420. Emit charged at fill :1278 only. Each point still leaves for METER.
      The outer committed evaluation alone posts second; retain the cumulative proof CPU at epoch_complete.
   WHO ENTERS WHICH: `ScanUseCaseImpl` enters every point but the screening pass's, around its calls into the unit
      services;
      `ScreeningPassService` enters `execute.scan.contents`, `.fill`, `.checks`, `.publish`.
      The last four points are the once-per-worker and per-file calls of symbols and tree their locked specs
         assign to the caller.
   NOT MEASURED AT A POINT: each place below is per cell, per row, per element or per token; measured out of process by
      crate
      locate one row: none: per-row
      decode a filled node cell (`file_node`): none: per-cell
      line count of the file (host relation): none: per-element
      the five unit services (`ScanningService`, `CarryingService`, `CrossingOriginsService`, `CompletenessService`,
         `FileRelationsService`): take no adapter; measured at `ScanUseCaseImpl`'s points around them
   OUTCOMES: at each `execute.rule.evaluate` leave the rule's answer is reported with `Instruments::outcome` under the
      names productive, empty and refused. At execute.scan.checks commit separate skipped and certified outcomes.
      Keep all five typed OutcomeName constants in scanning/constants.rs. Record final counters independently.
      A recording kit sees both final names. Tentative screen outcomes stay at their producing screen points.
   SWAPPABLE PARTS: the screening pass: contents screen, fill, checks screen, publication of a verified ExactCandidate
   (M15) -> trait
      `ScreeningPass` (domain/screening_pass/interface.rs), injected through `ScanEnv::ScreeningPass`
   OWNS: P3 (`read_parse`, `first`, `second`: printed by `InstrumentsRunCountersAdapter` from execute's points; execute
      owns the points), P25 (retained answer bytes, row 18), P32 (the `CHECK_SESSION live` counters of item 7), P33
      (`ryo::node_counters`)
   BENCH: benches/performance.rs (divan, harness = false) through the crate's public `new` with the execute-local LocalOff
      for `scan_workers/share`, `scan_workers/open`, `scan_use_case/scan` and `screening_pass/pass`.
      An execute-local reader and its language connection supply ScanInputs metadata. Inject TestEnv::Openers in the
      same ordinal order.
      Its worker calls WorkerFile::visit_with using the concrete fixture reader. Exercise a real share,
      open, scan and pass with successful and refused bound fixture graphs. At N and 4N print ns-per-element,
      ns-per-element-4n and growth-percent. Time with LocalOff; run measurements separately.
   LANDING GATE:
      `execute.scan` and its `execute.scan.*` points (per file): +0.2% instructions or less against build 139 on
         fastapi and dagster, with InstrumentsOff.
      The `execute.rule.*` points (per rule per file, the per-step class): +0.2% instructions or less against build 139
         on fastapi and dagster, with InstrumentsOff.
      `execute.carry.gather` (per carried step): +0.2% instructions or less against build 139 on fastapi and dagster,
         with InstrumentsOff.
      The injected `ScreeningPass::pass` seam (per file, generic, never `dyn`): +0.2% instructions or less against build
         139 on fastapi and dagster, with InstrumentsOff.
   MAY IMPORT: table, tree, symbols, relations, operators, plan, programs, screen, language, corpus, measure
      (idiomatic-sh-ryo-measure); dev: dhat for allocation counts and divan for benchmarks
   DO NOT: time, count or trace anything outside the injected adapter; import ryo_profile; build an adapter or a tool
      inside the crate; put a point inside a per-cell, per-row, per-element or per-token loop; hand the adapter to a
      crate-private service
   DONE WHEN: I5, I6, I7, I8, I9, I10

7. HOLD THE PERFORMANCE
   Live rows 6, 7, 9, 12, 18, 20, 22, 24, 37, 38, 39, 41, 49, 50, 51, 54; at risk 8, 13 (perf-gains.tsv; sheet.md
   section 7).

   | Perf gain it carries (perf row, what it is) | Where it lives in this crate | What in the interface it depends on |
   |---|---|---|
   | 6 three drivers joined (loss; admission half) | nothing here admits or re-shapes a request | `share` takes the admitted loads; `scan` takes `EnabledRules` |
   | 7 file-local rules leave the cross-file phase (dagster 26.13 -> 22.12 s; 1,245 -> 477 MiB) | carrying/: only what the plan's cut says crosses is sent; eligible unrestricted crossings share one packed block | `CrossFileSink::rows` per `CarriedBlock`, `CrossFileSink::frontier` per cut rule (decision 15) |
   | 8 pack lowered once per request (888 -> 586 M instructions), at risk | nothing lowers in `open` or `scan` | `scan` takes rule ordinals into one prepared set |
   | 9 keep switch and parse cache removed (19.00 -> 16.61 s; 1,748 -> 1,479 MiB) | a file's tree, words and bytes are borrowed for one `scan` | no keep flag, no cache in any signature |
   | 12 fill on first use | scanning/file_inputs: up front, between the screens, only what build 139 fills up front (decision 25); every other relation whole on the first read by a step or the screen, once per file | operators' `PlanInputs::fill`, screen's `ScreenFile`, language's `FactSource::fill` |
   | 13 frozen prepared set | Before spread, share binds the admitted WorkerRules and prepares screens once per compatible load and target. | FrozenScan |
   | 18 typed packed answers (peak 1,845 -> 1,510 MiB; answer rows 329 -> 58 MB) | answer_words: each typed row written once through `write_answers(&prepared, rows)`, each typed row written once (table decision 13, store decision 9) (M1) | `RuleAnswer::Rows { rows, words, partial }` |
   | 20 shared plan | One evaluator per worker and compatible plan | BoundPrograms::plan |
   | 22 per-file results | Unrestricted bindings share a file frame. Each restricted binding runs inside FileBuffers::with_restricted_frame; a fault ends the frame and clears request memo. | scan |
   | 24 one provider call per file (dagster 13.18 -> 12.33 s) | `scan` lends the file once; screen, fill and every rule read that lend | `ScanFile`, the language's numbered lend |
   | 37 pools for columns and tables (-14 to -17%) | `open` makes the worker's store from the injected factory, `close` ends it on that worker | `ScanEnv::Stores: StoreFactory`, `ScanScratch::close` |
   | 38 empty-run propagation (Django 16.28 -> 14.34 s) | inside `Run::run`: a stop leaf fills its relation through `PlanInputs::fill`, the relation's one whole fill of the file (operators decision 11) | `ScanEnv::Run` |
   | 39 native reads as columns (django 16.29 -> 13.93 CPU-s) | every read static: store type fixed by the factory, kernels read through `Tables::Reader` and `ColumnRead::at` inlined; a lent Symbol column is translated through the file's `WordMap` by the store, as build 139's word cache (mechanisms.md M13) | `ScanEnv::Run: Run<Store>`, `ScanWorkers::Store`, `ScanScratch::symbols` |
   | 41 known-empty before the step (26.49 -> 18.14 s) | in `run`; `scan` adds no per-step crossing | `ScanEnv::Run` |
   | 49 requirement cache per prepared program | lives in screen's prepared screens; `scan` only reads it | `ScanEnv::PrepareScreens` |
   | 50, 51 file versions shared; absence known from the read | `ScanFile.read` is the corpus's `FileVersion` or `CorpusError`; no disk read here | `ScanFile.read` |
   | 54 `PoolBudget::for_workers` | the store's constructor, not here | `ScanEnv::Stores` |

   Cache Common demands by SelectionNumber. Discard each Individual demand at file end. Measure both checks and nested
   publication once inside the checks window. Counters keep these
   names and meaning: `CHECK_SESSION live` keys `skipped`, `evaluated`, `productive`, `empty`, `refused`,
   `certified_pairs` (`certified`), `distinct_pairs`, `literal_positions`, `visit_projects` per file in `ScanCounters`;
   `bound_proofs` (a `InstrumentsRunCountersAdapter` reading); `requirement_bindings`, `requirement_programs` per worker
   in `ScanScratch::open_counters` (lint prints them). The `ryo::node_counters` event keeps target and fields `runs`,
   `nodes`. How each perf criterion of section 2 is measured:

   | Criterion | Command and workload | Who |
   |---|---|---|
   | G1 per crate and total | I5 prices each of the five workloads, after gate-nocopy.md G1 step 1 traced HEAD | Integrator |
   | G3 allocator calls | `price-malloc-calls.py` over the same traces (gate-nocopy.md G3) | Integrator, gate |
   | G2 peak, bar cells | `window-nine.sh` three passes beside build 139 (gate-outcome.md "Commands") | gate |
   | G4 | `nm --defined-only "$image_dir"/{tm,vec,vec_ts,vec_rust} \| grep -cE 'Crossings\|CountingStore\|dhat'` prints 0 (gate-nocopy.md G4) | Integrator, gate |
   | Row 18 bar | check I9 | Integrator |
   | Landing-gate lines | the G1 traces with `InstrumentsOff`, fastapi and dagster | Integrator |
   | Allocation and crossing tests | `cargo test -p idiomatic-sh-ryo-execute --all-features --test allocations --test crossings --lib` | Integrator |

   The benchmarks that prove it:

   | Benchmark | Proves | Command | Who |
   |---|---|---|---|
   | benches/performance.rs (divan): `scan_workers/share`, `scan_workers/open`, `scan_use_case/scan`, `screening_pass/pass` | each public method alone is no slower and grows no worse than linearly; held by the `performance/execute` Asymptote lock | `cargo bench -p idiomatic-sh-ryo-execute --bench performance -- --sample-count 3`: exits 0, prints ns-per-element, ns-per-element-4n, growth-percent for each bench | Builder compiles it (`--all-targets`); Integrator runs it |
   | the crate's profile | every per-crate measure reports `ryo_execute` | I7 and I8 join build, own bench, actual workload and startup by image; I10 checks actual point receipts | Integrator |
   | allocation tests (`dhat`, N and 4N) | `scan` allocates nothing per cell; crossings equal the cells read; a filled relation is lent | `cargo test -p idiomatic-sh-ryo-execute --all-features --test allocations --test crossings --lib`: passes | Integrator (Builder runs them in the full test run where no stub is reached) |
   | price lines by crate (Callgrind) | exclusive Ir of `ryo_execute::` within +0.2% | check I5: a `CRATE ryo_execute` line and TOTAL within +0.2% (individual only at >=1% reference share), no BREACH | Integrator |
   | lint images `vec`, `vec_ts`, `vec_rust`, `tm` | the measure of "not lost" for every row of item 7; they reach this crate through the SDK only | built by the gate's images.sh: build against the listing unchanged | Integrator, gate |
   | twelve-workload findings | the engine gives build 139's findings | `bash /workspaces/ryo-poc-evidence/next/build/ports/short-check.sh "$REV"`: every step PASS, findings identical | Integrator after the layer, gate |
   | Ruff, Oxlint, Clippy parity | every rule gives the reference linter's answers (execute runs every rule) | `python3 $EVIDENCE/build/one-engine/scripts/three-scores.py "gate$REV"` (benchmarks/brief.md DONE WHEN): prints SCORES ruff 12770 of 13167, oxlint 2644 of 2687, clippy 1015 of 1015 | gate |
   | bar-table windows | the cells of the Success table | `window-nine.sh` (quiet-nine, startup-nine) three passes beside build 139 (benchmarks/brief.md DONE WHEN): every cell at build 139 or better beyond its noise floor | gate |
   | node-counter readers (benchmark `profile_evidence.rs`, local writer) | `ryo::node_counters` keeps `runs`, `nodes` | read through lint's report adapter: target and field names unchanged | Integrator |

8. TASTEMAKER (tm-entries.md)

   | Entry | What it holds |
   |---|---|
   | `crate-execute` | the crate at crates/application/idiomatic-sh-ryo-execute (section 2) |
   | `nu-hex-execute` | nu-hex 0.4.0 with concept 0.2.1 (`domain/scanning`) (section 2) |
   | `internal-package-allowlist` | execute's Cargo.toml, with `idiomatic-sh-ryo-measure` (section 2) |
   | `fact-reads-through-lookup` | facts read only through the per-file lookup (section 3, trunk line 70) |
   | `env-beside-struct` | `ScanEnv` in scan/use_case.rs (5d) |
   | `static-domain-interfaces` | no `dyn` on a domain trait except `&mut dyn TableFill` (5c) |
   | `no-cell-copies`, `test-only-features` | no cell copies; zero Cargo features (6a) |
   | `crate-layers` | screen < execute < project |
   | `use-case-ports` 0.2.0, `no-public-options` 0.3.0 | generic ports admitted; no `Option` in a public signature (section 4) |
   | `service-takes-instruments`, `instruments-composed-at-edge`, `no-local-timing` | measuring through the injected adapter only (section 10b) |
   | `io-at-boundary` | no std::fs, std::net, std::thread, rayon or cache crate named (tests.tsv) |

## 4. Checklist

| Line | This crate's pass condition | How to verify | Who |
|---|---|---|---|
| A1 | api.txt has exactly USE CASES, PORTS, FACTORIES, then NO LONGER PUBLIC | headings USE CASES, PORTS, FACTORIES and NO LONGER PUBLIC | Builder |
| A2 | each use case one trait named like its directory; nothing else public but reachable types | api.txt USE CASES: `ScanUseCase::scan` and its handle `ScanWorkers`, and only the types they reach; `ScreeningPass` sits under PORTS | Builder |
| A3 | each port declared by the crate that uses it | api.txt PORTS: `WholeFileOpeners`, `WholeFileWorker`, `ScreeningPass`, `ProjectTables`, `CrossFileSink`, `HostTables` declared here, used here | Builder |
| A4 | everything an implementer needs for a port is public | B1 in the generated workspace compiles the external fit probes with 0 errors and 0 warnings | Builder |
| A5 | everything else private, with a reason under NO LONGER PUBLIC | api.txt NO LONGER PUBLIC: `ExecutePoint` and the removed items, each with its reason; build `ExecutePoint` `pub(crate)` | Builder |
| A6 | one factory per adapter; only edges call factories | one `new` per impl (`ScanUseCaseImpl::new`, `ScreeningPassService::new`); you call neither; only edges compose them | Builder |
| A7 | built public API equals api.txt line for line | B2 prints nothing | Builder |
| B1 | no `Option` public anywhere | `python3 "$C"/checks/check-plain.py "$C"` prints nothing for application/execute | Builder |
| B2 | no bare primitives in public signatures or fields | `python3 "$C"/checks/check-plain.py "$C"` prints nothing for application/execute | Builder |
| B3 | one definition per concept; every type in exactly one listing | `python3 "$C"/checks/check-types.py "$C"` prints nothing for application/execute | Builder |
| B4 | every enum lists its variants, every struct its fields | B1 in the generated workspace compiles the external fit probes with 0 errors and 0 warnings | Builder |
| B5 | no layout word in a signature | no `Table`, `cols`, `Rc<Table>`, `Vec<u64>`, `Box<[u64]>`, slot, `World`, `Batch` in a signature (api.txt:13-14); the B7 grep | Builder |
| C1 | long-lived dependencies injected once, through `new` | every collaborator through `ScanEnv` and `ScanUseCaseImpl::new` (item 4) | Builder |
| C2 | no use-case or port method takes or returns the worker's store | `python3 "$C"/checks/check-di.py "$C"` prints nothing for application/execute | Builder |
| C3 | methods take only what they act on, plus lent dictionary and writers | `ProjectTables::file_tables` and `HostTables::fill` take the dictionary and writers lent within one call, never kept | Builder |
| C4 | injected types generic; more than three dependencies means one environment trait | form B: one `ScanEnv` with ten collaborators beside the struct in scan/use_case.rs | Builder |
| C5 | `dyn` only where crossed once per call or file, never on a domain trait | whole-file dispatch on WholeFileWorker; other loans are `TableFill`, `FileProject`, `ProjectTables`, `HostTables` (once per call or file); `ScreeningPass` generic | Builder |
| C6 | only edges name concrete implementations | I4 exits 0 (Tastemaker `factory-calls`) | Integrator |
| C7 | a fixture can implement each use case and port in a few lines; a test drives the crate through fakes | The replacement_owns_its_worker test opens its own ScriptedWorker, reports setup counts and writes outcomes itself; tests `scan_calls_the_injected_screening_pass_once_per_file`, the local port interactions and `screening_pass_orders_contents_fill_and_checks` pass | Builder |
| D1 | the crate's spec matches its namespace | nu-hex 0.4.0 (application): tm-entries.md `crate-execute`, `nu-hex-execute` | Builder |
| D2 | every destination path is a concept directory plus a primitive file name | `python3 "$C"/checks/check-files.py "$C"` prints nothing for application/execute | Builder |
| D3 | each concept's behaviour one trait in interface.rs, implemented in service.rs | each concept dir of item 1 has one trait in interface.rs implemented in its service.rs; no I/O | Builder |
| D4 | no file over the length rule; no catch-all names | the five private concepts keep each moved file under the length rule; I4 exits 0 | Integrator |
| D5 | imports only what the directions allow; IMPORTS equals MAY IMPORT | `python3 "$C"/checks/check-graph.py "$C"` prints nothing for application/execute | Builder |
| E1 | no open row in tm-entries.md section 5.15 for the crate | tm-entries.md section 5.15 V1, V15, V31, V56, V57, V77 FIXED; V42 settled by PATTERN.md section 7 | Builder |
| E2 | `crate-<name>` and its spec entry exist in tm-entries.md at the new path | tm-entries.md `crate-execute`, `nu-hex-execute`, and the allowlist with `idiomatic-sh-ryo-measure` | Builder |
| E3 | any rule hard-coding an old path has its new version | tm-entries.md `fact-reads-through-lookup` names crates/application/idiomatic-sh-ryo-execute/src/** | Builder |
| E4 | every new rule the crate relies on is drafted | the rules of item 8 are drafted in tm-entries.md 5c, 5d, 6a, 10b | Builder |
| F1 | every live gain names an item on the listing that keeps it | each live row of item 7 names the listing item that keeps it | Builder |
| F2 | hot data stays in the store: readers borrow, cursors Copy, no owned cell lists | no owned cell list: the B7 grep prints nothing; tests `scan_allocates_nothing_per_cell`, `scan_crossings_equal_the_cells_read` pass | Integrator |
| F3 | allocation and crossing tests listed where the crate touches hot data | tests.tsv rows tests/allocations.rs, tests/crossings.rs, src/domain/scanning/file_inputs/value_test.rs exist and pass | Integrator |
| F4 | the work order names the gate cells, the bar-cell rule, G1 +0.2%, and every expected improvement | section 2: gate cells, the bar-cell rule, G1 +0.2%, gate-outcome.md:471 and :474 | Builder |
| G1 | every benchmark that reaches the crate still builds and measures the same thing | the lint images reach execute through the SDK only; `benches/performance.rs` builds (`--all-targets`) | Builder |
| G2 | stderr keys and tracing events the gate reads are still produced | `ryo::node_counters` (`runs`, `nodes`) and the `CHECK_SESSION live` keys of item 7 still printed by lint from `ScanCounters` and `open_counters` | Integrator |
| H1 | "Owns" is one thing, without "and" | api.txt:6: "one file's scan" | Builder |
| H2 | each perf lever could be changed inside this crate alone | price L19 fill caching and L21 normalized in-place reads separately; tests.tsv:164 proves mandatory L7. L20 keeps screen contents, execute fill, screen checks; L44 is joint. Price buffer-set creation separately from scan.clear | Builder |
| H3 | self-contained tests | The manifest in step 1 uses the eleven ordinary imports. Local doubles exercise the traits execute uses. The checks crates of operators and screen are dev-dependencies that run the traits execute implements. Execute's own test code stays private apart from its checks crate. | Builder |
| H4 | minimal public surface | Compare the sheet’s consumer inventory with api.txt and the build-139 source paths on project, lint and SDK moves rows. | Builder |
| I1 | no open choice; every DONE WHEN line starts with a command | `python3 "$C"/checks/check-workorders.py "$C"` prints nothing for application/execute | Builder |
| I2 | moves.tsv covers every file of the concept, paths and ranges real | `python3 "$C"/checks/coverage.py "$C"` prints nothing for application/execute | Builder |
| I3 | tests.tsv carries every old test or says why; local tests for each port interaction | tests.tsv 202 rows carried, restated or new with reasons; local port-interaction tests (item 5) | Builder |
| I4 | every DONE WHEN command runs as written, its result stated | run each section 5 check as written; each prints its stated result | Builder |
| I5 | the contracts still compile together | B1 in the generated workspace compiles the external fit probes with 0 errors and 0 warnings | Builder |
| J1 | every quoted signature matches the code at its revision | `python3 "$C"/checks/check-quotes.py "$C"` prints nothing for application/execute | Builder |
| J2 | the ledger has no trait without a fate | `python3 "$C"/checks/check-ledger.py "$C"` prints nothing for application/execute | Builder |
| J3 | the spec matches the listing | spec.md section 5 describes `ScanUseCase`, `ScanWorkers::{share, open}`, the ten-collaborator `ScanEnv` and `ScreeningPass` as api.txt does | Builder |
| K1 | the crate's nodes and edges in dataflow.dot match its listing | dataflow.dot: the use case, ports, impls, and `builds` edges for `ScanUseCaseImpl::new` and `ScreeningPassService::new` from the three edges | Builder |
| K2 | checks/dataflow.py passes | `python3 "$C"/checks/dataflow.py "$C"` prints nothing for application/execute | Builder |
| K3 | the composition probe type-checks | `cargo check -p idiomatic-sh-ryo-probe` in the stub workspace, `-D warnings`: 0 errors 0 warnings | Integrator |
| K4 | each fit probe exercises its stated operation | B1 compiles all fit bodies; I2 runs the corresponding behavior cases | Builder |
| L1 | no language concept outside languages/ | `python3 "$C"/checks/leaks.py "$C"` prints nothing for application/execute | Builder |
| L2 | no linter or benchmark rule concept | `python3 "$C"/checks/leaks.py "$C"` prints nothing for application/execute | Builder |
| L3 | every relation, kind and word is declared by a language | `python3 "$C"/checks/leaks.py "$C"` prints nothing for application/execute | Builder |
| L4 | benchmark packs live only under tools/ and languages/*/benchmarks/ | `python3 "$C"/checks/leaks.py "$C"` prints nothing for application/execute | Builder |
| M1 | a new family of semantic relations needs no contract change | relations reach the scan through the catalog and `BoundPrograms::reads`; no relation named in the contract | Builder |
| M2 | nothing assumes a relation is filled by the parser | inputs are filled on first use from whatever source `Programs::input` names (host, project, language) | Builder |
| M3 | repository-wide answers can reach the rules | `CrossFileSink` and `ProjectTables` carry repository-wide answers (api.txt PORTS) | Builder |
| M4 | a whole-program phase before the per-file one could be added | `ScanWorkers::share` is the seam for a whole-program part before the per-file one | Builder |
| M5 | nothing semantic is folded or dropped | partial reads travel with every answer (`PartialRead` in `RuleAnswer`, `CrossFileSink`) | Builder |
| N1 | wall time P1 | I8 prints no MISSING line for it | Integrator |
| N2 | CPU time P2 | I8 prints no MISSING line for it | Integrator |
| N3 | phase clocks P3 under build 139's names | OWNS P3: `read_parse`, `first`, `second` printed by `InstrumentsRunCountersAdapter` at execute's points under build 139's names; compare first, second and read_parse on CHECK_SESSION clocks for matched input; live clocks zero in both arms | Integrator |
| N4 | start-up P4 | n/a: no start-up (profiling.md section 3 gives P4 `n`) | - |
| N5 | warm and one edit P5 | n/a: no warm or edit figure (P5 `n`) | - |
| N6 | CPU samples P6 | I8 requires positive ryo_execute P6-samples on fastapi, attributed stacks and the matching image identity. | Integrator |
| N7 | off-CPU P7 at every point | I8 validates the profile and I10 checks the actual tool receipt for each exercised point | Integrator |
| N8 | call time P8 at every point | I8 validates the profile and I10 checks the actual tool receipt for each exercised point | Integrator |
| N9 | latency distribution P9 | I8 validates the profile and I10 checks the actual tool receipt for each exercised point | Integrator |
| N10 | thread utilisation P11 | n/a: runs no workers of its own (P11 `n`) | - |
| N11 | start-up by crate P12 | I8 prints no MISSING line for it | Integrator |
| N12 | instructions P13; +0.2% G1; `PRICE_BY_CRATE=1` in the brief | I5 prints `CRATE ryo_execute` and TOTAL within +0.2% (individual only at >=1% reference share), no BREACH | Integrator |
| N13 | inclusive instructions and calls P14 | I8 validates the profile and I10 checks the actual tool receipt for each exercised point | Integrator |
| N14 | simulated cache misses P15 | I8 prints no MISSING line for it | Integrator |
| N15 | branch mispredictions P16 | I8 prints no MISSING line for it | Integrator |
| N16 | hardware counters P17 (or `unsupported`) | I8 validates the profile and I10 checks the actual tool receipt for each exercised point | Integrator |
| N17 | peak RSS P18 | I8 prints no MISSING line for it | Integrator |
| N18 | peak heap P19; G2 | I8 prints no MISSING line for it | Integrator |
| N19 | heap at peak by crate P20 | I8 prints no MISSING line for it | Integrator |
| N20 | allocator calls P21; G3 +0.5% | I5 prices all five G3 totals at <= +0.5%; I8 requires crate P21 plus positive calls and allocs at exercised allocating points. | Integrator |
| N21 | allocated bytes P22 | I8 validates the profile and I10 checks the actual tool receipt for each exercised point | Integrator |
| N22 | allocations independent of N P23: an allocation test | tests.tsv `scan_allocates_nothing_per_cell`: with local CrossingRun and LocalOff, allocations of `scan` equal at N = 1,000, 4,000 and 100,000 | Integrator |
| N23 | cell crossings P24: a crossing test | tests.tsv `scan_crossings_equal_the_cells_read`: `owned_cell == 0`, reads in place | Integrator |
| N24 | retained bytes P25 as a DONE WHEN line | I9: retained answer bytes no more than 58,324,039, peak no more than 1,510.0 MiB | Integrator |
| N25 | page faults P26 | I8 prints no MISSING line for it | Integrator |
| N26 | context switches P27 | I8 prints no MISSING line for it | Integrator |
| N27 | CPU migrations P28 | I8 prints no MISSING line for it | Integrator |
| N28 | system calls by crate P29 | I8 prints no MISSING line for it | Integrator |
| N29 | file bytes by crate P30 | I8 prints no MISSING line for it | Integrator |
| N30 | kept-store size P31 | n/a: keeps no records (P31 `n`) | - |
| N31 | session counters P32 keep build 139's names | `ScanCounters` carries `skipped`..`visit_projects`, `open_counters` carries `requirement_bindings`, `requirement_programs` (api.txt); lint's `print_measurement_prints_every_check_session_key` passes | Integrator |
| N32 | node counters P33 | `ScanCounters::{step_runs, nodes_made}` returned per file; lint emits `ryo::node_counters` with `runs`, `nodes` | Integrator |
| N33 | rows in and out P34 at row-making points | I8 validates the profile and I10 checks the actual tool receipt for each exercised point | Integrator |
| N34 | outcomes P35 counted at a point | Record outcome.skipped and outcome.certified separately at execute.scan.checks; outcome.productive, outcome.empty and outcome.refused at evaluate. Each exercised outcome is positive. | Integrator |
| N35 | growth P36: N and 4N | I6 reports both normalized costs and growth-percent against their per-benchmark locks. | Integrator |
| N36 | micro-bench P37 over every public method | I6 runs the four registered share/open/scan/pass operations through the local language fixture at N and 4N. | Integrator |
| N37 | per-rule compile and case times P38 | n/a: compiles no rules | - |
| N38 | binary size by crate P39 | I8 reads P39-binary-bytes by linked image from BUILD_PROFILE only, with a positive linked image size. | Integrator |
| N39 | compile time by crate P40 | I8 reads P40-compile-s for ryo_execute compilation units from BUILD_PROFILE only, with positive times. | Integrator |
| N40 | tool: clock rows per point | I8 validates the profile and I10 checks the actual tool receipt for each exercised point | Integrator |
| N41 | tool: allocations rows per point | I8 validates the profile and I10 checks the actual tool receipt for each exercised point | Integrator |
| N42 | tool: counts; tests.tsv has `<crate>_enters_every_point` | `python3 "$C"/checks/profiling.py static application/execute` prints nothing | Builder |
| N43 | tool: trace span per point | I8 validates the profile and I10 checks the actual tool receipt for each exercised point | Integrator |
| N44 | tool: instructions at the points | I8 validates the profile and I10 checks the actual tool receipt for each exercised point | Integrator |
| N45 | tool: samples markers | I8 validates the profile and I10 checks the actual tool receipt for each exercised point | Integrator |
| N46 | tool: heap row per point | I8 validates the profile and I10 checks the actual tool receipt for each exercised point | Integrator |
| N47 | tool: hardware row per point | I8 validates the profile and I10 checks the actual tool receipt for each exercised point | Integrator |
| N48 | run counters read only through the adapter; 0 under `InstrumentsOff` | the B7 grep for `thread_cpu(`, `cpu_time`, `Instant::now` prints nothing; clock keys print 0 under `InstrumentsOff` | Builder |
| N49 | every crossed constructor takes `I: Instruments`, generic | `python3 "$C"/checks/profiling.py static application/execute` prints nothing | Builder |
| N50 | typed points: `<Crate>Point` and its `From` | `python3 "$C"/checks/profiling.py static application/execute` prints nothing | Builder |
| N51 | no point inside a per-cell/row/element/token loop | `python3 "$C"/checks/profiling.py static application/execute` prints nothing | Builder |
| N52 | every part worth swapping injected through `new` | SWAPPABLE PARTS `ScreeningPass` = spec.md section 9, injected through `ScanEnv::ScreeningPass` | Builder |
| N53 | only edges pick the tools; no clock, counter or span in the crate | `python3 "$C"/checks/profiling.py static application/execute` prints nothing | Builder |
| N54 | zero cost off: G1, G4–G6 | gate-nocopy.md §8 checks plain and planted symbols, clocks, and installation; I5 prints `CRATE ryo_execute` and TOTAL within +0.2% (individual only at >=1% reference share), no BREACH | Integrator |
| N55 | each per-step point has its landing-gate line | `python3 "$C"/checks/profiling.py static application/execute` prints nothing | Builder |
| N56 | the PROFILE block with its labels and DONE WHEN | B8 and check-workorders.py resolve the profile commands; execute I6 through I10 at integration. | Integrator |
| N57 | IMPORTS and MAY IMPORT name `measure` | `python3 "$C"/checks/profiling.py static application/execute` prints nothing | Builder |
| N58 | no withdrawn profiling design on the listing | `python3 "$C"/checks/profiling.py static application/execute` prints nothing | Builder |
| N59 | the crate appears in every per-crate measure | I7 and I8 join the identified build, bench, exercising workload and zero-file evidence and check original raw artifacts. | Integrator |

## 5. Done when

Run the shell blocks in Bash with `set -eu -o pipefail`. Bind C and S to the absolute paths above.
Use the prepared worktree and the matched trace TAG from gate-nocopy.md §8.1. Run I7, I8 and I10 in the same shell.

9. DONE WHEN:

### Builder checks (in your worktree, against the stubs; these finish the bead)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| B1 | the crate compiles with every warning as an error | `RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-execute --all-targets --all-features --offline` | exits 0 with no warning |
| B2 | the public interface equals api.txt | see B2 below | prints nothing (rustdoc JSON of the crate may stand in for the text) |
| B3 | every test that reaches no stub body passes | `cargo test -p idiomatic-sh-ryo-execute --all-features --no-fail-fast` | none ignored; each failing test panics at a stub's `todo!()` (a path under the stub workspace) and build-notes.md lists it by name as STUB-GAP |
| B4 | every tests.tsv test whose destination is a test file of this crate exists | see B4 below | prints nothing |
| B5 | clippy is clean | `cargo clippy -p idiomatic-sh-ryo-execute --all-targets --all-features -- -D warnings` | exits 0 |
| B6 | the release build compiles | `cargo build -p idiomatic-sh-ryo-execute --release` | exits 0 |
| B7 | no disk read, thread, layout word, clock, ledger or bench hook in the crate | see B7 below | prints nothing |
| B8 | the PROFILE item and the listing agree | `python3 $C/checks/profiling.py static application/execute` | prints nothing |
| B9 | the checks crate holds the 13 checks and execute's three `_cases!` calls pass | `cargo test -p idiomatic-sh-ryo-execute-test -- --list` and `cargo test -p idiomatic-sh-ryo-execute --all-features --lib -- plan_inputs_cases resources_cases screen_file_cases` | lists all 13 checks; `plan_inputs_cases!`, `resources_cases!` and `ryo_screen_test::screen_file_cases!` pass for `FileInputs` and `FileResources`; the three execute macros pass for every implementer named in spec 5.5 (their crates' done-when) |

```bash
# B2: list the built crate's public items and compare them with api.txt.
cargo public-api -p idiomatic-sh-ryo-execute -sss > /tmp/ryo_execute.api && \
  python3 $C/checks/listing-diff.py ryo_execute /tmp/ryo_execute.api
# B4: verify every Rust test in its own target using its complete literal identifier.
python3 - "$C/application/execute/tests.tsv" <<'PYTEST'
import pathlib, re, subprocess, sys
from collections import defaultdict
expected = defaultdict(set)
for line in pathlib.Path(sys.argv[1]).read_text().splitlines()[2:]:
    if line.split("\t")[3].endswith(".rs") and "[target " in line:
        target, name = re.search(r"\[target (\w+); test ([\w:]+)\]$", line).groups()
        expected[target].add(name)
for target, names in expected.items():
    args = ["--lib"] if target == "lib" else ["--test", target]
    command = ["cargo", "test", "-p", "idiomatic-sh-ryo-execute", "--all-features", *args, "--", "--list"]
    listed = subprocess.check_output(command, text=True).splitlines()
    missing = names.difference(line[:-6] for line in listed if line.endswith(": test"))
    if missing:
        sys.exit(f"MISSING {target} {sorted(missing)}")
PYTEST
# B7: no std::fs, threads, layout words, clocks, the step ledger or the bench-hooks feature.
if git grep -n -E 'std::fs|std::thread|rayon|Rc<Table>|Vec<Vec<u64>>|Box<\[u64\]>' \
  -- crates/ryo/crates/application/idiomatic-sh-ryo-execute/src; then exit 1; else test "$?" = 1; fi
if git grep -n -E 'thread_cpu\(|cpu_time|Instant::now|VEC_STEP_TIME|Profile\b|bench-hooks' \
  -- crates/ryo/crates/application/idiomatic-sh-ryo-execute; then exit 1; else test "$?" = 1; fi
```

### Integrator checks (bead .26, when the crate joins the integration branch; not yours)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| I1 | the crate imports exactly MAY IMPORT | `cargo tree -p idiomatic-sh-ryo-execute -e normal --depth 1 --prefix none \| sort -u` | lists the crate itself, exactly the 11 Ryo crates of item 1 and rustc-hash |
| I2 | every tests.tsv test passes against the real crates | `cargo test -p idiomatic-sh-ryo-execute --all-features` | passes, no test ignored |
| I3 | the allocation and crossing tests pass | `cargo test -p idiomatic-sh-ryo-execute --all-features --test allocations --test crossings --lib` | passes |
| I4 | Tastemaker passes on the crate | `(cd crates/ryo && tm check crates/application/idiomatic-sh-ryo-execute)` | exits 0 with the tree-built tm |
| I5 | instructions within +0.2% of build 139 (gate G1) | see I5 below | prints a `CRATE ryo_execute` line within +0.2% for each qualifying share and total for all five workloads and no BREACH line (run from the worktree, after gate-nocopy.md G1 step 1 traced this HEAD) |
| I6 | the crate bench runs at N and 4N | `cargo bench -p idiomatic-sh-ryo-execute --bench performance -- --sample-count 3` | exits 0 and prints the three growth measures for each bench |
| I7 | build and bench captures | see I7 below | build image/unit records and the exercising crate benchmark receipts |
| I8 | verify the full matrix | see I8 below | every verifier exits zero on its own workload and the sample checks print true |
| I9 | retained answer bytes and peak hold row 18 (spec decision 5) | see I9 below | exits 0, writes /tmp/ryo_execute-dagster-heap/by-crate.json, and the heap live at the end of the run (P25, retained answer bytes, row 18) is no more than 58,324,039 bytes and the peak no more than 1,510.0 MiB |
| I10 | actual point observations | see I10 below | exactly one passing execute_enters_every_point test, complete tool receipts and silent Off control |

```bash
# I7: build first, then capture each exercise independently.
test -d "$C/benchmarks" || exit 1
set -e
CAP=$(mktemp -d)
benchmark-collector build-profile --out "$CAP/build" || exit $?
BUILD_PROFILE=$CAP/build
CRATE_BENCH=$CAP/bench
benchmark-collector profile crate:ryo_execute --by-crate --observers all --out "$CRATE_BENCH"
# Expect the exercise benchmark's by-crate.json plus original observer receipts.
# I8: join each exercising capture with its own image's startup and the I7 receipts.
for pair in vec:fastapi vec:dagster vec_ts:hono vec_rust:ripgrep tm:root; do
  img=${pair%:*}
  job=${pair#*:}
  WORKLOAD="$CAP/$job"
  ZERO_FILE="$CAP/$job-zero"
  benchmark-collector profile "image:$img" "$job" --by-crate --observers all --out "$WORKLOAD"
  # Exit zero and retain the actual lint stacks and scan/publish result.
  benchmark-collector profile "image:$img" zero-file --by-crate --observers all --out "$ZERO_FILE"
  # Exit zero; P12 comes from this zero-file request, including the empty replay manifest for tm.
  jq -e '.kinds["P6-samples"].ryo_execute | .unit=="samples" and (.value|type=="number" and .>0)' "$WORKLOAD/by-crate.json"
  # Prints true and exits zero.
  python3 "$C/benchmarks/verify.py" matrix-set "$BUILD_PROFILE" "$CRATE_BENCH" "$WORKLOAD" "$ZERO_FILE" ryo_execute
  # Silent exit zero with P39/P40 only from build; missing components or wrong workload fail.
done
# I10: actual scan observations with the real tool kits.
benchmark-collector profile image:vec_metered fastapi --by-crate --observers native --out "$CAP/metered"
# Exit zero with the real meter.txt, live and clocks lines and closed trace.
python3 "$C/benchmarks/verify.py" meter "$CAP/metered"
# Silent exit zero for the five-tool composition.
cargo test -p idiomatic-sh-ryo-execute --release --offline --test points -- execute_enters_every_point --exact > "$CAP/execute-points.log"
grep -Fx 'test execute_enters_every_point ... ok' "$CAP/execute-points.log"
# Exactly one execute test passes; the metered image supplies the separate tool receipts.
# I5: instruction counts by crate on each gate workload, using TAG from gate-nocopy.md G1 paired traces. Expect zero exits, G3 <= +0.5%.
for p in fastapi dagster hono ripgrep root; do
  PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 "$S/price-root-split.py" "$TAG"
  python3 "$S/price-malloc-calls.py" "$TAG" "$p"
done
# I9: the heap observer over the dagster run of the vec image.
benchmark-collector profile image:vec dagster --by-crate --observers heap --out /tmp/ryo_execute-dagster-heap
```

Preserve the original profiling.md §9.2 receipts. The integrator collects the benchmark owner’s point receipts in its
own workspace.
Execute’s points test exercises scan with a local recorder. The metered image supplies the integration measurements.
Use one worker per allocator child, controlled Callgrind with collection initially off, and one perf FIFO per child.
The fixture drives productive, empty, refused, skipped, certified, named, project, carry and unclaimed paths.
Against the declared ExecutePoint inventory require exactly one aggregate per exercised point, ryo_execute and tool.
Reject missing calls, unmatched trace B/E, absent allocation/heap components (live_bytes, live_blocks, peak_bytes and
peak_growth_bytes), or empty controlled Ir and perf samples.
Require raw cycles, instructions, misses and nonzero cycles for IPC on the supported host. Keep the actual PMU refusal
on an unsupported host and repeat on a supported host for acceptance. Require positive calls, nonnegative allocation
counts and bytes, live bytes/blocks and peak growth.
Check positive calls, finite cpu_ns, self_cpu_ns, wall_ns and off_cpu_ns, rows_in and rows_out,
p50 <= p90 <= p99 <= max, paired trace spans by TID, positive controlled Ir,
paired perf enable/disable transitions and matching sample stacks. Off yields identical answers and zero METER rows.
Check all five outcome names against the fixture counts. Reject a missing point/tool row even if other points ran.
Compare first, second and read_parse on CHECK_SESSION clocks against matched reference phases; live clock fields stay zero.

## 6. If the work order is wrong

1. Stop on that item only.
2. Write the exact fix (file, line, replacement text) in C/application/execute/build-notes.md beside this brief.
3. Carry on with the rest. The PM folds the fix into the contracts; never edit them yourself.

## 7. Do not

10. DO NOT:

| Rule |
|---|
| add a public item or change a line of api.txt |
| take a store, a factory or a dictionary as an argument of a method this crate offers, or hand the store out of the scratch (the ports it calls are lent the worker's dictionary and a fill, as the language's `FactSource::fill` is) |
| name a concrete store type |
| put a `dyn` on a domain interface except `&mut dyn TableFill` |
| copy a cell out of the store |
| lower anything; bind, merge or prepare screens in `open`, or scan (share prepares before spread) |
| hand the adapter to a crate-private service |
| time, count or trace anything outside the injected adapter, import ryo_profile, or build an adapter or a tool here |
| put a point inside a per-cell, per-row, per-element or per-token loop |
| read the disk; spawn a thread |
| write project state outside `CrossFileSink` |
| remove a contract |
| carry the executor's own lint table |
| add a Cargo feature, an environment read, or a mode argument |
| use `Option` in a public signature, a bare primitive, or a silenced lint (`#[allow]`, `#[expect]`) |
| touch another crate, the workspace manifest or lock, `main`, CI, or the contracts |

Decisions this page applies (spec.md section 10; DECISIONS.md):

1. Decision 1: `ScanFile` carries identity and bytes, never a lent file; `scan` lends the file through the
   language's numbered lend.
2. Decision 3: project builds the population and lends each file its slice through `ProjectTables`.
3. Decision 6: same-layer imports when acyclic: this crate imports application/screen.
4. Decision 7: main's per-step observer is dropped; per-file counts are kept in `ScanCounters`.
5. Decision 8: one thread-local pool with host buffers and separate buffers per compatible prepared load and target.
6. Project decision 5 (the budget guard): build api.txt's ten `FileRefusal` variants, `OverBudget` among them; a
   withheld input answers `RuleAnswer::Empty` with its partials (ledger L40), so there is no `InputWithheld`.
7. Five crate-private concepts take the moved code over the file-length rule.
8. The worker's dictionary and store writers are lent to `HostTables::fill` and `ProjectTables::file_tables`
   within one call, never kept (decisions 13, 14).
9. Each slot retains its validated fill. Initialize its word map at the first nonempty whole symbol bind.
10. `ProjectTables::file_tables` is unchanged; the population writes its packed blocks into the lent writers.
11. Before spread, share binds the admitted WorkerRules and prepares screens once per compatible load and target. Open
    seeds from the group's frozen dictionary, clones the locator and fills only referenced host tables.
12. Decision 15: the hand-over key: `rows(file, CarriedBlock, S::Packed)` per distinct block, `frontier(file, rule,
    request, CutFrontier)` per cut rule.
13. Decisions 16 to 19: `FileRefusal::Unbound(BindingRefusal)`; `ScreeningPass::pass` takes `FileLend`;
    `ScanFile.project: ProjectNotes`; `ScanEnv::Locate` is `Clone`, one clone per scratch.
14. Answer conversion preserves its text. Width and length errors preserve the relation in Fill.
15. Each pack reborrows transfer numbers from the sink for the current source.
16. Cache Common demands by SelectionNumber. Discard each Individual demand at file end.
17. Decision 25: up front, between the screens, only what build 139 fills up front; the rest on first read.
    Keep screen scratch private to the worker and prepared Screens with their load and target, including unclaimed
    (build 139's `pattern_cache`, check_session.rs:913); `ScreenFile::parse` answers `Recovered` when the lent
    file's syntax is incomplete; `ScanLoad.requirements` is handed unchanged to `prepare_screens`.
18. The edge supplies Catalog, Terms and Openers through new. Share measures preparation. Prepare emit shapes on first publication.
19. Decision 30: one public `AnswerTable::<S>::publish`, called by `scan` and by project's cross-file run once per answer.
