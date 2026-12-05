# Build inbound/lint

BEAD: ryo-fmx3.1.13.23.5.21            WORKTREE: /workspaces/ryo-build/lint
BRANCH: claude/ryo-tree-lint            PR BASE: claude/ryo-tree-project
CRATE: crates/ryo/crates/inbound/idiomatic-sh-ryo-lint  (library ryo_lint)

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.5.21 | this build (the BEAD line above) | open |
| ryo-fmx3.1.13.23.4.171.23 | the spec this build follows (spec.md section 0) | open |
| none yet | any follow-up found while building (one per item in build-notes.md) | none |

## 1. Inputs

The lint crate takes a list of lint requests (rules plus the files to check), runs them all as one job, and hands back
one report or one refusal per request, in request order (`LintUseCase::lint`). The same run answers `query run` as one
finished table (`RowsUseCase::rows`), held to a memory budget. Its callers are the SDK's `Linter` (`lint`), and the
SDK's `query::run` and the command line's `query run` (`rows`). Every collaborator is handed in once through
`LintUseCaseImpl::new(LintPorts<E>)` and `RowsUseCaseImpl::new(RowsPorts<E>)`: the languages, the load, the corpus
factories, the path globs, the kept-run and session-report adapters, the refusal port, the scheduler, and the scan,
receive, cross-file and spread use cases with the `Instruments` adapter as one environment `E: LintEnv`. Today this code
is the SDK's lint folder (a 911-line session file) plus pieces of the executor; it moves behind core's old `LintUseCase`
trait, mechanism unchanged.

Paths used below:

| Name | Path |
|---|---|
| C | /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts |
| $EVIDENCE | /workspaces/ryo-poc-evidence/next |
| $TREE | a checkout of HEAD |
| $IMAGES | the images `build/ports/images.sh` built for HEAD (its `revision` file is HEAD) |
| $REFERENCE_IMAGES | build 139's images (`build/ports/gate-paths.conf`) |

| File | What it gives you |
|---|---|
| spec.md | what the crate is: contract, requirements, behaviour, decisions |
| api.txt | the exact public interface: 243 public lines above NO LONGER PUBLIC (150 USE CASES, 58 PORTS, 35 FACTORIES) |
| moves.tsv | every file or range to move, from where, and how it changes (282 rows) |
| tests.tsv | every test that must pass (237 rows) |
| sheet.md | the evidence: 5b the nine steps of `lint` and `rows`, 5d types, 5j injection, 5t Files, 5df path globs, 7 perf gains, 9 checks, and the closing sections (reconcile, fixes, profiling), which override older lines above them |
| ../../BUILD.md | the shared rules, the stubs (section 3 step 3), the lint settings, the PR stack |
| ../../upgrades.md | The speed upgrades this crate carries are in `upgrades.md` sections 3 and 5; they are part of this build, not later. |

- Read: `api.txt` (the interface you must produce, 243 public lines above NO LONGER PUBLIC), `sheet.md` sections 5b (the
  nine steps of `lint` and `rows`), 5d (types), 5j (injection), 5t (Files), 5df (path globs), 7 (perf gains), 9
  (checks), and the closing sections (reconcile, fixes, profiling), which override older lines above them; `BUILD.md`
  step 3.
- Your dependencies are the generated stubs (BUILD.md section 3 step 3): `git -C
  /workspaces/idiomatic-public-benchmark show 2a207464c:crates/ryo/Cargo.lock > <scratch>/Cargo.lock`, then
  `STUB_LOCK=<scratch>/Cargo.lock python3 "$C"/checks/stub-workspace.py C <out>`. The crate is its own workspace root
  (empty
  `[workspace]`), each Ryo dependency an absolute path into `<out>`, outside crates at build 139's versions, build 139's
  lock beside it, resolved offline.
  Use local mocks in tests and benches. Dependency features exclude fixtures.
- Ryo crates imported (16): table, tree, symbols, relations, operators, ryoql, plan, programs, screen, execute,
  project (package `idiomatic-sh-ryo-cross_file`), language, corpus, cache, scheduler, measure.
- Outside crates: globset, sysinfo, thiserror, tracing (build 139's versions from its lock; `tracing` for the
  `node_counters_event(kit)` adapter's event). Dev:
  cucumber, cargo_metadata, divan, dhat.

Decisions in force (spec.md section 10; DECISIONS.md 17.1 to 17.17): 1 one definition per request word, in its owner
(`RuleId` in plan gains the SDK's non-blank check); 2 `rows` is its own use case, memory given at `new`; 3 the
whole-call memo dropped (the Tastemaker check at one and ten workers held to its floor); 4 (owner D4) a cache is always
handed in. Lint opens once after linking each nonempty runnable subset and publishes after successful open. The six
kept things of spec.md section 7 move as build 139 holds them (open pairs in the session independently of scoped
replay, the rest in the
thread-local session on the owner thread, M19); 5 `OpenUseCase` folded
into lint, `RowSinkPort` to the command line, `FindingCoordinates` to domain/tree (`ryo_tree::Locate`); 6 Django warm
and one edit are gate lines against build 139's own figures, re-measured in the same window (if slower, the sheets
change, not the bar); 7 generic ports, form B; 8 the four unfilled report counts dropped; 9 the report keeps `rows`,
`columns`, `Slot`; 10 one envelope for missing groups; 11 the session keyed by a session number taken at
`new` and released by `Drop for LintUseCaseImpl` through `on_owner`; 12 a store that cannot be read refuses the
request, a failed keep is written to standard error; 13 the versions of files with cross-file rules held until the
cross-file run; 14 `RunError` lives here; 15 (owner D3) a lint load only lowers, `RefusalPort` words a refusal.

## 2. Success criteria

| Criterion | Measure | Pass | Checked by | When |
|---|---|---|---|---|
| Compiles clean | `cargo check --all-targets --all-features` with `-Dwarnings` | exit 0, 0 warnings | Builder (stubs), Integrator (real tree) | bead .21; bead .26 |
| Public interface equals api.txt | `cargo public-api -sss` through `checks/listing-diff.py ryo_lint` | prints nothing (243 public lines: 150 USE CASES, 58 PORTS, 35 FACTORIES) | Builder | bead .21 |
| Every tests.tsv test passes | `cargo test -p idiomatic-sh-ryo-lint` | 178 local test rows covered, zero ignored | Builder and Integrator | bead .21 |
| Checklist A-N | section 4 | every line PASS or `n/a` with its reason | Builder and Integrator, per line | bead .21; bead .26 |
| Findings identical to build 139 | `short-check.sh` 12 workloads; `landing-gate.sh` step 1 | every workload equal to its reference | Integrator | bead .26 |
| G1 instructions, this crate | `PRICE_BY_CRATE=1 price-root-split.py`, CRATE ryo_lint against build 139's mapped functions (sdk lint session + executor ranges, crate map from moves.tsv) | +0.2% on each workload with at least 1% reference share; smaller shares count in total on fastapi, dagster, hono, ripgrep, root (gate-nocopy.md:13) | Integrator | bead .26 |
| G1 instructions, program total | the TOTAL line of the same run | +0.2% or less (gate-nocopy.md:13) | Integrator | bead .26 |
| G3 allocator calls | `price-malloc-calls.py "$tag" "$p"` | no workload more than build 139 +0.5% (gate-nocopy.md:15) | Integrator | bead .26 |
| G2 peak (heap high water) | gate window, `heap1`/`heap10` on every bench | no cell worse than build 139 beyond its NF; one-worker NF is 0.00% (gate-outcome.md:173, 180, 187, 194) | Integrator (gate .27) | bead .27 |
| Bar cell: Django warm rerun | `warm_cpu`, `warm_wall` | <= b139 x (1 + NF); build 139's noise-floor run 85.8 ms (CPU 85.6), NF 6.67% wall / 7.20% CPU (gate-outcome.md:309). K measured 87 ms, inside NF: held at build 139 | Integrator | bead .26, .27 |
| Bar cell: Django one edit | `edit_cpu`, `edit_wall` | <= b139 x (1 + NF); build 139's noise-floor run 2,313.2 ms (CPU 2,280.3), NF 6.05% wall / 5.01% CPU (gate-outcome.md:310) | Integrator | bead .26, .27 |
| Bar cells: warm, one edit, store on the eight benches | `warm_*`, `edit_*`, `store` | <= b139 x (1 + NF) (store: <= b139 + byte gap), each cell's build 139's noise-floor run value and NF in gate-outcome.md:171-226 and 279-419 | Integrator (gate .27) | bead .27 |
| Retained findings, dagster | retained answer rows (perf-gains row 18) | no larger than 58,324,039 bytes (perf-gains.tsv:19) | Integrator | bead .27 |
| Tastemaker check row | replay image's `tm --tm-batch` CPU/wall at one and ten workers | floor only, nothing credited while Tastemaker is pinned (gate-outcome.md:114-134) | Integrator (gate .27) | bead .27 |
| Per-step seam `lint.lint.read` | landing-gate line | +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff | Integrator | bead .26 |
| Expected improvement: K (with outbound/cache) | warm / one edit / store | fastapi 23 ms / 301 ms / 0.84 MB (warm -32.1% vs NF 21.43%: outcome cell); pandas 51 / 389 ms / 2.7 MB (warm -34.2% vs NF 28.35%: outcome cell); Django 87 ms (held) / 475 ms / 2.6 MB (edit -79.47%: outcome cell) (gate-outcome.md:498, 455-465). A cell that does not show it is OWED | Integrator (gate .27) | bead .27 |
| Expected improvement: keys only when the cache keeps (row 10) | +600 M instructions on Root go | shows only on the Tastemaker check after it moves; nothing credited while pinned (gate-outcome.md:503) | none in this build | later |
| Speed upgrades | §§2–3 one admission and one shared plan; §4 frozen set; §5 overlay first | Python start-up, CPU, ten-worker wall and heap | spec section 8 and root Ir | required |

## 3. Steps

1. CREATE THE CRATE

   Cargo.toml (package `idiomatic-sh-ryo-lint`, library `ryo_lint`):
   - `[dependencies]`:
`idiomatic-sh-ryo-{table,tree,symbols,relations,operators,ryoql,plan,programs,screen,execute,cross_file,language,corpus,cache,scheduler,measure}`,
     `globset`, `sysinfo`, `thiserror`, `tracing` (build 139's `=0.1.44`: the `node_counters_event(kit)` adapter emits
     the
     `ryo::node_counters` event behind the session-report port). No `bench-hooks` feature.
   - Cargo features: none.
   - `[dev-dependencies]`: use only the sheet imports with ordinary dependency features. Check real RequestHosts
     text, path and malformed-cell cases with local contract inputs and a local table writer. Include cucumber,
     cargo_metadata, divan and dhat.
   - `[[bench]] name = "performance"`, `harness = false`.

   Source tree (every file named by its primitive; sheet 5t Files):

   ```text
   idiomatic-sh-ryo-lint/
   ├── Cargo.toml                                               # the manifest of this item
   ├── LICENSE                                                  # carried
   ├── src                                                      # the library's source
   │   ├── lib.rs                                               # pub mod inbound; pub mod outbound; mod domain; the flat re-exports of api.txt
   │   ├── cases.rs                                             # #[cfg(test)] mod cases; the shared case runner
   │   ├── cases_test.rs                                        # its own test
   │   ├── inbound.rs                                           # mod lines only
   │   ├── inbound                                              # the use cases the crate offers
   │   │   ├── use_cases.rs                                     # mod lines only
   │   │   └── use_cases                                        # one folder per use case
   │   │       ├── lint.rs                                      # mod lines only
   │   │       ├── lint                                         # the lint use case
   │   │       │   ├── interface.rs                             # LintUseCase
   │   │       │   ├── use_case.rs                              # LintUseCaseImpl, LintPorts, LintEnv
   │   │       │   ├── types.rs                                 # the request, report and point types
   │   │       │   ├── errors.rs                                # LintError
   │   │       │   ├── service.rs                               # the run's steps
   │   │       │   ├── service_test.rs                          # its tests
   │   │       │   ├── use_case_test.rs                         # mod lines for the test groups
   │   │       │   ├── use_case_test                            # the restated test groups
   │   │       │   │   ├── guards                               # a test group
   │   │       │   │   │   └── test.rs                          # main's guard tests, restated
   │   │       │   │   ├── inapplicable_identity                # a test group
   │   │       │   │   │   └── test.rs                          # restated
   │   │       │   │   ├── lifecycle                            # a test group
   │   │       │   │   │   └── test.rs                          # restated
   │   │       │   │   ├── refusals                             # a test group
   │   │       │   │   │   └── test.rs                          # restated
   │   │       │   │   ├── rules                                # a test group
   │   │       │   │   │   └── test.rs                          # restated
   │   │       │   │   ├── runs                                 # a test group
   │   │       │   │   │   └── test.rs                          # restated
   │   │       │   │   └── open                                 # a test group
   │   │       │   │       └── test.rs                          # open's 3 tests, restated
   │   │       │   ├── constants.rs                             # typed point outcomes included in types.rs
   │   │       │   ├── acceptance.feature                       # main's 4 scenario examples
   │   │       │   ├── acceptance.rs                            # their runner
   │   │       │   ├── fixtures.rs                              # mod lines only
   │   │       │   ├── fixtures                                 # the lint fixtures
   │   │       │   │   └── {cache,corpus,engine,given,lifecycle,lookups,measures,operators,runs,scenario,skips,stores,worlds}.rs # private test collaborators
   │   │       │   ├── host_tables.rs                           # mod lines only
   │   │       │   └── host_tables                              # the request's host tables
   │   │       │       └── value.rs                             # RequestHosts, private: execute's HostTables
   │   │       ├── rows.rs                                      # mod lines only
   │   │       └── rows                                         # the rows use case
   │   │           ├── interface.rs                             # RowsUseCase
   │   │           ├── use_case.rs                              # RowsUseCaseImpl, RowsPorts
   │   │           ├── types.rs                                 # the table types
   │   │           ├── errors.rs                                # rows error mapping
   │   │           ├── errors_test.rs                           # heading and lint failures over the six schema cases
   │   │           └── use_case_test.rs                         # private rows behavior and precedence tests
   │   ├── domain.rs                                            # mod admit; mod route; mod decode;
   │   ├── domain                                               # the run's steps
   │   │   ├── {admit,route,decode}.rs                          # mod lines only
   │   │   └── {admit,route,decode}                             # one folder per step: admit, route, decode
   │   │       ├── interface.rs                                 # each step's trait
   │   │       ├── service.rs                                   # each step, 400 lines or fewer
   │   │       ├── service_test.rs                              # its tests
   │   │       └── constants.rs                                 # decode only: an unknown's texts
   │   ├── outbound.rs                                          # memory, load, path_globs, session_report, kept_run, budget
   │   └── outbound                                             # the ports the crate needs, each with its adapters
   │       ├── memory                                           # the memory port
   │       │   ├── interface.rs                                 # MemoryPort
   │       │   ├── types.rs                                     # MemoryBytes, MemoryBudget
   │       │   ├── errors.rs                                    # MemoryError
   │       │   ├── factory.rs                                   # sysinfo(MemoryBudget, kit)
   │       │   ├── adapters.rs                                  # mod lines only
   │       │   ├── adapters                                     # its adapters
   │       │   │   ├── sysinfo.rs                               # mod lines only
   │       │   │   └── sysinfo                                  # the sysinfo adapter
   │       │   │       └── {adapter,adapter_test}.rs            # the sysinfo adapter and its private test
   │       │   ├── fixtures.rs                                  # mod lines only
   │       │   └── fixtures                                     # private test collaborators
   │       │       └── {fake,fake_test}.rs             # the local mock and its tests
   │       ├── load                                             # the load port
   │       │   ├── interface.rs                                 # LoadPort
   │       │   ├── factory.rs                                   # programs(L, kit)
   │       │   ├── adapters.rs                                  # mod lines only
   │       │   ├── adapters                                     # its adapters
   │       │   │   ├── programs.rs                              # mod lines only
   │       │   │   └── programs                                 # the programs adapter
   │       │   │       └── {adapter,adapter_test}.rs            # passes Load::load through; its private test
   │       │   ├── fixtures.rs                                  # mod lines only
   │       │   └── fixtures                                     # private test collaborators
   │       │       └── fake.rs                       # the local test mock
   │       ├── path_globs                                       # the path globs
   │       │   ├── interface.rs                                 # PathGlobsPort
   │       │   ├── types.rs                                     # Glob, PathGlobs, ListedNumber
   │       │   ├── errors.rs                                    # PathGlobsError
   │       │   ├── schemas.rs                                   # GlobSchema and TryFrom<GlobSchema> for Glob
   │       │   ├── schemas_test.rs                              # its tests
   │       │   ├── factory.rs                                   # globset(kit)
   │       │   ├── adapters.rs                                  # mod lines only
   │       │   ├── adapters                                     # its adapters
   │       │   │   ├── globset.rs                               # mod lines only
   │       │   │   └── globset                                  # the globset adapter
   │       │   │       └── {adapter,adapter_test}.rs            # build 139's PathFilter; its private test
   │       │   ├── fixtures.rs                                  # mod lines only
   │       │   └── fixtures                                     # private test collaborators
   │       │       └── {fake,fake_test}.rs             # the local mock and its tests
   │       ├── session_report                                   # the session-report port
   │       │   ├── interface.rs                                 # SessionReportPort
   │       │   ├── types.rs                                     # RoundTally
   │       │   ├── factory.rs                                   # off, check_session_line, node_counters_event
   │       │   ├── adapters.rs                                  # mod lines only
   │       │   ├── adapters                                     # its adapters
   │       │   │   ├── {off,check_session_line,node_counters_event}.rs # mod lines only
   │       │   │   └── {off,check_session_line,node_counters_event} # one folder per adapter
   │       │   │       └── adapter.rs                           # the three adapters
   │       │   ├── fixtures.rs                                  # mod lines only
   │       │   └── fixtures                                     # its recording fake
   │       │       └── fake.rs                                  # RecordingSessionReport
   │       ├── kept_run                                         # the kept-run port
   │       │   ├── interface.rs                                 # KeptRunPort
   │       │   ├── types.rs                                     # ScopeInputs, deferred scope producer
   │       │   ├── factory.rs                                   # off, cached(C, kit)
   │       │   ├── adapters.rs                                  # mod lines only
   │       │   └── adapters                                     # its adapters
   │       │       ├── {off,cached}.rs                          # mod lines only
   │       │       └── {off,cached}                             # one folder per adapter
   │       │           └── adapter.rs                           # the two adapters
   │       └── budget                                           # project's rule budget for rows
   │           ├── factory.rs                                   # resident_memory(M, captured_budget, kit)
   │           ├── adapters.rs                                  # mod lines only
   │           └── adapters                                     # its adapter
   │               ├── resident_memory.rs                       # mod lines only
   │               └── resident_memory                          # the resident-memory adapter
   │                   └── adapter.rs                           # project's RuleBudget over the memory port
   ├── tests                                                    # integration tests
   │   ├── allocation.rs                                        # the whole-path allocation test, restored
   │   ├── bdd.rs                                               # the scenario runner
   │   ├── points.rs                                            # lint_enters_every_point
   │   ├── measurement.rs                                       # the session-report keys
   │   └── fixtures                                             # the operator cases
   │       └── operators                                        # one folder per operator
   │           └── <30 operators>                               # one case
   │               └── {expected.rs,input.ryoql}                # one case per operator
   └── benches                                                  # the PROFILE bench
       ├── performance.rs                                       # the divan main
       └── performance                                          # one folder per measured use case
           └── lint                                             # the lint bench
               └── bench.rs                                     # lint/lint and rows/rows at N and 4N
   ```

   Module files `<dir>.rs` hold only `mod` lines. Each test group has a `fixtures.rs` where tests.tsv lists one.

   Lint is a contract crate. Build its checks crate `crates/inbound/idiomatic-sh-ryo-lint-test` (library
   `ryo_lint_test`, `publish = false`, depends on `idiomatic-sh-ryo-lint` only) with one
   `<trait_snake>_cases!(<make>)` macro per trait and the promises table of spec 5.5. Lint's own dev-dependencies add
   `idiomatic-sh-ryo-execute-test` and `idiomatic-sh-ryo-language-test`, named in `[dev-dependencies]` only and not on
   the `IMPORTS:` line, with the two calls spec 5.5 names.

2. MOVE THE CODE (moves.tsv, 280 rows)

   Counts by kind: rewritten 99, path-only 71, signature 12, restored-main 40, left-behind 56, new 2 = 280. Revisions:
   `2a207464c` is build 139, `f4ae3bd802` is main. `sdk/` = `crates/ryo/crates/sdk/src/resources/linter/lint/`.

   | Destination concept | Source -> destination | Kind | What changes |
   |---|---|---|---|
   | crate root (5 rows) | new -> Cargo.toml, src/lib.rs, src/inbound.rs, src/outbound.rs, src/domain.rs | rewritten | as item 1 |
   | crate root (2) | 2a207464c core/src/cases.rs, core/LICENSE -> same names | path-only | none |
   | inbound/use_cases (2) | 2a207464c core/src/inbound/use_cases.rs:5 -> use_cases.rs; sdk lint.rs (moved by edges/sdk) -> use_cases/lint.rs | rewritten | `pub mod lint; pub mod rows;`; module file |
   | use_cases/lint: interface, types, errors, measure (4) | 2a207464c core lint/interface.rs -> interface.rs; sdk types.rs:53-70,86-127,169-345 -> types.rs; sdk errors.rs -> errors.rs; sdk session/measure.rs -> service.rs | signature | `LintUseCase::lint` alone (rows is its own use case); request and report types field for field (5d), words of other crates taken from their owner; `LintError`'s 16 variants; measure.rs's CHECK_SESSION keys go to `CheckSessionLineAdapter` (no static, no bench-hooks; F1) |
   | use_cases/lint: the body (4) | 2a207464c sdk session/entry.rs -> use_case.rs; sdk session.rs -> service.rs; executor check_session.rs:726-839 -> service.rs; sdk entry_test.rs -> use_case_test.rs | rewritten | `LintUseCaseImpl<E: LintEnv>` with `LintPorts`, `LintEnv` beside it; sheet 5b steps 1-9 over the handed-in ports; the thread-local `SESSIONS` kept, reached through `SchedulerPort::on_owner` (M19); no `Batch`; both admissions as build 139 (`admit` and `epoch`, entry.rs:374-520; programs' `load` admits again, M48); `natives`; grouping a path across corpus values by identity, one `stat` per member (rows 50, 51); N requests give N results in order (row 17) |
   | use_cases/lint: host tables (1) | 2a207464c executor check_session/hosted.rs:56-134 -> lint/host_tables/value.rs | rewritten | `bind_tables` and its admission checks become private `RequestHosts`, implementing execute's `HostTables` per request |
   | use_cases/lint: new files (3) | new -> service_test.rs, fixtures/cache.rs, fixtures/corpus.rs | rewritten | private helpers' rows; recording fakes of `ryo_cache`'s `CachePort` and `ryo_corpus`'s `CorpusPort` (count calls for the row 6/14/19 seam tests) |
   | use_cases/lint: main's tests and fixtures (35) | f4ae3bd802 core lint use_case_test.rs, use_case_test/{guards,inapplicable_identity,lifecycle,refusals,rules,runs}/**, acceptance.{feature,rs}, fixtures.rs, fixtures/*.rs (14); core open/{acceptance.feature, acceptance.rs, use_case.rs, use_case_test.rs} -> lint/** | restored-main | restated over fakes of the handed-in ports (LintEnv test environment); open folds into lint (decision 5): its catalog check in lint/service.rs, its budget check in rows, its 3 tests in use_case_test/open/test.rs |
   | use_cases/rows (7) | 2a207464c sdk rows.rs -> rows/use_case.rs; sdk query/run/types.rs -> rows/types.rs (signature); core lint/constants.rs -> rows/types.rs; new -> rows.rs, rows/interface.rs, rows/use_case_test.rs | rewritten (5), signature (1) | `RowsUseCaseImpl<E>` with `RowsPorts { disk, instruments, headings, lint, memory }`, memory checked before the first scan and after (`TooLarge`, `MemoryBudgetExceeded`); `DEFAULT_LIMIT` becomes `RowLimit::DEFAULT` (20) |
   | domain/admit (6) | 2a207464c sdk session/entry.rs:477-725, session/sdk_request.rs, session/modules.rs -> admit/service.rs; new -> admit.rs, admit/interface.rs, admit/service_test.rs | rewritten | one `pub(crate)` trait `Admit`: a request's checks that need no file, parameter conversion to programs' `PlanConstant`, observation bindings, one `LoadGroups` per call; no I/O |
   | domain/decode (7) | 2a207464c sdk session/entry.rs:726-911, walk.rs:114-124, sdk query/run/entry.rs:20-106, executor check_session.rs:231-245 -> decode/service.rs; new -> decode.rs, decode/interface.rs, decode/service_test.rs | rewritten | `Decode`: the store's answer rows decoded after the jobs (M1, M2), report split per request, unread files named, `query run`'s table; `ReportSelection` becomes plain code |
   | domain/route (6) | 2a207464c executor check_session/report_slots.rs:1-66,68-167, worker.rs:28-53, worker.rs:108-133 -> route/service.rs; new -> route.rs, route/interface.rs, route/service_test.rs | rewritten | `Route`: request-and-rule to `RuleOrdinal`, per-version request lists, sharding by length times distinct bindings, both at least one, saturating |
   | outbound/memory (14) | core memory adapter, errors, fixtures and module files | 3 module moves path-only, 2 signature, 8 rewritten, 1 restored-main | Rewrite sysinfo, memory errors and fixtures with MemoryBytes::from, NonZeroU64::get and ReadFailure; preserve Display. |
   | outbound/load (10) | new -> load.rs, interface.rs, factory.rs, adapters.rs, adapters/programs.rs, adapters/programs/{adapter,adapter_test}.rs, fixtures.rs, fixtures/fake.rs | rewritten | `LoadPort`, one adapter calling `ryo_programs::Load::load`, a local recording mock and direct adapter tests |
   | outbound/session_report (13) | new -> session_report.rs, interface.rs, types.rs, factory.rs, adapters.rs, adapters/{off,check_session_line,node_counters_event}.rs and their adapter.rs, fixtures.rs, fixtures/fake.rs | rewritten | F1, F3: `SessionReportPort::round(&RoundTally)` once per completed nonempty epoch; `off` drops the tally; `CheckSessionLineAdapter` sums rounds and `write` prints build 139's lines (print_measurement's body, no static); `NodeCountersEventAdapter` emits `ryo::node_counters` (entry.rs:405, out of decode); `RecordingSessionReport` |
   | outbound/kept_run (9) | new -> kept_run.rs, interface.rs, types.rs, factory.rs, adapters.rs, adapters/{off,cached}.rs and their adapter.rs | rewritten | F4: `KeptRunPort { lookup, keep }`, `ScopeInputs`, `deferred scope producer`; `off` makes no key and reads nothing; `KeptRunCachedAdapter<C>` is the use case's step 2 and keep moved whole |
   | outbound/budget (5) | new -> budget.rs, factory.rs, adapters.rs, adapters/resident_memory.rs, adapters/resident_memory/adapter.rs | rewritten | F6: `resident_memory(M, captured_budget, kit) -> impl RuleBudget`; compare resident bytes to captured budget; return ToolMessage on read failure, main's `within(..)` |
   | outbound/path_globs (15) | f4ae3bd802 execution outbound/matching{.rs,/interface.rs} -> path_globs{.rs,/interface.rs} (rewritten); matching/factory.rs -> factory.rs (signature); matching/adapters.rs, adapters/globset.rs (path-only); matching/fixtures.rs, fixtures/fake.rs, fixtures/fake_test.rs (restored-main); matching case inputs -> globset/adapter_test.rs; 2a207464c sdk session/call_cache.rs:13-114,161-215 -> adapters/globset/adapter.rs (rewritten); f4ae3bd802 adapters/globset/adapter.rs (rewritten, folded in); adapter_test.rs (signature); new errors.rs (rewritten); 2a207464c sdk schemas.rs:19-27,40-54 -> schemas.rs (signature); sdk types.rs:36-49 -> types.rs (signature) | rewritten 5, signature 5, path-only 2, restored-main 3 | `PathGlobsPort { compile, parse, select }`; `factory::globset(kit)`; build 139's fast `PathFilter` (literals probe the sorted listing, prefixed patterns search ranges; row 55) is the adapter; `MatchingFake` renamed `PathGlobsFake`; `TryFrom<GlobSchema> for Glob` in schemas.rs; `PathGlobsError { Refused { glob, reason } }` |
   | tests (2) | f4ae3bd802 core/tests/allocation.rs -> tests/allocation.rs (restored-main); 2a207464c core/tests/bdd.rs -> tests/bdd.rs (rewritten) | restored-main, rewritten | whole-path allocation test restated on `LintUseCaseImpl` (lint-allocation-test); bdd runner with lint's module only |
   | tests/fixtures/operators (60) | 2a207464c core/tests/fixtures/operators/<op>/{expected.rs, input.ryoql}, 30 operators -> same | path-only | the per-operator cases the restored `fixtures/operators.rs` reads |
   | Tastemaker rules (3) | 2a207464c crates/ryo/tastemaker/rules/{derived-view-acquisition, program-implementation-boundary, runtime-authority}/** -> same | path-only | none |
   | benches (2) | new -> benches/performance.rs, benches/performance/lint/bench.rs | new | divan main; `lint/lint` and `rows/rows` over the fake language through `new` with `LocalNoop` |

   LEFT BEHIND (56 rows; take nothing from them):

   | Source | Why |
   |---|---|
   | new: the 10 `src/outbound/screens` rows (screens.rs, interface, factory, adapters, adapter, adapter_test, fixtures, fake, contract) | not built: `ScreensPort` is gone (M14); execute prepares the screens once per target at `open` |
   | f4ae3bd802 core lint use_case_test/project_budget{.rs, /fixtures.rs, /test.rs} | the 6 rows go to project's budget guard |
   | f4ae3bd802 core open/{interface,types,errors}.rs | OpenUseCase folds into lint (decision 5) |
   | f4ae3bd802 core lint/use_case.rs, lint/service.rs | main's old-engine implementation; the body is build 139's session |
   | 2a207464c core lint/types.rs, lint/errors.rs, lint.rs | core's dead second type family, deleted with core |
   | 2a207464c sdk composition.rs:68-80, entry.rs:1-17,82-91, executor.rs, schemas.rs:1-16,18,28,39,55-59, types.rs:22-35,50-51, walk.rs:1-63 (listing), 64-113 (SDK skip), walk_test.rs | edges/sdk (composition, `Linter::new`/`lint`), plan (`RuleId`), corpus (walk, inventory); the linked-executor pointer is replaced by injection |
   | 2a207464c core outbound/row_sink/fixtures{.rs,/contract.rs,/fake.rs} | RowSinkPort goes to edges/cli |
   | 2a207464c core README.md, application.rs, inbound.rs, lib.rs, outbound.rs | core's crate shell, not carried |
   | 2a207464c values domain/rule_requests{.rs,/errors.rs,/service.rs,/types.rs}, run_metadata{.rs,/service.rs,/types.rs} | one definition per request word in its owner (decision 1) |
   | 2a207464c values domain/runs/types.rs 13 ranges (25-36 ... 193-214) | each type defined anew by its owner's listing or read by nobody (moves.tsv rows name each) |

3. MATCH THE INTERFACE (api.txt, 243 public lines)

   | Group | Count | What |
   |---|---|---|
   | USE CASES | 150 | `LintUseCase::lint(Vec<LintRequest>) -> Vec<Result<LintReport, LintError>>`; `RowsUseCase::rows(RunRequest) -> Result<RunReport, RunError>`; request words (`LintRequest`, `Rule`, `Corpus { Given, Disk }`, `CaseSource`, `HostRelation`, `HostRow`, `ObservationBinding`, `ProducerSelection`, `ParameterValue`, `Parameter*`, `RuleApplicability`, `SourceLanguage`, `FlagState`, `SourceText`, `Glob`, `GlobSchema`, `RunRequest`, `RowLimit` + `RowLimit::DEFAULT`); report words (`LintReport`, `Finding`, `FindingKey`, `FindingColumn`, `Slot`, `Cell`, `Unread`, `Unreadable`, `Unknown`, `Skipped`, `SkipReason`, `RunReport`, `Heading`, `Row`, `Message`, `ReadFailure`, `Host*`); `LintError` (16 variants), `Port`; `RunError` (7 variants)  |
   | PORTS | 58 | `QueryHeadingsPort::headings`, `KeptCall`, `MemoryPort { budget, resident_bytes }`, `SessionReportPort::round(&RoundTally)`, `KeptRunPort { lookup() -> Result<Box<dyn KeptCall>, CacheError>, keep(call, changed) }` with `KeptLookup`, `ScopeInputs`, `RequestInputs`, a lazy publication producer keyed by saved slot, `RefusalPort::refusal` + `Refusal`, `LoadPort::load`, `PathGlobsPort { compile, parse, select }` + `PathGlobs`, `ListedNumber`, `PathGlobsError`, `GlobRefusal`, `MemoryBytes`, `MemoryError` |
   | FACTORIES | 35 | `memory::factory::sysinfo(MemoryBudget, kit)`; `session_report::factory::{off, check_session_line, node_counters_event}` and `CheckSessionLineAdapter::write`; `kept_run::factory::{off, cached(C, kit)}`; `budget::factory::resident_memory(M, captured_budget, kit)`; `load::factory::programs(L, kit)`; `path_globs::factory::globset(kit)`; `LintPorts<E>`, `LintUseCaseImpl<E: LintEnv>::new` and its `Drop`, `LintEnv { Scan, Receive, CrossFile, Spread, Instruments }`, `RowsPorts<E>`, `RowsUseCaseImpl<E>::new`; `MemoryBudget { Bytes, Machine }` |

   Derives are written once as `[derives: ..]` on a type's line; derive-generated impls are not compared (A7). Must NOT
   be public (NO LONGER PUBLIC, 73 lines): `print_measurement` (replaced by the session-report adapter), `LintRound`,
   `LintEnv::Profile`, lint's own `PopulationPort`, `CachePort`, `CorpusPort`, `ScreensPort` and their factories, the
   `domain/{admit,route,decode}` traits and services, `RequestHosts`, core's and the old SDK's lint items. The edges
   hold `Box<dyn LintUseCase>` and `Box<dyn RowsUseCase>`, both `Send + Sync` (a compile-time check).

4. WIRE ITS DEPENDENCIES

   a) Constructors and factories

   | Constructor / factory | What it is handed | Who calls it |
   |---|---|---|
   | `LintUseCaseImpl::new(LintPorts<E>)` | `languages: Arc<dyn LanguagePort>`, `load: Arc<dyn LoadPort>`, `population: Arc<dyn ProjectPopulationUseCase<S, E::Instruments>>` (S the scan's store), `scan: E::Scan`, `receive: E::Receive`, `cross_file: E::CrossFile`, concrete disk and given corpus factories, ordered scope_languages (the corpus's own port), `globs: Arc<dyn PathGlobsPort>`, `kept_run: Arc<dyn KeptRunPort>`, `session_report: Arc<dyn SessionReportPort>`, `refusal: Arc<dyn RefusalPort>`, `scheduler: Arc<dyn SchedulerPort>`, `spread: E::Spread`, `workers: WorkerCount`, `instruments: E::Instruments` | edges/sdk (`Linter::new`, `Linter::instrumented`), edges/cli, the lint images through the SDK |
   | `RowsUseCaseImpl::new(RowsPorts<E>)` | `disk: walked-corpus factory`, `instruments: E::Instruments`, `lint: captured-budget factory`, `headings: Arc<dyn QueryHeadingsPort>`, `memory: Arc<dyn MemoryPort>` | edges/sdk `query::run`, edges/cli `query run`, one per call; rows maps the first heading refusal by input ordinal and later lint failures internally; both edges forward RunError |
   | `memory::factory::sysinfo(MemoryBudget, kit)` | the budget | the edges (rows) |
   | `load::factory::programs(L: ryo_programs::Load, kit)` | programs' load service | the edges |
   | `path_globs::factory::globset(kit)` | the kit | the edges |
   | `session_report::factory::{off, check_session_line, node_counters_event}` | the kit | `off`: product, `query::run`, Tastemaker; `check_session_line`: the lint images; `node_counters_event`: tools/benchmark's local engine adapter |
   | `kept_run::factory::{off, cached(C: CachePort, kit)}` | the cache's port (`memory` or `file`) | the SDK's `cache::off()` (a one-call process), `cache::memory()` (`cached(memory, kit)`, a linter called again) and `cache::at(path)` (`cached(file, kit)`); the command line's `query run` and `query validate` compose `off(kit)` (owner D4) |
   | `budget::factory::resident_memory(M: MemoryPort, captured_budget: MemoryBytes, kit)` | the kit and memory port, as project's `RuleBudget` | the rows composition |

   `E: LintEnv` is the one environment (form B): `Scan`, `Receive`, `CrossFile`, `Spread` generic, never `dyn` (a `dyn`
   per cell read costs about +0.7% on dagster, perf row 39). `dyn` only on ports crossed once per call, request or job.

   b) Never built or reached for by lint itself: a store or store factory (the scan and cross-file use cases open worker
   stores from their injected factory: `scan.share(inputs)` once per call, `scan.open(&shared, share, JobRules(..))` per
   job), a scheduler or thread pool, a clock or allocator counter, a cache, a corpus, another crate's service, a global
   or static (the `MEASURED` static goes), an `Instruments` adapter. No method takes or returns a store (check-di.py).
   The thread-local session (M19) and its session counter are build 139's mechanism (`SESSIONS`, `NEXT_SESSION`),
   reached on the owner thread through the injected `SchedulerPort`; `Drop for LintUseCaseImpl` releases the session
   there.

   c) No config flags. No Cargo features; no environment read; no mode or boolean argument
   that picks an algorithm; no cfg switch. Build 139's flags in this code and what replaced them (spec.md section 9):

   | Flag at build 139 | Replaced by |
   |---|---|
   | F1 `bench-hooks` feature, `print_measurement()`, `static MEASURED` | `SessionReportPort` + `RoundTally`; adapters `off(kit)`, `check_session_line(kit)` (writes `UNANSWERED`, `ADMISSION_EPOCH`, `TM_ROUND_COUNTS`, `CHECK_SESSION live`, build 139's keys and order) |
   | F3 the `ryo::node_counters` event emitted unconditionally | `node_counters_event(kit)` adapter of `SessionReportPort` (`RoundTally` carries `step_runs`, `nodes_made`) |
   | F4 `CachePort::keeps()` / `CacheKeeping` branch; store selection | `KeptRunPort` with `off(kit)` (no key made, no read) and `cached(C, kit)` over `memory` or `file`; lint opens after linking a nonempty runnable batch and publishes after successful open and never branches on the adapter (owner D4) |
   | F6 main ordinary/service.rs:34 closed memory guard | `budget::factory::resident_memory(M, captured_budget, kit)` as project's `RuleBudget` (rows); `UnboundedBudget` (lint) |
   | F7 the whole-call memo (`completed_calls`) | not built (decision 3); if it returns it is an injected `CallMemoPort`, never conditioned on `Corpus::Given` |

   Swappable parts it takes instead: path selection (`PathGlobsPort`), the kept run, the session report, the load, the
   scan, receive and cross-file use cases, the refusal call, the scheduler (and the owner-thread session through it).

5. WRITE THE TESTS (tests.tsv, 181 rows)

   Lint owns 118 restated, 13 carried and 48 new rows, including one benchmark. Two dropped rows record
   the disposition of the screens port. The remaining 178 rows exercise lint with local collaborators.

   | What it proves | File | Tests |
   |---|---|---|
   | lint scenarios (BDD) | lint/acceptance.feature | lint succeeds, lint refuses, open succeeds, open refuses |
   | the call's seams (N in, N out, one load, cache after linking, nested jobs on a lint-local SchedulerPort mock, host rows, shares, keep, decode, events) | lint/use_case_test.rs (45) | finding_carries_its_line_and_character, language_project_is_not_called_when_no_rule_reads_what_it_writes, unchanged_files_are_not_revisited, changed_file_is_visited_again, deleted_file_drops_its_findings, a_removed_file_leaves_no_unknown_or_skip_behind_in_any_store, changed_rule_is_evaluated_again, a_changed_configuration_above_the_root_makes_the_project_rules_again, a_changed_manifest_makes_the_project_rules_again, a_kind_no_linked_language_has_is_refused_before_a_file_is_read, the_linked_executor_answers_lists_and_a_dropped_linter_closes_its_session, one_call_loads_once_for_requests_sharing_rules, screens_are_prepared_once_per_language_before_jobs, a_full_cache_hit_calls_neither_load_nor_scan, lint_inside_a_scheduler_job_does_not_deadlock, box_dyn_lint_use_case_is_send_and_sync, a_file_listed_by_two_requests_with_different_host_rows_answers_each_with_its_own, a_file_listed_by_two_requests_without_host_rows_is_scanned_once, two_files_on_ten_workers_open_two_stores_with_a_share_of_two, a_warm_call_with_one_edit_reads_every_file_once, a_cold_call_over_a_keeping_cache_reads_each_file_once, everything_kept_is_on_disk_when_lint_returns, node_counters_event_has_the_tip_fields, findings_decode_with_no_owned_cell_copy, shared_selection_resolves_overlaps_duplicates_and_new_rounds, a_refused_request_does_not_stop_the_others, two_callers_on_one_linter_run_side_by_side, rules_in_rows_are_numbered_from_one, repeated map key replaces the first rule, compact_slots_preserve_report_order_and_duplicates, the four environment tests (a_batch_with_one_project_language_gives_the_environment_to_its_files_only, no_language_that_uses_the_project_means_no_environment, a_request_that_names_a_reader_keeps_the_environment_for_every_file, the_environment_follows_the_language_the_scheduler_routes_a_path_to), hosted_union_by_name, a_lint_call_reads_once_and_keeps_once, an_unchanged_rerun_replays_the_cross_file_rules_and_any_edit_reruns_them_all, a_record_is_current_only_while_the_files_the_project_read_observed_are_as_they_were, a_store_that_cannot_be_read_refuses_the_call_with_its_text, every_adapter_is_asked_on_every_call, a_job_holds_the_files_of_one_language, a_refused_rule_is_worded_through_the_refusal_port_in_build_139s_order, a_given_path_is_observed_by_the_walk_and_not_by_the_collection, a_root_that_is_not_a_directory_refuses_the_project_with_build_139s_text, a_cross_file_file_is_read_once_and_its_bytes_live_until_the_cross_file_run |
   | kept store guards | use_case_test/guards/test.rs (6) | an_unchanged_warm_run_over_the_store_on_disk_reads_no_file ... a_run_over_a_changed_tree_keeps_in_the_store_again (tests.tsv rows) |
   | identity reuse | use_case_test/inapplicable_identity/test.rs (6) | consumer/producer skipping memory/postcard findings, rows after findings (tests.tsv rows) |
   | lifecycle across calls | use_case_test/lifecycle/test.rs (22) | compiles_each_rule_once_per_session ... accepted_files_answer_as_a_rule_that_always_applies |
   | refusals | use_case_test/refusals/test.rs (4) | an_ordinary_phase_that_hands_no_named_publication_settles, an_engine_refusal_inside_a_file_visit_is_the_lint_execution_failure, an_engine_refusal_in_the_cross_file_phase_is_an_observation_failure, a_named_publication_the_request_did_not_admit_is_refused |
   | rules | use_case_test/rules/test.rs (19) | violation_is_reported_with_path_and_span ... edge_columns::succeeds, errored_rule::succeeds |
   | runs | use_case_test/runs/test.rs (16) | unread_files_are_reported ... fails_when_language_port_fails |
   | open (folded) | use_case_test/open/test.rs (4) | opens_a_session_over_a_root, opening_preserves_declared_project_authority, a_budget_the_machine_cannot_give_is_refused, fails_when_language_port_fails |
   | rows | rows/use_case_test.rs (4), rows/errors_test.rs (1) | rows_of_the_rules_own_columns_are_written_up_to_the_limit, fails_when_memory_port_fails, fails_when_memory_cannot_be_read, rows_reads_memory_before_the_first_scan; succeeds (Among through heading refusal, Linter through RunError::from_lint; ledger L54) |
   | private entry tests | lint/use_case_test.rs and rows/use_case_test.rs | order, errors, empty input, headings and displayed limits |
   | private helpers | lint/service_test.rs (1), lint/service.rs (1), cases_test.rs (1) | a_later_request_on_the_same_overlay_that_lists_a_project_file_gives_it_the_environment, delivery_skips_only_confirmed_empty_answers_within_the_range, succeeds |
   | memory port (carried) | memory adapter_test.rs (7), memory fixtures/fake_test.rs (6) | the_machine_says_what_a_run_may_use..., succeeds, refuses ...; a_fake_with_memory_to_spare_reports_it ... fails |
   | load adapter | load/adapters/programs/adapter_test.rs | input groups, results and refused ordinals through a local Load |
   | path globs | path_globs adapters/globset/adapter_test.rs (9), fixtures/fake_test.rs (1), schemas_test.rs (1) | a_star_crosses_no_slash_and_two_stars_cross_any, a_path_that_matches_nothing_has_no_hits, a_glob_that_is_not_one_is_refused, select_equals_a_plain_scan; succeeds, refuses, select_allocates_by_selection_not_by_path, succeeds, refuses; succeeds; TryFrom for Glob refusals |
   | allocation (F3, N22) | tests/allocation.rs (3) | the_big_blocks_of_a_run_are_bounded_by_the_workers_and_the_rules, a_big_block_allocated_again_for_each_file_breaks_the_bound, scan_allocations_do_not_grow_with_the_cell_count |
   | crossing (N23) | lint/use_case_test.rs | findings_decode_with_no_owned_cell_copy (owned_cell 0, reads in place) |
   | points (N42, N54) | tests/points.rs (2) | lint_enters_every_point (over `LocalInstruments::default()`), lint_with_all_off_answers_as_before |
   | session report keys (N31) | tests/measurement.rs (1) | check_session_line_writes_every_check_session_key |
   | bench (N36) | benches/performance/lint/bench.rs (1) | lint/lint, rows/rows |

6. PROFILE
   MAY IMPORT: measure, table, tree, symbols, relations, operators, ryoql, plan, programs, screen, execute, project,
      language, corpus, cache, scheduler; dev: the same imports. LocalInstruments records events.
      Allocation tests count under a `dhat` profiler (ledger L2)
   TAKES INSTRUMENTS: `LintUseCaseImpl::new`, `RowsUseCaseImpl::new`, each through `E::Instruments:
      ryo_measure::instruments::interface::Instruments` (generic, never dyn); the edge hands a clone of its adapter,
      `ryo_measure::InstrumentsOff` in the product and every gate image
   POINTS: `lint.lint.versions` (`Versions`); `lint.lint` (`Lint`); `lint.rows` (`Rows`); `lint.rows.memory`
   (`Memory`); `lint.lint.admit` (`Admit`);
      `lint.lint.admit_chunk` (`AdmitChunk`); `lint.lint.register` (`Register`); `lint.lint.globs` (`Globs`);
      `lint.lint.kept` (`Kept`); `lint.lint.load`
      (`Load`); `lint.lint.route` (`Route`); `lint.lint.job` (`Job`); `lint.lint.read` (`Read`) (per step);
      `lint.lint.host_tables` (`HostTables`); `lint.lint.cross_file` (`CrossFile`); `lint.lint.keep` (`Keep`);
      `lint.lint.decode` (`Decode`); `lint.lint.decode_chunk` (`DecodeChunk`)
      OUTCOMES (`instruments.outcome(point, OutcomeName(..))`, each name a typed constant): `refused` at
         `lint.lint.admit` and `lint.lint.load`; `found` and `missing` at `lint.lint.kept`; `charged` on terminal
         registration, delivery join and assembly;
         `epoch_complete` on nonempty epoch publication
   NOT MEASURED AT A POINT: each place below is per cell, per row, per element or per token; measured out of process by
      crate
      one path tested against a compiled glob set: none: per-element
      one record's lookup inside step 2: none: per-element
      one host row, and one host cell, written: none: per-row
      one answer row decoded: none: per-row
   The edge passes the same kit to every adapter factory. Enter Rows before headings; balance early exits.
   The load, glob, memory, report and retained adapters own their request-level measurements.
   SWAPPABLE PARTS: path selection -> `PathGlobsPort` (`LintPorts.globs`); the kept run -> `KeptRunPort`
      (`LintPorts.kept_run`); the session report -> `SessionReportPort` (`LintPorts.session_report`); the load ->
      `LoadPort` (`LintPorts.load`); scan, receive, cross-file -> `LintEnv::{Scan, Receive, CrossFile}`; a refused
      rule's validate call -> `RefusalPort` (`LintPorts.refusal`); the owner-thread session (M19) -> `SchedulerPort`
   OWNS: P3 (`prep`, `admission`, `assembly`: `InstrumentsRunCountersAdapter`' readings at lint's points, printed as the
      `CHECK_SESSION clocks` line in the measuring images; 0 with `InstrumentsOff`; build 139's clock per point (ledger
      L86): `lint.lint.load` = `clocks.prepare` (replay/batch.rs:221-235), `lint.lint.decode` = `clocks.assemble`
      (session/entry.rs:728-818), `lint.lint.decode_chunk` = `delivery_workers_cpu` (:742-755), `lint.lint.admit_chunk`
      = `admission_workers_cpu` (:614-623), `lint.lint.register` = the closed route's share of `clocks.project`
      (replay/batch.rs:313-365); no call is answered from completed calls (decision 3), so build 139's copy into
      `assemble` (entry.rs:552-554) has no successor), P5 (warm, one edit), P11
      (`worker_cpu`), P32 (the `CHECK_SESSION live` count keys through `SessionReportPort::round`), P33
      (`ryo::node_counters` `run` with `runs`, `nodes`)
   BENCH: benches/performance.rs (divan, harness = false) through the public `new` with the local `LocalNoop` kit and
      bench-local mocks: `lint/lint`, `rows/rows` over the local language implementation, each at N and 4N printing ns-per-element,
      ns-per-element-4n, growth-percent
   LANDING GATE:
      `lint.lint.read` (per file, the finest of lint's points): +0.2% instructions or less against build 139 on fastapi
         and dagster, with InstrumentsOff.
   DO NOT: time, count or trace anything outside the injected adapter; import ryo_profile; build an adapter or a tool
      inside the crate; put a point inside a per-cell, per-row, per-element or per-token loop
   DONE WHEN: B6, B7, I9, I10, I11, I12, I13

   Emit charged at registration and on successful delivery join (:755) and assembly (:818) and epoch_complete only at
   completed nonempty RoundTally
   publication. Keep legacy times zero in live. Obtain measured times through Instruments in the clocks record.
   Add open counters once per open and file counters before checking status. Publish the session's cumulative
   proof count. Take registration counts from distinct programs, bindings and sources; test two rounds with reuse.
   Use the full aggregation and reason ordering in spec section 7.

7. HOLD THE PERFORMANCE

   | Perf gain it carries (perf row, what it is) | Where it lives in this crate | What in the interface it depends on |
   |---|---|---|
   | 6, three drivers joined (loss) | one lint LoadGroups holding missing groups only; none on full replay or session hit | `LoadPort::load`, `LintUseCase::lint(Vec<LintRequest>)` |
   | 10, keys only when the cache keeps | the `cached` adapter makes the scope key with the cache's one `KeyWriter`, compare each saved ProjectDependency with its original absent or content state at publication and replay; frame actual rules, each referring catalog digest, registered names, builds and configuration bytes and the effective overlay from given_sources followed by beside (sorted paths, last value wins, byte digest and executable permission); off produces no file key or record; keeping-path cost is measured (levers.md); no whole-call memo (decision 3) | `KeptRunPort`, `kept_run::factory::{off, cached}` |
   | 17, calls in rounds | one result per request in order; one envelope for missing groups and one spread for pending shards | `lint(Vec<LintRequest>) -> Vec<Result<..>>` |
   | 14, a full hit answered before preparation | step 2 reads the snapshot once, looks each scope up before `load`; a full hit calls neither `load` nor `scan` | `KeptRunPort::lookup` before `LoadPort::load` |
   | 19, pair screen across the session | screens prepared once per target in execute's `share`; each loaded `Programs` with its `ScreenRequirements` in the M19 session (ledger L85) | `LintEnv::Scan`, `SchedulerPort::on_owner` |
   | 13, frozen prepared set | share once before spread, seed scratch in open | ten-worker wall, CPU and heap |
   | 50, 51, file versions shared; absence known from the read | one corpus value per (root, ordered effective files and permissions, entry evidence, completeness) per call; each distinct version read once at first use; one `stat` per member | `disk_corpus`, `given_corpus`, `CorpusPort::read` |
   | 55, literal probe and prefix ranges | `PathGlobsPort::select` over a sorted `&[FilePath]` in the globset adapter (build 139's `PathFilter`) | `PathGlobsPort::select`, `PathGlobs` concrete |
   | 52, teardown skipped | `keep` before `lint` returns | `KeptRunPort::keep` |
   | 54, `PoolBudget::for_workers` | `scan.open(&shared, WorkerShare(min(workers, shards)), JobRules(..))` in each job | `LintEnv::Scan` |
   | 2, 53, kept store size (K) | findings per file handed to the cache, never plans or frontier columns | `deferred scope producer` |
   | 18, packed answer rows | answers decoded from the store's packed rows after the jobs (M1, M2), one cursor per column, `at` per cell | `Tables::Answers` through execute |

   Mechanisms it must not change (mechanisms.md): M1, M2 (answers as packed rows, decoded in place), M8 and M14 (bind
   and prepare screens once per call
   and language at share), M19 (thread-local session on the owner thread), M26 (findings-only kept store),
   M27 (the whole-call memo stays dropped), M28 (full-hit replay), M44 (lint's report types re-exported by the SDK), M48
   (one admission envelope).

   In the matched window, require fastapi zero-file Ir at or below 700,471,502 with zero empty epoch cost.
   Measure the remaining typing against a fresh 139 metered baseline. Four Python startup cells improve beyond
   NF; hold TypeScript and Rust. For §5 hold project-namespace-membership rows exactly equal. Record the
   fastapi one-worker observe_entry remainder against 693.3 M Ir / 1,586,312 calls, and project_namespace against
   its +154 M Ir gap. Judge Python CPU1 against a fresh paired reference and floor. No cross-file dotted-path memo.

   How each perf criterion of the Success table is measured:

   | Criterion | Command and workload | Who |
   |---|---|---|
   | G1 crate and total | `PRICE_COMPARE_TAG="$tag" python3 $EVIDENCE/build/one-engine/scripts/price-line-run.py "$REV" "$IMAGES" cg fastapi dagster hono ripgrep root`, then I12 of item 9 | Integrator |
   | G3 | `python3 $EVIDENCE/build/one-engine/scripts/price-malloc-calls.py "$price_tag" "$p"` for each of the five | Integrator |
   | G2 and every bar cell | the staged gate window and comparator in I12 | Integrator (gate .27) |
   | Django warm and one edit | the `window-warm.py lint-warm` line of item 9 | Integrator |
   | landing-gate line `lint.lint.read` | the G1 run with InstrumentsOff images | Integrator |

   The benchmarks that prove it:

   | Benchmark | What it proves for this crate | Command | Pass | Who |
   |---|---|---|---|---|
   | crate bench `benches/performance.rs` (divan) | `lint/lint`, `rows/rows` cost per element, flat from N to 4N; lock entries `performance/lint` | `cargo bench -p idiomatic-sh-ryo-lint --bench performance -- --sample-count 3` | exits 0, prints ns-per-element, ns-per-element-4n, growth-percent; Asymptote lock holds | Integrator |
   | allocation tests | allocations bounded by workers and rules, constant at N and 4N (N22) | `cargo test -p idiomatic-sh-ryo-lint --test allocation` | 3 tests pass | Integrator |
   | Ruff, Oxlint, Clippy parity | findings through the SDK's `Linter` into lint unchanged | `ONE_PATH_IMAGES=$IMAGES TIP_TREE=$TREE TIP_PYTHON_PACK=$TREE/crates/ryo/crates/languages/idiomatic-sh-ryo-python/benchmarks/linters/ruff python3 $EVIDENCE/build/one-engine/scripts/three-scores.py "$tag"` | prints `SCORES ruff 12770 of 13167 \| oxlint 2644 of 2687 \| clippy 1015 of 1015` | Integrator |
   | 12-workload findings | findings identical to build 139 | `bash $EVIDENCE/build/ports/short-check.sh HEAD --images $IMAGES` | exits 0, every step PASS | Integrator |
   | window-warm (warm, one edit, store) | Django warm 85.8 ms / one edit 2,313.2 ms held; K's outcome cells | `bash $EVIDENCE/build/codex/lane.sh window python3 $EVIDENCE/build/tm-int/scripts/window-warm.py lint-warm $IMAGES django` | medians of three no worse than build 139 beyond NF | Integrator |
   | window-nine (CPU, peak, ten workers, start-up) | lint path cells held | `for r in 1 2 3; do bash $EVIDENCE/build/codex/lane.sh window bash $EVIDENCE/build/tm-int/scripts/window-nine.sh ${tag}r$r "b139=$REFERENCE_IMAGES@2a207464c,new=${IMAGES}@${REV}"; done` | every cell at build 139 or better beyond NF | Integrator (gate .27) |
   | price line by crate | G1 for `ryo_lint` | I12 of item 9 | total and material crates within +0.2%, no BREACH | Integrator |
   | session output | check the report keys | `cargo test -p idiomatic-sh-ryo-lint --test measurement` | 1 passed | Integrator |

8. TASTEMAKER

   | Entry | What it holds |
   |---|---|
   | `crate-lint` | idiomatic.arch/crate, include `crates/inbound/idiomatic-sh-ryo-lint` |
   | `nu-hex-lint` | idiomatic.arch/nu-hex 0.4.0, `plugins = ["path_globs"]` |
   | `internal-package-allowlist` | on `crates/inbound/idiomatic-sh-ryo-lint/Cargo.toml`: the 16 Ryo packages of section 1 |
   | `idiomatic.arch/pipeline` spec | on `src/inbound/use_cases/lint` |
   | `lint-allocation-test` | re-pointed at `crates/inbound/idiomatic-sh-ryo-lint/tests/allocation.rs` (build 139 line 88) |
   | `entry-traits-witnessed` | over `lint/interface.rs` and `lint/use_case_test.rs` (row 71) |
   | `relation-columns-by-name` | includes `src/**` (row 74) |
   | `lint-path-never-checks` (section 9d) | includes `src/**/*.rs` |
   | `service-takes-instruments`, `instruments-composed-at-edge`, `no-local-timing` | section 10c |
   | crate manifest | no Cargo features, test-only imports or shared test modules exposed to callers |

## 4. Checklist

Verify every line before you say done.

| # | Check | This crate's pass condition and how to verify it | Who |
|---|---|---|---|
| A1 | three public sections, then NO LONGER PUBLIC | api.txt:30, :192, :254, :358 in that order | Builder |
| A2 | use cases are traits named like their dirs | `LintUseCase` (lint/), `RowsUseCase` (rows/), one method each; nothing else public but reachable types | Builder |
| A3 | each port declared by its user | `MemoryPort`, `SessionReportPort`, `KeptRunPort`, `RefusalPort`, `LoadPort`, `PathGlobsPort` in lint, their one user | Builder |
| A4 | an implementer has everything public | stub compile builds the adapters and fixtures | Builder |
| A5 | everything else private | the 73 NO LONGER PUBLIC lines are `pub(crate)` or absent | Builder |
| A6 | one factory per adapter, only edges call them | factories of item 4 a; `git grep -n 'factory::' -- src` shows no call outside fixtures/tests | Builder |
| A7 | built API equals api.txt | `listing-diff.py ryo_lint` prints nothing (item 9) | Builder |
| B1 | no public Option | `python3 "$C"/checks/check-plain.py "$C"` prints nothing for inbound/lint | Builder |
| B2 | no bare primitives | same script | Builder |
| B3 | one definition per concept | `python3 "$C"/checks/check-types.py "$C"` prints nothing; `MemoryBytes`, `Glob`, `RowLimit` defined here only | Builder |
| B4 | enums list variants, structs fields | stub compile | Builder |
| B5 | no layout word | `RunReport.columns`/`rows` and `Slot` are report words (decision 17.9); no `Table`, `Batch`, `World` in a signature | Builder |
| C1 | long-lived deps injected once through `new` | every collaborator in `LintPorts`/`RowsPorts` (item 4 a) | Builder |
| C2 | no store in a method | `python3 "$C"/checks/check-di.py "$C"` prints nothing | Builder |
| C3 | methods take only what they act on | `lint(requests)`, `rows(request)` | Builder |
| C4 | injected types generic; one env trait | `LintEnv` (form B) with `Scan`, `Receive`, `CrossFile`, `Spread`, `Instruments` | Builder |
| C5 | `dyn` only once per call or file | `Arc<dyn ..Port>` only on ports crossed per call, request or job | Builder |
| C6 | only edges name concrete implementations | lint names traits only | Builder |
| C7 | fakes implement each port; a test drives the crate through fakes | lint/use_case_test.rs over the fixtures of every port | Builder |
| D1 | spec matches namespace | `nu-hex` 0.4.0 (tm-entries.md:156) | Integrator |
| D2 | every path is concept + primitive | `python3 "$C"/checks/check-files.py "$C"` prints nothing for inbound/lint; the tree of item 1 | Builder |
| D3 | one trait per concept, no I/O in domain | `domain/{admit,route,decode}/interface.rs` + `service.rs`, no I/O | Builder |
| D4 | file length; no catch-all names | `wc -l src/domain/*/service.rs src/inbound/use_cases/*/service.rs` each at most 400 | Builder |
| D5 | imports per directions; IMPORTS = MAY IMPORT | `python3 "$C"/checks/check-graph.py "$C"` prints nothing; Cargo.toml lists the 16 crates | Builder |
| E1 | no open tm-entries.md section 5.15 row | tm-entries.md section 5.15 V50 FIXED (line 130) | Integrator |
| E2 | `crate-lint` and spec entry exist | tm-entries.md:155-158 | Integrator |
| E3 | rules with old paths re-pointed | `pipeline` (tip 113), `lint-allocation-test` (tip 88) re-pointed | Integrator |
| E4 | new rules drafted | `no-cell-copies`, `static-domain-interfaces`, `env-beside-struct`, `test-only-features` in tm-entries.md section 6 | Integrator |
| F1 | every live gain names a listing item | the table of item 6 | Builder |
| F2 | hot data stays in the store | decode borrows the packed rows (M1, M2), one cursor per column, `at` per cell, no owned cell list | Builder |
| F3 | allocation and crossing tests listed | tests/allocation.rs (3), `findings_decode_with_no_owned_cell_copy` | Integrator |
| F4 | PERF TO HOLD names gate cells, bar rule, G1, improvements | the Success table and item 6 | Builder |
| G1 | benchmarks reaching lint still build | the linter benches and lint images reach lint through `Linter` (benchmarks sheet 5e, 8); item 6b | Integrator |
| G2 | stderr keys and events still produced | `check_session_line_writes_every_check_session_key`, `node_counters_event_has_the_tip_fields` | Integrator |
| H1 | owns one thing | "one run of rule requests over files, answered per request or as one table" | Builder |
| H2 | each lever changes inside this crate | load once, keep, route, decode are lint's (item 6) | Builder |
| H3 | self-contained tests | LocalInstruments, FixtureLoad and local port mocks; no Cargo features; the only test export is the checks crate of 5.5; the only foreign test inputs are the `-test` dev-dependencies of contracts lint implements | Builder |
| H4 | minimal surface | retain only edge calls, reachable types and caller-facing entry points; check B2's public API diff | Builder |
| I1 | no open choice; DONE WHEN lines are commands | `python3 "$C"/checks/check-workorders.py "$C"` prints nothing for inbound/lint | Builder |
| I2 | moves cover the concept | `python3 "$C"/checks/coverage.py "$C"` 0 failures | Builder |
| I3 | tests carried or explained | item 5; the 6 budget rows go to project, the walk test to corpus | Builder |
| I4 | DONE WHEN commands run as written | each line of item 9 has its arguments and expected result | Builder |
| I5 | contracts compile together | `stub-workspace.py` cold check 0 errors 0 warnings | Builder |
| J1 | quotes match | `python3 "$C"/checks/check-quotes.py "$C"` 0 failures | Builder |
| J2 | ledger complete | `python3 "$C"/checks/check-ledger.py "$C"` 0 failures | Builder |
| J3 | summary matches listing | spec.md section 5 shows `lint -> Vec<Result<..>>`, `RowsUseCase`, `LintEnv` with `Spread`, `Instruments` | Builder |
| K1 | dataflow nodes match listing | dataflow.dot:22-38 against api.txt | Builder |
| K2 | `dataflow.py` passes | `python3 "$C"/checks/dataflow.py "$C"` 0 failures | Builder |
| K3 | composition probe type-checks | `cargo check -p idiomatic-sh-ryo-probe` in the stub workspace, 0 errors 0 warnings | Builder |
| K4 | moved calls fit their public types | lock and compile fit.rs with all features, targets and warnings denied; I1 runs the behavior cases | Builder |
| L1 | no language concept | `python3 "$C"/checks/leaks.py "$C"` 0 leaks | Builder |
| L2 | no linter or rule concept | same | Builder |
| L3 | relations declared by languages | host relations declared by the host (`HostRelation.declaration`), never named by lint | Builder |
| L4 | no benchmark pack read | leaks.py, check-graph.py | Builder |
| M1 | new semantic relations fit | relations come through programs and the catalog; no lint signature changes | Builder |
| M2 | no relation assumed parser-filled | lint reads answers only | Builder |
| M3 | repository-wide answers reach rules | cross-file through `LintEnv::CrossFile` and the population | Builder |
| M4 | a whole-program phase can come first | promise 4: one pass per call today; a pre-pass over `LintEnv::Scan` fits | Builder |
| M5 | nothing semantic dropped | decode keeps every column | Builder |
| N1 | wall P1 | crate profile reports `P1-wall`; wall1 informational, judge wall10 against fresh NF | Integrator |
| N2 | CPU P2 | `P2-cpu`; `cpu1`, `cpu10` beyond NF | Integrator |
| N3 | phase clocks P3 | `prep`, `admission`, `assembly` under build 139's names in a measuring image's `CHECK_SESSION clocks` line | Integrator |
| N4 | start-up P4 | n/a: start-up is sdk, cli and the images (profiling.md:232) | n/a |
| N5 | warm and one edit P5 | Django warm and one edit line of item 9 | Integrator |
| N6 | CPU samples P6 | `ryo_lint` in `P6-samples` of each exercising workload profile, finite and positive with attributable stacks | Integrator |
| N7 | off-CPU P7 | every lint point's clock row has `off_cpu_ns` | Integrator |
| N8 | call time P8 | clock row per point: `calls cpu_ns self_cpu_ns wall_ns` | Integrator |
| N9 | latency P9 | `p50_ns p90_ns p99_ns max_ns` per point | Integrator |
| N10 | thread utilisation P11 | n/a: workers are the scheduler's; lint's `worker_cpu` is a P32 key (profiling.md:238) | n/a |
| N11 | start-up by crate P12 | `ryo_lint` in `P12-startup-ir` of the zero-file run profile | Integrator |
| N12 | instructions P13 | the `PRICE_BY_CRATE=1` loop: total +0.2% and each non-std crate contributing at least 1% individually +0.2% | Integrator |
| N13 | inclusive P14 | `ryo_lint` in `P14-inclusive`; counts rows carry `calls` | Integrator |
| N14 | cache misses P15 | `ryo_lint` in `P15-cache-misses` | Integrator |
| N15 | branch misses P16 | `ryo_lint` in `P16-branch-misses` | Integrator |
| N16 | hardware counters P17 | cycles and IPC plus all required PMU components; unsupported means failed capture | Integrator |
| N17 | peak RSS P18 | `P18-peak-rss`; `rss1`, `rss10` info | Integrator |
| N18 | peak heap P19 | `P19-peak-heap`; `heap1`, `heap10` beyond NF (G2) | Integrator |
| N19 | heap at peak P20 | `ryo_lint` in `P20-heap-at-peak` | Integrator |
| N20 | allocator calls P21 | P21-alloc-calls for ryo_lint, allocs per entered point in the dedicated allocations run, I13 total +0.5% | Integrator |
| N21 | allocated bytes P22 | `ryo_lint` in `P22-alloc-bytes` | Integrator |
| N22 | allocations independent of N | tests/allocation.rs (3) | Integrator |
| N23 | cell crossings | `findings_decode_with_no_owned_cell_copy` | Integrator |
| N24 | retained bytes | n/a: retained bytes are execute's and the store's (profiling.md:252) | n/a |
| N25 | page faults P26 | crate profile reports minor and major faults | Integrator |
| N26 | context switches P27 | crate profile reports voluntary and involuntary | Integrator |
| N27 | migrations P28 | crate profile reports migrations | Integrator |
| N28 | syscalls P29 | `ryo_lint` in `P29-syscalls` by kind | Integrator |
| N29 | file bytes P30 | `ryo_lint` in `P30-io-bytes` | Integrator |
| N30 | kept-store size | n/a: the cache's (profiling.md:258) | n/a |
| N31 | session counters P32 | every `CHECK_SESSION live`, `UNANSWERED`, `ADMISSION_EPOCH`, `TM_ROUND_COUNTS` key lint feeds written by `CheckSessionLineAdapter` | Integrator |
| N32 | node counters P33 | `ryo::node_counters` `run` with `runs`, `nodes` from `node_counters_event(kit)` | Integrator |
| N33 | rows in and out P34 | counts rows carry `rows_in`, `rows_out` at the points | Integrator |
| N34 | outcomes P35 | P35 counts refused at admit/load, found and missing at kept, charged at register/decode_chunk/decode, epoch_complete at lint; each emission uses its typed constant from constants.rs | Builder + Integrator |
| N35 | growth P36 | bench at N and 4N, three growth measures, `performance/lint` lock | Integrator |
| N36 | micro-bench P37 | `[[bench]] performance` covers `lint` and `rows` through `new` with `LocalNoop` | Builder |
| N37 | rule compile times P38 | n/a: lint compiles no rules (profiling.md:265) | n/a |
| N38 | binary size P39 | `ryo_lint` in build P39-binary-bytes for every linked image | Integrator |
| N39 | compile time P40 | `ryo_lint` in build P40-compile-s for its actual compilation unit | Integrator |
| N40 | tool: clock | a clock row per lint point in the metered run; none with `InstrumentsOff` | Integrator |
| N41 | tool: allocations | an allocations row per point | Integrator |
| N42 | tool: counts | counts row per point; `lint_enters_every_point` passes | Integrator |
| N43 | tool: trace | a trace span per point | Integrator |
| N44 | tool: instructions | Callgrind trace at lint's points holds only them | Integrator |
| N45 | tool: samples | dedicated samples adapter under controlled perf; verify raw samples and enable/disable markers | Integrator |
| N46 | tool: heap | heap row per point | Integrator |
| N47 | tool: hardware | hardware row per entered point with supported events; retain any unsupported diagnostic and fail I11 | Integrator |
| N48 | tool: run counters | build 139's clock keys only through `InstrumentsRunCountersAdapter` in the measuring images; 0 with `InstrumentsOff` | Integrator |
| N49 | the kit in every service | `LintUseCaseImpl::new`, `RowsUseCaseImpl::new` take `E::Instruments`; all nine adapter factories take the same generic kit; meter their request work once including early exits | Builder |
| N50 | typed points | `LintPoint` in lint/types.rs with `From<LintPoint> for PointName`; no `PointName(` elsewhere | Builder |
| N51 | no point in a per-element loop | NOT MEASURED AT A POINT lines of item 6 | Builder |
| N52 | swappable parts injected | SWAPPABLE PARTS of item 6 (spec.md section 9) | Builder |
| N53 | only edges pick tools | no `ryo_profile`, real tool or clock in lint; `profiling.py static inbound/lint` prints nothing | Builder |
| N54 | zero cost off | product and gate images pass `InstrumentsOff`; `lint_with_all_off_answers_as_before`; G1, G4, G5 and G6, including the separately installed CLI and profiler positive control | Integrator |
| N55 | per-step landing-gate line | `lint.lint.read` LANDING GATE line in item 6 | Builder |
| N56 | PROFILE item complete | item 6; `profiling.py static inbound/lint` prints nothing | Builder |
| N57 | IMPORTS name measure | sheet IMPORTS and MAY IMPORT both name `measure` | Builder |
| N58 | no withdrawn profiling design | no `Profile` ledger, `LintRound`, `LintEnv::Profile` on the listing | Builder |
| N59 | crate in every per-crate measure | I10–I11 four-profile joins, exact components, original meter and raw artifact checks pass | Integrator |

118 lines: 113 applicable, 5 n/a (N4, N10, N24, N30, N37).

## 5. Done when

9. DONE WHEN:

### Builder checks (in your worktree, against the stubs; these finish the bead)

Run Cargo from `$TREE/crates/ryo` and repository commands from `$TREE`. Set C and EVIDENCE as in B2.
The two bench manifests identify the matched reference and candidate workspaces from profiling.md section 9.2.

| ID | Proves | Command | Passes when |
|---|---|---|---|
| B1 | the crate compiles with every warning as an error | `RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-lint --all-targets --all-features --offline` | exits 0 with no warning |
| B2 | the public interface equals api.txt | see B2 below | prints nothing (rustdoc JSON of the crate may stand in for the text) |
| B3 | clippy is clean | `cargo clippy -p idiomatic-sh-ryo-lint --all-targets --all-features --offline -- -D warnings` | exits 0 with no warning |
| B4 | every test that reaches no stub body passes | `cargo test -p idiomatic-sh-ryo-lint --no-fail-fast` | every test that reaches no stub body passes, none ignored; each failing test panics at a stub's `todo!()` and build-notes.md lists it as STUB-GAP |
| B5 | no old crate, flag or global remains in the source | see B5 below | prints nothing |
| B6 | the PROFILE item and the listing agree | `python3 $C/checks/profiling.py static inbound/lint` | prints nothing |
| B7 | the checks crate builds and lint's own `host_tables_cases!` and `file_project_cases!` calls pass | `RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-lint-test --all-targets --offline && cargo test -p idiomatic-sh-ryo-lint --no-fail-fast` | exits 0; every `_cases!` macro passes for every implementer named in 5.5 once the SDK and the command line join (I1) |

```bash
# B2: the public interface equals api.txt.
cd "$TREE/crates/ryo" || exit 1
set -eu
EVIDENCE=/workspaces/ryo-poc-evidence/next
C="$EVIDENCE/build/ports/stage2/contracts"
api_dir=$(mktemp -d)
cargo +nightly rustdoc -p idiomatic-sh-ryo-lint --lib --target-dir "$api_dir" \
  -- -Z unstable-options --output-format json
# Exit 0, doc/ryo_lint.json with public paths, re-exports and generic bounds.
python3 "$C/checks/listing-diff.py" ryo_lint "$api_dir/doc/ryo_lint.json"
# Silent exit 0.
# B5: no old crate, flag or global remains in the source.
cd "$TREE"
if git grep -nE 'completed_calls|ryo_executor|ryo_core|ryo_values|bench-hooks|static MEASURED|print_measurement' \
  -- crates/ryo/crates/inbound/idiomatic-sh-ryo-lint/src; then exit 1; else test "$?" = 1; fi
# Silent success. Any matching line or git error fails B5.
```

### Integrator checks (bead .26, when the crate joins the integration branch; not yours)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| I1 | every tests.tsv test passes against the real crates | `cargo test -p idiomatic-sh-ryo-lint` | passes every local non-dropped tests.tsv case by name, zero ignored; run the bench separately at I9 |
| I2 | lint records its session keys | `cargo test -p idiomatic-sh-ryo-lint --test measurement` | 1 passed, zero ignored |
| I3 | the crate depends on exactly its listed crates | `cargo tree -p idiomatic-sh-ryo-lint -e normal --depth 1 --prefix none` | lists exactly the 16 Ryo crates of "Before you start", globset, sysinfo, thiserror, tracing |
| I4 | Tastemaker passes on the crate | `(cd crates/ryo && ../../target/release/tm check)` | exits 0 with no finding under crates/inbound/idiomatic-sh-ryo-lint |
| I5 | one path-glob implementation | see I5 below | exit 0, only the lint manifest uses globset |
| I6 | workload scores and timing pairs | see I6 below | all three scores match and all paired answers agree |
| I7 | the 12 workloads equal build 139's | `bash $EVIDENCE/build/ports/short-check.sh HEAD --images $IMAGES` | exits 0 with every step PASS (the 12 workloads equal to build 139's) |
| I8 | the Django warm rerun and one edit are no worse than build 139's | see I8 below | prints the Django warm and one-edit medians of three passes no worse than build 139's, re-measured in the same window, beyond NF (85.8 ms NF 6.67%; 2,313.2 ms NF 6.05%) |
| I9 | compare both methods at N and 4N | see I9 below | exits zero on both arms with ns-per-element, ns-per-element-4n and growth-percent within each performance/lint lock |
| I10 | collect the four source profiles | see I10 below | exit 0, raw receipts and by-crate.json at each path |
| I11 | verify the contributions and point rows | see I11 below | silent exit 0 and matching original artifacts |
| I12 | instructions within +0.2% of build 139 (gate G1) | see I12 below | prints attributed lint Ir for each, total and each eligible crate within +0.2% and no OVER or BREACH line |
| I13 | allocator calls within +0.5% of build 139 (gate G3) | see I13 below | prints MALLOC lines within +0.5% and no OVER or BREACH line |

```bash
# I5: compare the full set of manifests that use globset.
cd "$TREE"
uses=$(git grep -l -w globset -- 'crates/ryo/crates/*/*/Cargo.toml')
test "$uses" = crates/ryo/crates/inbound/idiomatic-sh-ryo-lint/Cargo.toml
# Silent exit 0 with exactly one match.
# I6: run the score and timing measurements on the matched images.
cd "$TREE"
eval "$(bash "$EVIDENCE/build/tm-int/scripts/tip-pack.sh" HEAD)"
export TIP_TREE TIP_PYTHON_PACK ONE_PATH_IMAGES="$IMAGES"
tag="lint-$(git rev-parse HEAD)"
flock /workspaces/.tm-full.lock flock -s /workspaces/.quiet.lock \
  python3 -IB "$EVIDENCE/build/one-engine/scripts/three-scores.py" "$tag"
# Exit 0 and write the three workload scores.
python3 - "$EVIDENCE/build/one-engine/runs/scores-$tag.json" <<'PYTHON'
import json, sys
with open(sys.argv[1]) as receipt:
    scores = json.load(receipt)
assert [scores[name][0] for name in ("ruff", "oxlint", "clippy")] == [12770, 2644, 1015]
PYTHON
# Silent exit 0 with the expected score for each workload.
flock /workspaces/.tm-full.lock flock -s /workspaces/.quiet.lock \
  bash "$EVIDENCE/build/tm-int/scripts/landing-pairs.sh" "$REFERENCE_IMAGES/tm" "$IMAGES/tm" "$tag"
# Exit 0 with three complete pairs at both one and ten workers and matching answers.
# I8: the Django warm rerun and one edit are no worse than build 139's.
cd "$TREE"
bash -c 'eval "$(bash $EVIDENCE/build/tm-int/scripts/tip-pack.sh HEAD)" && bash $EVIDENCE/build/codex/lane.sh window python3 $EVIDENCE/build/tm-int/scripts/window-warm.py lint-warm $IMAGES django'
# Exit 0 with three-pass warm and edit medians within the matched floors.
# I9: run both matched benchmark manifests from the profiling.md §9.2 bench setup.
for manifest in "$REFERENCE_MANIFEST" "$CANDIDATE_MANIFEST"; do
  cargo bench --manifest-path "$manifest" -p idiomatic-sh-ryo-lint --bench performance \
    -- --sample-count 3 || exit 1
  # Exit 0: lint/lint and rows/rows through their public new with a bench-local no-op kit, three locked values each.
done
# I10: enter the integrated checkout after benchmarks I18.
cd "$TREE"
set -eu
CAP=$(mktemp -d)
benchmark-collector build-profile --out "$CAP/build"
# Exit 0 with P39 per linked image and P40 per compilation unit.
benchmark-collector profile crate:ryo_lint --by-crate --observers all --out "$CAP/bench"
# Exit 0 with the lint crate bench profile and raw observer artifacts.
for pair in vec:fastapi vec:dagster vec_ts:hono vec_rust:ripgrep tm:root; do
  image=${pair%:*}
  work=${pair#*:}
  benchmark-collector profile "image:$image" "$work" --by-crate --observers all --out "$CAP/$work"
  # Exit 0 with positive ryo_lint P6-samples, attributed stacks and workload-specific raw receipts.
  benchmark-collector profile "image:$image" zero-file --by-crate --observers all --out "$CAP/$work-zero"
  # Exit 0 with startup P12 for the matching empty request.
done
# I11: verify each joined set after all original profiles have been collected.
for work in fastapi dagster hono ripgrep root; do
  python3 "$C/benchmarks/verify.py" matrix-set "$CAP/build" "$CAP/bench" "$CAP/$work" "$CAP/$work-zero" ryo_lint
  # Expect silent exit 0 for this workload and ryo_lint.
done
benchmark-collector profile image:vec_metered fastapi --by-crate --observers native --out "$CAP/metered"
# Exit 0 with meter.txt, trace and original observer artifacts.
python3 "$C/benchmarks/verify.py" meter "$CAP/metered"
# Exit 0 silently; inspect the original meter.txt and trace against the entered fixture points.
# Capture the isolated one-worker query from the staged product root with the profiler binaries on PATH.
query=(query run --root languages/rust/tests/fixtures/manifests/packages
       --text 'let f = select name, file, span from "function"; emit f subject file key(span);')
(cd "$TREE/crates/ryo" && ryo-profile-alloc --tool allocations "${query[@]}") 2> "$CAP/allocs"
# Exit 0, one allocations row per entered lint point with calls, allocs and alloc_bytes.
(cd "$TREE/crates/ryo" && ryo-profile-alloc --tool heap "${query[@]}") 2> "$CAP/heap"
# Exit 0, live and peak bytes and blocks for every entered point.
(cd "$TREE/crates/ryo" && valgrind --tool=callgrind --collect-atstart=no --callgrind-out-file="$CAP/callgrind" \
  ryo-profile --tool instructions "${query[@]}") 2> "$CAP/instructions"
# Exit 0, positive Ir in entered outermost regions, matching raw Callgrind records.
mkfifo "$CAP/control"
(cd "$TREE/crates/ryo" && perf record -D -1 --control="fifo:$CAP/control" -e cpu-clock:u -F 249 -o "$CAP/perf.data" \
  -- ryo-profile --tool samples --perf-control "$CAP/control" "${query[@]}") 2> "$CAP/samples"
# Exit 0, matched enable/disable intervals and attributed samples under controlled perf.
# I12: use the five paired price traces from builds/26-integrate.txt and the matched gate window.
cd "$TREE"
REV=$(git -C "$TREE" rev-parse --short=9 HEAD)
P="$EVIDENCE/build/ports"
source "$P/gate-paths.sh"
S="$EVIDENCE/build/one-engine/scripts"
G="$EVIDENCE/build/tm-int/scripts"
# Use the gate window helper and matched self-floor from builds/27-gate.txt.
window() {
  bash "$P/wait-timing-window.sh" gate &&
    flock /workspaces/.tm-full.lock flock /workspaces/.quiet.lock taskset -c "$PRICE_CPUS" \
      python3 -IB "$G/gate-window.py" "$@"
}
unset GATE_WINDOW_ONLY GATE_WINDOW_PARTS GATE_WINDOW_STEPS
full_rev=$(git -C "$TREE" rev-parse HEAD)
receipts="/workspaces/ryo-build/receipts/$full_rev"
floor=$(basename "$(mktemp -d "$receipts/nf139.XXXXXXXX")")
tag=$(basename "$(mktemp -d "$receipts/gate.XXXXXXXX")")
base="b139=$REFERENCE_IMAGES@$REFERENCE_REVISION"
window "$floor" "$base" "self=$REFERENCE_IMAGES@$REFERENCE_REVISION"
# Exit 0 with a fresh quiet-window self-floor.
window "$tag" "$base" "new=$IMAGES@$full_rev"
# Exit 0 with positive readings and matched masks on both arms in the same window.
python3 -IB "$G/gate-compare.py" "$tag" "$floor"
# Exit 0 for the b139 and new arms, using the matched quiet-window floor.
price_tag="$REV"
failed=0
for p in fastapi dagster hono ripgrep root; do
  PRICE_BY_CRATE=1 MECH_PROJECT="$p" python3 "$S/price-root-split.py" "$price_tag" > "$CAP/$p.ir" || failed=1
  # Exit 0, lint attribution plus positive old/new totals, total and eligible non-std crates within +0.2%.
  grep -Eq '^CRATE .*ryo_lint' "$CAP/$p.ir" || failed=1
  grep -Eq '^TOTAL b139=[1-9][0-9]* new=[1-9][0-9]*' "$CAP/$p.ir" || failed=1
  if grep -Eq 'BREACH| OVER' "$CAP/$p.ir"; then failed=1; fi
done
test "$failed" -eq 0
# Exit 0 after checking all five instruction traces.
# I13: price allocator calls on the identical five workloads.
cd "$TREE"
failed=0
for p in fastapi dagster hono ripgrep root; do
  python3 "$S/price-malloc-calls.py" "$price_tag" "$p" > "$CAP/$p.malloc" || failed=1
  # Exit 0, positive matched allocator-call totals within +0.5%.
  grep -Eq "^MALLOC $p b139=[1-9][0-9]* new=[1-9][0-9]*" "$CAP/$p.malloc" || failed=1
  if grep -Eq 'BREACH| OVER' "$CAP/$p.ir" "$CAP/$p.malloc"; then failed=1; fi
done
test "$failed" -eq 0
# Exit 0 after all five comparisons.
```

Run the shell blocks in Bash. Use the built collector and profiler on PATH, and the checkout and image
variables in section 1. I12 uses the timing locks and fresh self-floor of builds/27-gate.txt.
Use the tag of the five instruction and malloc traces collected under builds/26-integrate.txt for both price scripts.

At I11 inspect each original receipt against profiling.md §§8–9. Reject missing or duplicate rows, incorrect
kind, target, unit, library or component, empty raw files, zero samples, unsupported PMU or any diagnostic.
For each entered point require the exact library/tool tuple, calls, rows_in/out and typed outcome counts.
Check allocs/alloc_bytes in the separate allocations capture, live/peak heap in the heap capture, controlled
Callgrind regions and controlled perf samples. Run the dedicated tool captures and check paired trace
events against the original trace. Off returns equal answers and zero METER rows. Keep each raw capture with its run.

## 6. If the work order is wrong

1. Stop on that item only.
2. Write the exact fix (file, line, replacement text) in `build-notes.md` beside this brief.
3. Carry on with the rest. The PM folds the fix into the contracts; never edit them yourself.

## 7. Do not

10. DO NOT:

| Rule |
|---|
| Add a public item or a file not on the sheet (session_report, kept_run, budget are on api.txt); build `src/outbound/screens`. |
| Keep a whole-call memo; remove the thread-local session (M19), one of its six kept things or the single admission (M48); branch on which kept-run adapter is held. |
| Call validate or the store crate; import describe, a language or an edge. |
| Take a store or factory as a method argument; build a store, scheduler, clock, cache or adapter inside the crate. |
| Put `dyn` on a per-file or per-cell collaborator. |
| Add a cargo feature, an environment read, a mode argument or a cfg switch. |
| Remove a contract; skip, ignore or record as known a failing test. |
| Edit any other crate, a workspace manifest or lock, Tastemaker code, CI or a contracts page (fixes go in build-notes.md). |
| `rm` with a glob; touch `main`. |
| use `Option` in a public signature, a bare primitive, an allow or expect attribute, or an allow list |
