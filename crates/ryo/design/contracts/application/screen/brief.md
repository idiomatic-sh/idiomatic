# Build screen

BEAD: ryo-fmx3.1.13.23.5.12            WORKTREE: /workspaces/ryo-build/screen
BRANCH: claude/ryo-tree-screen            PR BASE: claude/ryo-tree-validate
CRATE: crates/ryo/crates/application/idiomatic-sh-ryo-screen  (library ryo_screen)

C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts (the evidence repository).

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.5.12 | this build (the BEAD line above) | open |
| ryo-fmx3.1.13.23.4.171.13 | the spec this build follows (spec.md section 0) | open |
| none yet | a follow-up found while building (one per item in build-notes.md) | - |

## 1. Inputs

| File | What it gives you |
|---|---|
| C/application/screen/spec.md | what the crate is: contract, requirements, behaviour, decisions |
| C/application/screen/api.txt | the exact public interface (110 lines above `# NO LONGER PUBLIC`: 44 USE CASES, 48 PORTS, 18 FACTORIES) |
| C/application/screen/moves.tsv | every file or range to move, from where, and how it changes (124 rows) |
| C/application/screen/tests.tsv | every test that must pass (34 rows) |
| C/application/screen/sheet.md | the evidence: sections 5 (interface), 5u (domain pattern), 5t (Files), 5x (concepts), 5j (injection), 5n (hot data), 5r (M14, M15, M16), 7 to 10 |
| C/BUILD.md | the shared rules, the stubs (section 3 step 3), the lint settings, the PR stack |
| C/upgrades.md | The speed upgrades this crate carries are in `upgrades.md` sections 1 and 4; they are part of this build, not later. |
| C/mechanisms.md | M14, M15, M16, the mechanisms this build moves unchanged |

What the crate does: before a file's rules run, it decides for each rule whether it can find anything in that file
(`Skip`, `Run`, `Absent`, `Answered`). application/execute calls `PrepareScreensUseCase::prepare_screens` on a worker's
first file of each language it reads and once for unclaimed files, from the loaded `Programs` and the worker's
`BoundPrograms`, interning the clause words into the worker's lent dictionary; then, on each file,
`ScreenUseCase::contents` before execute's fill and `ScreenUseCase::checks` after it. The use cases get their parts
through `new` (`Price` and operators' `Compare` for preparation; `Clauses` and `WitnessRun` for the two passes) and the
measuring adapter `I: Instruments`; the file arrives in each call as `F: ScreenFile`, which execute implements.

The build moves build 139's mechanisms behind the contract and never redesigns them: M14, the screens prepared per
   worker
(spec decision 3); M15, two calls per file with execute's fill between (decision 4); M16, `facts` reads a store-table
   copy
made as build 139 copies for the screen.

Your dependencies are the generated stubs (BUILD.md section 3 step 3):

1. `git -C /workspaces/idiomatic-public-benchmark show 2a207464c:crates/ryo/Cargo.lock > <scratch>/Cargo.lock`
2. `STUB_LOCK=<scratch>/Cargo.lock python3 C/checks/stub-workspace.py C <out>`
3. Make the crate its own workspace root (an empty `[workspace]` table), each Ryo dependency an absolute path into
   `<out>`, build 139's lock beside it, resolved offline. Stubs have no `fixtures` feature: leave it off stub
   dev-dependencies.

## 2. Success criteria

| ID | Criterion | Pass | Command | Who |
|---|---|---|---|---|
| S1 | compiles clean | 0 errors, 0 warnings; clippy clean | B1, B5 | Builder |
| S2 | interface | the built listing equals api.txt (110 lines) | B2 | Builder |
| S3 | tests exist and pass | of the 34 tests in tests.tsv, the 33 whose destination is in this crate exist and pass, none ignored (row 26 is the listing check) | B3, B4; I2 | Builder (stub run), Integrator (full run) |
| S4 | no flag, clock or meter left | the dropped diagnostics grep prints nothing | B6 | Builder |
| S5 | `Screens` is Send + Sync, words not kept, no thread-local or `RefCell` | the screens grep prints nothing | B7 | Builder |
| S6 | checklist | every line of section 4 PASS, or n/a with its reason | section 4 | Builder, Integrator |
| S7 | findings and parity identical to build 139 | parity 412/413 on three benches and 411/413 on dagster; cases 12,770, 2,644, 1,015, Tastemaker 294; 12 of 12 workloads equal | `landing-gate.sh`, `three-scores.py`, `short-check.sh` | Integrator |
| S8 | pairs asked equal to build 139 | row 19 199,111; row 35 Django 111,944; row 28 hono 4,196 | `landing-gate.sh` step 4 | Integrator |
| S9 | imports and Tastemaker (need real crates and the tree-built tm, BUILD.md section 3 step 3) | `cargo tree` lists exactly MAY IMPORT; `tm check` exits 0 | I1, I3 | Integrator |
| S10 | G1 instructions, this crate | +0.2% or less against build 139 on fastapi, dagster, hono, ripgrep, root (gate-nocopy.md:13, :70-73) | `PRICE_BY_CRATE=1 price-root-split.py`, row `CRATE ryo_screen` | Integrator |
| S11 | G1 instructions, program total | +0.2% or less on the same five (gate-nocopy.md:13, :77-78) | the same run, row `TOTAL` | Integrator |
| S12 | G3 allocator calls | no workload above build 139 +0.5% (gate-nocopy.md:15, :88-96) | `price-malloc-calls.py` | Integrator |
| S13 | G2 peak | no workload worse than build 139 beyond its noise floor (gate-nocopy.md:14) | the landing-gate window | Integrator |
| S14 | G4 | 0 `Crossings`, `CountingStore`, `CountingAllocator` symbols in tm, vec, vec_ts, vec_rust (gate-nocopy.md:16) | `nm` | Integrator (gate bead .27) |
| S15 | ten-worker wall cells, held to the floor (M14 prepares per worker) | dagster <= 4,385.3 ms x 1.0115; Django <= 1,898.9 x 1.0190; pandas <= 2,141.9 x 1.0258; fastapi <= 807.1 x 1.0395; hono <= 189.6 x 1.0532; vite <= 328.7 x 1.1055; ripgrep <= 117.7 x 1.0884; clap <= 129.2 x 1.1636 (gate-outcome.md:172-221) | ten workers on CPUs 0-9, window-nine | Integrator |
| S16 | bar-cell rule, every cell | no cell worse than build 139 beyond that cell's measured noise floor: build 139 re-measured in the same window, medians of three passes, floor from the build 139 noise-floor table (never a flat +0.5%); an expected improvement that does not show is OWED (gate-outcome.md:41-53) | the window | Integrator |
| S17 | per-step landing gate | each line of item 6 LANDING GATE holds | `price-root-split.py` at the points | Integrator |
| S18 | expected improvement | none of its own: gate-outcome.md:441 names no screen item; row 13 (one prepared set shared by every worker) is a later perf iteration | - | Integrator |
| S19 | crate bench | prints the three growth measures for every bench | I8 | Integrator (after bead .25 joins) |
| S20 | crate profile | by-crate.json written; no `MISSING` line | I9, I10 | Integrator (after bead .25 joins) |

## 3. Steps

1. CREATE THE CRATE
   Cargo.toml (moves.tsv row 3). MAY IMPORT: the Ryo crates table, tree, symbols, relations, operators, plan,
   programs, language (exactly these 8) and measure (idiomatic-sh-ryo-measure, the injected adapter); outside crates
   at build 139's versions: regex =1.13.1 (the literal glob gate, spec decision 8), smallvec =1.16.3, rustc-hash
   =2.1.3, bumpalo =3.20.3. Never execute, project, matching (each glob and regex is bound through operators'
   `Compare`, handed to `PrepareScreensUseCaseImpl::new`, spec decision 8) or execution_domain.

   ```toml
   [dependencies]       ryo_table, ryo_tree, ryo_symbols, ryo_relations, ryo_operators, ryo_plan, ryo_programs, ryo_language, ryo_measure
                        (package idiomatic-sh-ryo-<name>); regex, smallvec, rustc-hash, bumpalo
   [dev-dependencies]   idiomatic-sh-ryo-table with features ["fixtures"]; idiomatic-sh-ryo-measure with features ["fixtures"]
                        (RecordingInstruments); dhat =0.3.3 (allocation counts); divan =0.1.21 (bench)
   [[bench]] performance, path benches/performance.rs, harness = false
   [features]           fixtures = []   (test-only: gates the screen use case's fixtures, the fake ScreenFile and the
                        contract cases execute runs, and the three ports' fixtures/contract.rs; the parity and
                        crossings tests use it)
   [lints] workspace = true
   ```

   No `pair-diagnostics` feature. The tree (sheet 5t "Files" and 5x; nu-hex 0.4.0; every `<dir>.rs` holds `mod` lines
   only):

   ```text
   idiomatic-sh-ryo-screen/
   ├── Cargo.toml                      # the manifest above
   ├── benches/                         # benchmarks only; never built into the product
   │   └── performance.rs              # both use cases and the three parts at N and 4N (item 6 BENCH)
   ├── tests/                           # integration tests over the fixtures
   │   ├── parity.rs                   # the screen never changes a finding (fixture ScreenFile)
   │   ├── allocations.rs              # no allocation grows with N; facts read in place
   │   ├── crossings.rs                # crossings equal the cells read
   │   └── points.rs                   # every point entered and left
   └── src/                             # the crate's code, laid out by concept
       ├── lib.rs                      # pub mod inbound; pub mod domain; flat re-exports of the types (no use case)
       ├── inbound.rs                  # mod lines
       ├── inbound/                     # the use cases this crate offers
       │   ├── use_cases.rs            # mod lines
       │   └── use_cases/               # one folder per use case
       │       ├── prepare_screens.rs  # mod lines
       │       ├── prepare_screens/    # the per-worker preparation use case
       │       │   ├── interface.rs    # PrepareScreensUseCase
       │       │   ├── use_case.rs     # PrepareScreensUseCaseImpl<P, C, I>
       │       │   ├── types.rs        # ScreenTarget, ScreenLanguage, RelationOffer, Offered, Numbering, Availability
       │       │   └── use_case_test.rs # its tests
       │       ├── screen.rs           # mod lines
       │       └── screen/             # the per-file screen use case
       │           ├── interface.rs    # ScreenUseCase { contents, checks }
       │           ├── use_case.rs     # ScreenUseCaseImpl<C, W, I>
       │           ├── types.rs        # ScreenFile (execute implements it), Verdict, Completeness, ProjectionCoverage,
       │           │                   # Facts, PositionWords, RowsKnown, WordScan, WordMatch, ScreenWord,
       │           │                   # ParseRecovery
       │           ├── use_case_test.rs # its tests
       │           ├── fixtures.rs     # mod lines (feature `fixtures`)
       │           └── fixtures/        # test-only fakes and contract cases (feature `fixtures`)
       │               ├── fake.rs     # a small ScreenFile for tests
       │               └── contract.rs # the cases every ScreenFile implementer runs (execute runs them)
       ├── domain.rs                   # mod lines
       └── domain/                      # the concepts the use cases compose
           ├── screening.rs            # mod lines
           ├── screening/              # the pair decisions both use cases call
           │   ├── interface.rs        # Screening
           │   ├── service.rs          # ScreeningService
           │   ├── service_test.rs     # its tests
           │   ├── types.rs            # LocationColumn, LocatedNodes, Occupancy; ids, inputs, Domain, Need
           │   ├── constants.rs        # SYNTAX, CHILD (compared through ryo_relations catalog words)
           │   ├── node_set.rs         # mod lines
           │   ├── node_set/           # NodeSet: value.rs, value_test.rs
           │   ├── pattern.rs          # mod lines
           │   ├── pattern/            # Pattern, Matcher (bound on first use): value.rs, value_test.rs
           │   ├── screen_requirements.rs # mod lines
           │   ├── screen_requirements/ # ScreenRequirements (the requirement cache): value.rs, value_test.rs
           │   ├── screen_scratch.rs   # mod lines
           │   ├── screen_scratch/     # ScreenScratch: value.rs, value_test.rs
           │   ├── screens.rs          # mod lines
           │   └── screens/            # Screens: value.rs, value_test.rs
           ├── price/                  # public port Price: types.rs, constants.rs, schedule_plan/value.rs,
           │                           # service_test.rs, fixtures.rs, fixtures/contract.rs
           ├── clauses/                # public port Clauses: bound_summary/value.rs, projection/value.rs,
           │                           # service_test.rs, fixtures.rs, fixtures/contract.rs
           ├── witness_run/            # public port WitnessRun: service_test.rs, fixtures.rs, fixtures/contract.rs
           ├── summarize/              # pub(crate): Builder's core; summary/value.rs
           ├── atoms/                  # pub(crate): native, base, symbol, literal, matching, regex, number
           ├── filters/                # pub(crate): same_row, filter, file_test, file_guard, in_branch
           ├── selections/             # pub(crate): select, at_distance, ordered; Builder::step's language-aware arms
           ├── compile/                # pub(crate): the compiler roots and its case table
           ├── optimize/               # pub(crate): collections/passes/{interface.rs, compact, groups, paths, patterns,
           │                           # precheck, project}/item.rs
           ├── projections/            # pub(crate): base, fact_projection, group, required_facts
           ├── predicates/             # pub(crate): predicate, below, above, select, captured_suffix
           ├── guards/                 # pub(crate): guards, possible_rows, Exclusion
           ├── certify/                # pub(crate): the certificates behind Verdict::Answered
           └── evaluate/               # pub(crate): the file pass; types.rs; collections/domains/{interface.rs, tree,
                                       # logic, axes, rows, text, fact}/item.rs
   ```

   Each concept under domain/ other than screening holds interface.rs (one trait) and service.rs, plus
   service_test.rs, types.rs, constants.rs and values as sheet 5x and moves.tsv send them.

   Rules for the tree:
   1. No error type and no errors.rs: neither use case can fail.
   2. Every file within 400 lines (file-length).
   3. No private value beyond sheet 5t's list: every private struct with an inherent impl lands in `Screens`,
      `ScreenScratch`, `ScreenRequirements`, `NodeSet`, `Pattern` or a value of a concept of sheet 5x (`Summary`, `SchedulePlan`,
      `BoundSummary`, `Projection`, `FileSymbols`).
   4. The compiler's `Builder` methods are split across `summarize`, `atoms`, `filters`, `selections`; enums go to
      types.rs, literals to constants.rs.
   5. The moved names that clash with the contract's are renamed (spec decision 14): build 139's struct `Clauses` is
      `ClauseList`, `cost::Price` is `TestPrice`, the compiler concept is `compile` (`Compile`, `CompileService`).

2. MOVE THE CODE (moves.tsv, 124 rows)
   118 rewritten (59 of them new files, source `-`), 2 path-only, 4 left behind = 124. 6,882 build 139 lines without
   tests. Every file is rewritten because its inputs change: typed plan nodes for `FinishStep`, `TreeRead` for
   `NodeTable`, `TextId` for `run.sym`, operators' `Compare` for `ryo_matching`. All sources are at
   2a207464c:crates/ryo/crates/executor/src unless named.

   | Destination | Rows | Source -> destination | Kind | What changes |
   |---|---|---|---|---|
   | Cargo.toml, lib.rs, inbound.rs, inbound/use_cases.rs, domain.rs | 5 | new; executor Cargo.toml and lib.rs restated | 5 new | dependencies as item 1; no `pair-diagnostics` feature and no `VEC_PAIR_*`/`VEC_PAY_PREP` read |
   | inbound/use_cases/prepare_screens/ | 11 | check_session/pairs.rs 13-27, 28-33, 34-167, 427-483; check_session.rs 72-85, 959-974; reader_run/pairs.rs; first.rs 7-47; new module file, interface, use_case_test | 8 rewritten, 3 new | `Checks` fields become the prepared `Screens`; called per worker on its first file of a language (M14; `Retained::merged`); the requirement cache once per rule and language for the loaded `Programs`, shared by every worker (spec decision 9); the use case's `Compare` handed to each `Screens` (decision 8); `reader_declaration(parser)` -> `ScreenLanguage` data; `vocabulary(parser)` over `Option<&L>` -> the two cases of `ScreenTarget`; `Vocab`, `WalkFact`, `Language` -> `ScreenTarget`, `ScreenLanguage`; words interned into the lent dictionary (decision 7) |
   | inbound/use_cases/screen/ | 10 | check_session/pairs.rs 168-352, 353-392; check_session.rs 1179-1183; new module file, interface, types, use_case_test, fixtures, fixtures/fake, fixtures/contract | 3 rewritten, 7 new | `Checks::exclude`, `asked_first`, `exact_locations`: two calls per file, `contents` then `checks` (M15); `asked_first` computed at preparation, read as `Screens::asked_first`; the driver's `Demand` -> `Completeness`; a fake `ScreenFile` and its contract cases |
   | domain/screening/ | 28 | pair_summary.rs 1-40, 41-108, 109-128, 129-153; pair_summary/regexes.rs; exact.rs 1-62; pair_checks.rs 172-376; pair_skip.rs 423-527; check_session/pairs/atoms.rs; check_session/pairs.rs 393-426; reader_run.rs 12-42; first.rs 4-5, 48-50; new module files, interface, node_set/{value, value_test}, pattern/value_test, screen_requirements/{value, value_test}, screen_scratch/value_test, screens/value_test, types | 13 rewritten, 15 new | ids, `Domain` (28 variants), `Need` (12), `Attribute`, `Column`; the compiled witness `Program` without its `RefCell<Scratch>` -> `Screens`; `Table.cells`/`WitnessTables` column storage does NOT move into `ScreenScratch` (M16: the cells are execute's store-table copy, lent by `facts`); `FileSummary` per file and the pattern answers per `TextId` across files in `ScreenScratch` (decision 11); `Atoms::bind` once in `Screens`; regexes.rs's `Pattern`/`Matcher` into `screening/pattern/value.rs`, each bound at its first use from the use case's compiled-pattern memo over `Compare` behind the literal gate, the memo being build 139's `PREPARED` in injected form (decisions 8, 10); `host_executable` via `ScreenFile::facts`; `target_steps`/`domain_steps` through `BoundPrograms::node` and `Crossing.bound` (decision 12); `span_bytes` is `TreeRead::span_of` |
   | the fourteen concepts of sheet 5x | 61 | pair_summary.rs 154-239, 240-529, 530-745, 746-1055, 1056-1334, 1347-1388 + 1470-1481 + 1484-1597 (`Builder::step`'s language-aware arms; operators keeps the rest, L73), 1622-1892; pair_summary/{compact, cost 1-107, 108-206, 207-323, exact 63-314, 315-587, 588-712 + 1026-1061, 713-1025, groups, paths, patterns, precheck, project}.rs; pair_checks.rs 1-171, 377-618, 619-668, 669-764, 765-850, 851-908, 909-1022, 1023-1121, 1122-1162, 1163-1330, 1331-1378; pair_checks/{counts, witness}.rs; pair_skip.rs 1-251, 252-372, 373-422, 528-610; 24 new (the interfaces, optimize/service.rs, passes/interface.rs, the three ports' fixtures.rs and fixtures/contract.rs, price and witness_run service_test.rs) | 35 rewritten, 24 new, 2 path-only (the witness tests to evaluate/service_test.rs, the four content-screen tests to clauses/service_test.rs) | summarize, atoms, filters, selections (with the arms), compile, optimize + passes, price (arrange; `Meter`, `Sample` and the switch-reading `omitted` dropped), projections, predicates, guards, certify (behind `Verdict::Answered`), evaluate + six domain families (`nodes_miss` split by its `Domain` arms, each under 120 lines), witness_run, clauses; `allowed` (pair_checks.rs:1062) read by cursor, not collected; pair_summary.rs:1771-1783 (`VEC_PAIR_METER`, the `PAYREGEX` print) and exact.rs:776-784, :898-905, :906-921 (`VEC_PAY_PREP`/`PAYPROOF`, `VEC_PAIR_TRACE`/`PROVEN`, `VEC_EXACT_DIAG`/`PROOF`) dropped |
   | tests/, benches/ | 5 | new tests/allocations.rs, parity.rs, crossings.rs, points.rs; benches/performance.rs | 5 new | the reader `facts` lends is over execute's store-table copy (M16), allocations counted by `dhat`; the screen never changes a finding; crossings equal the cells read; every point entered; the crate bench |

   Rows: 5 + 11 + 10 + 28 + 61 + 5 = 120 moved, 4 left behind = 124. The dropped `pair-diagnostics` blocks are named
   in moves.tsv rows 3, 41 and 50.

   Left behind (4 rows), and code that is not this crate's:

   | File or range | Why |
   |---|---|
   | host_columns.rs 12-16 (`host_columns::fill`, `supplies`) | application/execute's: rows come through `ScreenFile::facts` |
   | f4ae3bd802 execution_domain operator/contract/presence/types.rs (`PresenceMask`, `InputMask`, `RowFailure`) | domain/operators' `Gate` (spec decision 1) |
   | f4ae3bd802 core file_analysis/gating/service.rs (`gate_rules`) | application/execute's: applicability (decision 5) |
   | f4ae3bd802 execution_runtime file_pass/types.rs 264-271 (`NodeMove::Empty`) | operators' `Run::run`: per-node emptiness (perf row 38) |
   | check_session.rs:1159-1200, 1280-1311; finish/session.rs:546-572 (the gate, the calls, `publish_locations`) | application/execute's |
   | reader_run/packet.rs, host_columns.rs | execute's, behind `ScreenFile` (`executable` is outbound/corpus) |
   | project.rs:134-158 (`witness_columns`) | application/project's; rows through execute's `ScreenFile::facts` |

3. MATCH THE INTERFACE (api.txt, 110 lines)
   The 110 non-comment lines before `# NO LONGER PUBLIC` (44 USE CASES, 48 PORTS, 18 FACTORIES) are the built
   listing.

   | Group | Items |
   |---|---|
   | Use cases | `PrepareScreensUseCase::prepare_screens(&Programs, &ScreenRequirements, &BoundPrograms, ScreenTarget<'_>, &mut impl Intern) -> Screens`; `ScreenUseCase::contents<F: ScreenFile>` and `ScreenUseCase::checks<F: ScreenFile>` (same arguments: `&Screens, &[RuleOrdinal], &F, &mut ScreenScratch, &mut [Verdict]`) |
   | Use-case types | Verdict (Skip, Run, Absent, Answered); ScreenRequirements (Default); Screens (`asked_first`, `requirement_programs`); ScreenScratch (`absent`, `located`, `literal_positions`, Default); ScreenTarget, ScreenLanguage, RelationOffer, Offered, Presence (`pub use ryo_tree::Presence`, L69), Numbering, Availability; LocationColumn, NodeSet (`iter`, `occupancy`), Occupancy, LocatedNodes |
   | Ports | `Price::arrange(&mut WitnessProgram)` and `WitnessProgram`; `Clauses::contents`; `WitnessRun::checks`; `ScreenFile` (Tree, Reader, any_word, facts, complete, parse, path, read_in_part, rows_known, source, text, tree, words) and Completeness, Facts, PositionWords, RowsKnown, WordScan, WordMatch, ScreenWord, ParseRecovery, ProjectionCoverage |
   | Factories (not a contract) | `PrepareScreensUseCaseImpl<P, C, I>` + `new(P, C, I)` (`C: ryo_operators::Compare + Send + Sync + 'static`); `ScreenUseCaseImpl<C, W, I>` + `new(C, W, I)`; `PriceService<I>`, `ClausesService<I>`, `WitnessRunService<I>`, each `new(I)` and Clone |
   | Points | `ScreenPoint` (types.rs) and its `From<ScreenPoint> for PointName`: private, under NO LONGER PUBLIC |

   MUST NOT be public: a pass-mode enum (the two passes are two methods); `Screens::symbols`; the eleven crate-private
   concepts; every item NO LONGER PUBLIC lists with its reason.

4. WIRE ITS DEPENDENCIES

   | Constructor | Takes | Composed by |
   |---|---|---|
   | `PrepareScreensUseCaseImpl::new(P, C, I)` | `P: ryo_screen::domain::price::interface::Price`; `C: ryo_operators::Compare + Send + Sync + 'static` (the edge's `CompareService`); `I: ryo_measure::instruments::interface::Instruments` | edges/cli (`resources::run`), edges/sdk (`Linter::new`, `query::run`); handed to application/execute |
   | `ScreenUseCaseImpl::new(C, W, I)` | `C: Clauses` (contents pass); `W: WitnessRun` (checks pass); the adapter | the same edges; handed to application/execute |
   | `PriceService::new(I)`, `ClausesService::new(I)`, `WitnessRunService::new(I)` | the adapter | the same edges, passed into the two use cases |

   All generic (form A). The file is `F: ScreenFile`, generic per call, so no call is virtual. The one `dyn` is the
   comparison each `Screens` keeps (`Arc<dyn Compare + Send + Sync>`), called once per pattern at its first use and
   never per word (spec decision 8). Relations' `CatalogService` and `DescriptionService` are stateless unit services,
   named where called (`DescriptionService::default().class_of(..)`, `CatalogService::default().tree_reading(..)`;
   domain/relations/spec.md section 9, L60).

   Never built or reached for by the crate itself:
   1. a `PriceService`, `ClausesService` or `WitnessRunService` inside a use case (they come through `new`); the adapter
      is never handed to a crate-private service;
   2. a store, a `FileFacts`, or a dictionary in any call but `prepare_screens` (lent within that one call, decision 7);
   3. a column copied out of the store; one `Screens` shared across workers;
   4. `host_columns`, `Layout`, a language crate, execute or project;
   5. a clock (`thread_cpu`, `cpu_time`, `Instant::now`), a `Meter`, a `const PROFILE`;
   6. a global, static, thread-local (build 139's per-thread `PREPARED` becomes the use case's memo, spec decision
      10), `RefCell` or `Rc` (PATTERN.md section 7; `checks/check-di.py` passes as written). The two locks are build
      139's: the requirement cache's inside `ScreenRequirements`, handed in per call (decision 9), and the
      compiled-pattern memo's in `PrepareScreensUseCaseImpl` (decision 10), each taken once per rule or pattern on its
      first use, never per file or row.

   No flags: no cargo feature but the test-only `fixtures`; no environment read; no mode or boolean argument that
   picks an algorithm; no cfg switch (cfg(test) only). Build 139's flags in this code and what replaces them:

   | Build 139 flag | Where | Replaced by |
   |---|---|---|
   | cargo feature `pair-diagnostics` | executor Cargo.toml:50 | left behind; the phase clock becomes the `screen.prepare.*` points |
   | `VEC_PAIR_METER`, `VEC_PAIR_TRACE`, `VEC_PAIR_OMIT`, `VEC_PAIR_FULL`, `VEC_PAY_PREP`, `VEC_EXACT_DIAG` | pair_summary.rs:1711, :1771-1783, :1877; cost.rs:244; exact.rs:776-784, :898-905, :906-921 | left behind; the counters become the injected adapter's points |
   | a pass-mode argument picking contents or checks | the screen call | two methods, `contents` and `checks` |
   | `Meter`, `Sample`, `phase(..)` clock, `const PROFILE` | cost.rs 207-323, pair_summary.rs, pair_checks.rs | dropped; points through the injected adapter |

   Swappable parts instead: `Price` (preparation's arrange), `Clauses` (the contents pass), `WitnessRun` (the checks
   pass). Measuring: 14 points through the injected adapter; six are per step (per file) and have landing-gate lines;
   none sits inside a per-element or per-token loop. Default compositions pass `ryo_measure::InstrumentsOff`.

5. WRITE THE TESTS (tests.tsv, 34 rows)
   7 carried, 27 new = 34 (33 in this crate; row 26 is the listing check run by listing-diff.py). Main's gating test
   goes to application/execute (decision 5). Row numbers count the header of tests.tsv as row 1, so the tests are
   rows 2-31.

   | Test (tests.tsv row) | Proves | Kind |
   |---|---|---|
   | `a_missing_shape_leaves_word_projection_unasked` (2), `incomplete_alternatives_cannot_prove_absence` (3), `programs_share_a_clause_and_reset_its_answer_for_a_new_version` (4), `projection_keeps_codes_outside_the_dense_prefix` (5) (clauses/service_test.rs) | the content screen as today | carried |
   | `a_partial_read_leaves_no_word_or_row_in_the_next_file` (6), `absent_symbol_matches_the_empty_literal_and_keeps_its_identity` (7), `reserved_reason_has_a_spelling_but_does_not_equal_a_literal_with_that_spelling` (8) (evaluate/service_test.rs) | the witness screen as today | carried |
   | `the_screen_never_changes_a_finding` (9, tests/parity.rs); `answered_rows_equal_evaluated_rows` (10, decision 2) | findings never change | new |
   | `the_contents_pass_reads_no_fact_and_its_skips_stand` (11) | the two passes (M15) | new |
   | `a_screened_relation_is_read_in_place` (12, tests/allocations.rs); `screen_crossings_equal_the_cells_read` (13, tests/crossings.rs); `screen_allocations_independent_of_n` (28, N and 4N) | hot data read in place | new |
   | `unknown_facts_never_skip` (14), `a_partial_read_never_skips_nor_answers` (15), `probes_never_fill` (16) | the `ScreenFile` guards | new |
   | `a_clause_word_and_a_file_word_share_one_id` (17), `screens_prepared_per_worker_answer_alike` (18), `prepare_builds_and_screen_builds_nothing` (19) | preparation per worker (M14) | new |
   | `witness_compiler_case_table` (20), `asked_first_is_fixed_at_prepare` (21), `node_set_iterates_each_position_once` (22), `a_scratch_keeps_no_file_state_of_the_last_file` (23), `screen_writes_no_row` (25) | the compiler and the values | new |
   | `a_second_file_reuses_the_pattern_answers` (32), `a_pattern_binds_once_at_first_use` (33), `requirements_computed_once_per_rule_and_language` (34) | the caches that carry perf rows 21 and 49 (decisions 8 to 11) | new |
   | `a_recovered_parse_runs_no_witness_screen` (35) | the checks pass on a recovered parse (decision 15) | new |
   | `screen_file_contract` (24, the cases execute runs); `price_service_passes_the_price_contract` (29), `clauses_service_passes_the_clauses_contract` (30), `witness_run_service_passes_the_witness_run_contract` (31) | the contracts | new |
   | nodes leave as a NodeSet (26, checks) | the listing | new |
   | `screen_enters_every_point` (27, tests/points.rs) | measuring | new |

6. PROFILE
   TAKES INSTRUMENTS: `PrepareScreensUseCaseImpl::new`, `ScreenUseCaseImpl::new`, `PriceService::new`,
      `ClausesService::new`, `WitnessRunService::new`: each `I: ryo_measure::instruments::interface::Instruments`
      (generic, never dyn), or `E::Instruments` of its environment; the edge hands a clone of its adapter
         (`ryo_measure::InstrumentsOff` in the product and gate
      images)
   POINTS: `screen.prepare_screens` (`PrepareScreens`); `screen.prepare.live` (`PrepareLive`); `screen.prepare.proof`
      (`PrepareProof`); `screen.prepare.rows_and_skips` (`PrepareRowsAndSkips`); `screen.prepare.roots`
      (`PrepareRoots`); `screen.prepare.arrange` (`PrepareArrange`); `screen.prepare.bind_clauses`
      (`PrepareBindClauses`); `screen.prepare.bind_atoms` (`PrepareBindAtoms`); `screen.screen.contents`
      (`ScreenContents`) (per step); `screen.contents.populate` (`ContentsPopulate`) (per step); `screen.screen.checks`
      (`ScreenChecks`) (per step); `screen.checks.row_guards` (`ChecksRowGuards`) (per step); `screen.checks.witness`
      (`ChecksWitness`) (per step); `screen.checks.exact` (`ChecksExact`) (per step)
   NOT MEASURED AT A POINT: each place below is per element or per token; measured out of process by crate
      engine-relation skip (`Description::class_of`): none: per-element
      step compiler (`Builder::step`, domains, needs): none: per-element
      one witness test (`File::pass`, `pass_miss`): none: per-element
      node-set evaluation (`nodes_miss`, six domain families): none: per-element
      regex and glob tests (`Matcher::is_match`): none: per-token
      distinct-word scan (`FileSymbols::any`): none: per-token
      per-family test counters (`Meter`, `Sample`, PAY lines): none: per-element
      each rule's verdict (`Skip`, `Run`, `Absent`, `Answered`): none: per-element; counted as rows in (rules screened)
         and rows out (rules left `Run`) at `screen.screen.contents` and `screen.screen.checks`, and by execute's
         `CHECK_SESSION` `skipped`, `certified`
   SWAPPABLE PARTS: prepare phase "arrange": `Price::arrange`, the cost order -> `screen.prepare.arrange` (the paths
      pass after it is optimize's, inside `screen.prepare_screens`, spec decision 13); trait
      `Price` (domain/price/interface.rs); contents pass (`FileSummary::excludes`) -> `screen.screen.contents`; trait
      `Clauses` (domain/clauses/interface.rs); checks pass (`Checks::exclude`) -> `screen.screen.checks`; trait
      `WitnessRun` (domain/witness_run/interface.rs)
   OWNS: P32 (`bound_proofs`, `certified_pairs`, `literal_positions`, `requirement_programs`, `requirement_bindings`)
   BENCH: benches/performance.rs (divan, harness = false) through the crate's public `new` with `InstrumentsOff::new()`
      and its `fixtures`: `prepare_screens/*`, `screen/*`, `price/arrange`, `clauses/contents`, `witness_run/checks`,
      each at N and 4N printing ns-per-element, ns-per-element-4n, growth-percent
   LANDING GATE:
      `screen.screen.contents`, `screen.contents.populate` (per file): +0.2% instructions or less against build 139 on
         fastapi and dagster, with InstrumentsOff.
      `screen.screen.checks`, `screen.checks.row_guards`, `screen.checks.witness`, `screen.checks.exact` (per file):
         +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff.
      The two injected per-file seams (`Clauses::contents`, `WitnessRun::checks`, generic, never `dyn`): +0.2%
         instructions or less against build 139 on fastapi and dagster, with InstrumentsOff.
   MAY IMPORT: table, tree, symbols, relations, operators, plan, programs, language, measure
      (idiomatic-sh-ryo-measure); for tests idiomatic-sh-ryo-measure with features ["fixtures"] (RecordingInstruments)
         and dhat (allocation counts)
   DONE WHEN: I8, I9, I10

7. HOLD THE PERFORMANCE

   | Perf gain (perf-gains.tsv row) | Where | Depends on |
   |---|---|---|
   | 11: empty-answer verifier removed from screening | screen use case | `Verdict` is final: no verify call on `ScreenUseCase`; execute answers a `Skip` empty without evaluating it, unless a partial read found after the screen reaches the rule (check_session.rs:1524) |
   | 19: pair screen across the session (22.34 -> 17.04 CPU-s; pairs 557,238 -> 199,111) | prepare_screens | `prepare_screens` per worker on its first file of a language (M14), the merged screen of the worker's admitted rules, read by every file of the worker |
   | 21: literal glob compiled once, answer reused per interned word (57.226 -> 36.237 CPU-s) | prepare_screens, screening/pattern, ScreenScratch | clause words bound to `TextId`s once per worker; each pattern bound once per `Screens` at its first use from the use case's memo over `Compare`, compiled once per linter (decisions 8, 10); answers kept per `TextId` in the worker's `ScreenScratch` across its files (decision 11) |
   | 28: pair decisions for two more languages (hono 19,716 -> 4,196 pairs) | prepare_screens types | `ScreenLanguage` is data; `SYNTAX`/`CHILD` are catalog names through `ryo_relations` |
   | 29: first-half tests ordered by cost (Django 9.93 -> 8.91) | price/ | the order fixed inside `Screens` at preparation (`Price::arrange`); the screen never looks a cost up |
   | 35: step summaries decide pairs (Django 11.60 -> 9.10) | prepare_screens | `PreparedProgram::{gate, summary}` read from the plan's steps |
   | 49: requirement cache per prepared program and reader (5,110 -> 552) | prepare_screens | a rule's file requirements computed once per rule and language for the loaded `Programs`, shared by every worker under one lock (decision 9); only `BoundSummary::bind` per worker |
   | 12 (through `ScreenFile`): fill on first use | ScreenFile port | `facts` fills on the first ask; `rows_known`, `read_in_part`, `any_word` never fill |
   | 24 (through `asked_first`): one provider call per file | Screens | `Screens::asked_first` |

   Row 38 is execute's. Rows 26 and 46 were lost on build 139. Row 13 (one prepared set shared by every worker) is
   not carried, since M14 prepares per worker; it is a later perf iteration. The port is crossed once per relation
   per file; no `dyn`; fact cells are read in place. The `CHECK_SESSION` names `screen`, `bound_proofs`, `skipped`,
   `certified` stay (execute times and counts them); `literal_positions` and `requirement_programs` are read from
   this crate (`ScreenScratch::literal_positions`, `Screens::requirement_programs`) into execute's counters.

   Mechanisms it must not change (mechanisms.md): M14 (prepare per worker, once per language, on execute's first file of
   the language in the worker; the requirement cache once per rule and language for the loaded `Programs`; patterns
   bound on first use in `Screens`; pattern answers in the worker's `ScreenScratch`);
   M15 (two calls per file, `contents` before execute's fill, `checks` after); M16 (`facts` reads execute's
   store-table copy, lent, never copied here).

   | Benchmark | Proves | Command | Who |
   |---|---|---|---|
   | the crate's `benches/performance.rs` (divan) | `prepare_screens/*`, `screen/*`, `price/arrange`, `clauses/contents`, `witness_run/checks` grow linearly; Asymptote `performance/screen` lock entries | `cargo bench -p idiomatic-sh-ryo-screen --bench performance -- --sample-count 3`: exits 0, three growth measures per bench | Integrator |
   | linter parity (12,770 of 13,167; 2,644 of 2,687; 1,015 of 1,015) | the screen changes no finding | `ONE_PATH_IMAGES=/workspaces/idiomatic-target/screen-landing-images TIP_TREE=$(git rev-parse --show-toplevel) TIP_PYTHON_PACK=$(git rev-parse --show-toplevel)/crates/ryo/crates/languages/idiomatic-sh-ryo-python/benchmarks/linters/ruff python3 /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/three-scores.py gate$(git rev-parse --short=9 HEAD)` (benchmarks/brief.md item 7): prints `SCORES ruff 12770 of 13167 \| oxlint 2644 of 2687 \| clippy 1015 of 1015` | Integrator (once benchmarks joins) |
   | landing gate (pairs, parity, findings) | pairs asked equal to build 139 (rows 19, 35, 28) | check I4: "step 4 exit 0", pair counts equal | Integrator |
   | 12-workload findings check | findings identical to build 139 | `bash /workspaces/ryo-poc-evidence/next/build/ports/short-check.sh $(git rev-parse HEAD)`: every step PASS, exit 0 | Integrator |
   | bar-table window (window-nine) | ten-worker wall cells held at build 139 | `bash /workspaces/ryo-poc-evidence/next/build/codex/lane.sh window bash /workspaces/ryo-poc-evidence/next/build/tm-int/scripts/window-nine.sh gate-screen "b139=$REFERENCE_IMAGES@$REFERENCE_REVISION,new=/workspaces/idiomatic-target/screen-landing-images@$(git rev-parse HEAD)"`: each cell at build 139 or better beyond its noise floor | Integrator |
   | price line by crate | G1: ryo_screen, the total, the per-step points' landing gate | check I5: within +0.2% | Integrator |
   | allocator calls | G3 | check I6: within +0.5% | Integrator |
   | allocation tests | per-file allocations constant at N and 4N; fact cells read in place; crossings equal the cells read | `cargo test -p idiomatic-sh-ryo-screen --features fixtures --test allocations --test crossings`: passes | Builder (where no stub is reached), Integrator |

   The lint images (`vec`, `vec_ts`, `vec_rust`, `tm`) run the screen end to end through the SDK and name nothing
   here.

8. TASTEMAKER (tm-entries.md)

   | Entry | What it holds |
   |---|---|
   | `crate-screen` | the crate at crates/application/idiomatic-sh-ryo-screen |
   | `nu-hex-screen` | nu-hex 0.4.0, with concept 0.2.1 for `domain/screening` |
   | `internal-package-allowlist` | screen's Cargo.toml: the 8 crates and measure |
   | `static-domain-interfaces` | domain interfaces called statically (5c) |
   | `no-cell-copies` | no `Vec<CellWord>` here (6a) |
   | `test-only-features` | this crate's `fixtures` (6a) |
   | `crate-layers` | screen < execute |
   | `no-public-options` 0.3.0 | no `Option` in a public signature (section 4) |
   | `service-takes-instruments`, `instruments-composed-at-edge`, `no-local-timing` | measuring through the injected adapter only (section 10b) |

## 4. Checklist

| Line | This crate's pass condition | How to verify | Who |
|---|---|---|---|
| A1 | api.txt has USE CASES, PORTS, FACTORIES, then NO LONGER PUBLIC | the four section heads of api.txt, in order | Builder |
| A2 | each use case one trait named like its directory | `PrepareScreensUseCase` (prepare_screens/), `ScreenUseCase` (screen/, two methods, with the `ScreenFile` contract cases); `Price`, `Clauses`, `WitnessRun` are ports | Builder |
| A3 | each port declared by the crate that uses it | the three parts used by the use-case impls; `ScreenFile` used by `contents`/`checks` | Builder |
| A4 | an implementer has everything public | execute implements `ScreenFile` and reads `ScreenScratch::{absent, located}`, `LocatedNodes`, `NodeSet` | Builder |
| A5 | everything else private, with a reason | NO LONGER PUBLIC items are `pub(crate)` or gone (item 3) | Builder |
| A6 | one factory per adapter; only edges call factories | one `new` per impl or service (api.txt FACTORIES and the constructors after it) | Builder |
| A7 | built API equals api.txt | `cargo public-api` + `listing-diff.py ryo_screen` prints nothing | Builder |
| B1 | no public Option | `python3 C/checks/check-plain.py C` | Builder |
| B2 | no bare primitives | the same script (WordMatch, Occupancy, Presence, ProjectionCoverage in place of bool) | Builder |
| B3 | one definition per concept | `python3 C/checks/check-types.py C` | Builder |
| B4 | enums list variants, structs fields | built listing equals api.txt | Builder |
| B5 | no layout word in a signature | no mask, row, column or slot word; nodes cross as `NodeSet`, `Position` | Builder |
| C1 | long-lived dependencies injected once through `new` | item 4 | Builder |
| C2 | no store in a method | `python3 C/checks/check-di.py C` | Builder |
| C3 | methods take only what they act on | `&mut impl Intern` only in `prepare_screens`, lent within the call; the passes take the file, scratch, verdicts | Builder |
| C4 | injected types generic | `PrepareScreensUseCaseImpl<P, I>`, `ScreenUseCaseImpl<C, W, I>` (form A) | Builder |
| C5 | `dyn` only where crossed once | no `dyn` on the listing; `F: ScreenFile` generic | Builder |
| C6 | only edges name concrete implementations | the services composed only by the edges | Builder |
| C7 | a test drives the crate through fakes | rows 11, 14-16, 25 over a counting fixture `ScreenFile`; row 24 the contract cases | Builder |
| D1 | spec matches namespace | `nu-hex-screen` (nu-hex 0.4.0), `crate-screen` | Integrator (tm check) |
| D2 | files are concept dir + primitive | `python3 C/checks/check-files.py C`; your tree equals item 1 | Builder |
| D3 | one trait per concept in interface.rs, impl in service.rs | sheet 5x, 5t | Builder |
| D4 | no file over 400 lines; no catch-all names | `find src -name '*.rs' -exec wc -l {} +`; Tastemaker | Builder, Integrator (tm check) |
| D5 | imports only allowed; IMPORTS = MAY IMPORT | check I1; `check-graph.py` | Integrator |
| E1 | no open tm-entries.md section 5.15 row | V3, V17, V33, V52, V58, V79 FIXED | Builder |
| E2 | crate-screen and its spec entry at the new path | tm-entries.md:89-93 (allowlist with measure) | Builder |
| E3 | rules with old paths re-pointed | no rule hard-codes an old executor path for this crate | Builder |
| E4 | new rules drafted | no-cell-copies, static-domain-interfaces, test-only-features, the 10b rules | Builder |
| F1 | every live gain names a listing item | item 7 table | Builder |
| F2 | hot data stays in the store | `ScreenFile::Reader<'r>: TableRead + Copy`; no owned cell list; `allowed` read by cursor | Builder |
| F3 | allocation and crossing tests listed | rows 12, 13, 28 | Builder |
| F4 | gate cells, bar-cell rule, G1, improvements stated | section 2 (S10-S18) and item 7 | Builder |
| G1 | every benchmark reaching this crate still builds and measures the same | item 7 benchmarks; sheet section 8 | Integrator |
| G2 | stderr keys and tracing events still produced | `CHECK_SESSION` `screen`, `bound_proofs`, `skipped`, `certified`, `literal_positions`, `requirement_programs` still printed (execute counts them) | Integrator |
| H1 | Owns is one thing | spec.md section 1; sheet section 1 | Builder |
| H2 | each lever changeable inside the crate | L22 ONE-CRATE (levers.md:67); L20, L7 later iterations | Builder |
| I1 | no open choice; DONE WHEN lines are commands | `python3 C/checks/check-workorders.py C` | Builder |
| I2 | moves.tsv covers every file | `coverage.py`; 108 rows accounted for in item 2 | Builder |
| I3 | tests.tsv carries every old test | rows 2-8 carry the 7 old tests; contract cases rows 24, 29-31 | Builder |
| I4 | every DONE WHEN command runs as written | section 5: every row has a command and a Passes when | Builder |
| I5 | contracts compile together | stub workspace 0 errors 0 warnings | Builder |
| J1 | quoted signatures match the code | `check-quotes.py` | Builder |
| J2 | no trait without a fate | `check-ledger.py` | Builder |
| J3 | spec matches the listing | spec.md section 5 factories with the parts and the adapter | Builder |
| K1 | dataflow.dot nodes and edges match | the edges build both use-case factories and `PriceService::new`, `ClausesService::new`, `WitnessRunService::new` (dataflow.dot:57, :60, :63) | Builder |
| K2 | dataflow.py passes | `python3 C/checks/dataflow.py` | Builder |
| K3 | composition probe type-checks | stub workspace with the probe, 0/0 | Builder |
| L1 | no language concept | `leaks.py` | Builder |
| L2 | no linter or benchmark rule concept | `leaks.py` | Builder |
| L3 | relations and words come from a language | tree-read relations are the catalog's; `ScreenLanguage` data | Builder |
| L4 | no benchmark pack read | `leaks.py`, `check-graph.py` | Builder |
| M1 | new semantic families need no contract change | relations through `ScreenFile::facts(Relation)` and `ScreenLanguage.relations` | Builder |
| M2 | nothing assumes a parser-filled relation | `Facts`, `RowsKnown`, `read_in_part` say nothing of who fills | Builder |
| M3 | repository-wide answers reach rules | `Verdict::Absent` carries cross-file inputs | Builder |
| M4 | a whole-program phase could be added | per worker and per file; reads whatever the file lends | Builder |
| M5 | nothing semantic folded or dropped | `Facts::Unknown` and a partial read never give `Skip` (rows 14, 15) | Builder |
| N1 | wall time | crate profile `P1-wall` | Integrator |
| N2 | CPU time | crate profile `P2-cpu` | Integrator |
| N3 | phase clocks | n/a: produces none of the seven phase clocks; execute times it | - |
| N4 | start-up keys | n/a: no start-up (P4 n) | - |
| N5 | warm and one edit | n/a: no warm or edit figure (P5 n) | - |
| N6 | CPU samples | `P6-samples` lists ryo_screen | Integrator |
| N7 | off-CPU per point | clock rows carry `off_cpu_ns` | Integrator |
| N8 | call time per point | clock rows carry `calls cpu_ns self_cpu_ns wall_ns` | Integrator |
| N9 | latency distribution | clock rows carry `p50_ns p90_ns p99_ns max_ns` | Integrator |
| N10 | thread utilisation | n/a: no workers of its own | - |
| N11 | start-up by crate | `P12-startup-ir` lists ryo_screen | Integrator |
| N12 | instructions, G1 +0.2%, PRICE_BY_CRATE command | check I5 | Integrator |
| N13 | inclusive instructions and calls | `P14-inclusive`; counts rows carry `calls` | Integrator |
| N14 | cache misses | `P15-cache-misses` | Integrator |
| N15 | branch mispredictions | `P16-branch-misses` | Integrator |
| N16 | hardware counters | cycles and IPC, or `unsupported` | Integrator |
| N17 | peak RSS | `P18-peak-rss` | Integrator |
| N18 | peak heap | `P19-peak-heap`; G2 | Integrator |
| N19 | heap at peak by crate | `P20-heap-at-peak` | Integrator |
| N20 | allocator calls, G3 | `P21-alloc-calls`; allocations rows carry `allocs`; check I6 | Integrator |
| N21 | allocated bytes | `P22-alloc-bytes`; rows carry `alloc_bytes` | Integrator |
| N22 | allocations independent of N | `screen_allocations_independent_of_n` (row 28) passes | Builder, Integrator |
| N23 | cell crossings | `screen_crossings_equal_the_cells_read` (row 13) passes: `owned_cell` 0, reads in place | Builder, Integrator |
| N24 | retained bytes | n/a: keeps no answers past the run | - |
| N25 | page faults | the crate's profile reports them | Integrator |
| N26 | context switches | the crate's profile reports them | Integrator |
| N27 | CPU migrations | the crate's profile reports them | Integrator |
| N28 | system calls by crate | `P29-syscalls`: 0 (no I/O in the crate) | Integrator |
| N29 | file bytes by crate | `P30-io-bytes`: 0 | Integrator |
| N30 | kept-store size | n/a: keeps no records | - |
| N31 | session counters | `literal_positions` and `requirement_programs` read from `ScreenScratch`/`Screens` into execute's counters; `CHECK_SESSION live` still prints them | Integrator |
| N32 | node counters | n/a: counts no node runs | - |
| N33 | rows in and out | rows in (rules screened) and out (rules left `Run`) at `screen.screen.contents` and `screen.screen.checks` | Integrator |
| N34 | outcomes | each verdict counted as rows in and out of the two pass points and by execute's `skipped`, `certified` | Integrator |
| N35 | growth at N and 4N | BENCH line of item 6 | Integrator |
| N36 | micro-bench of every use case and service method | `prepare_screens/*`, `screen/*`, `price/arrange`, `clauses/contents`, `witness_run/checks` | Integrator |
| N37 | per-rule compile and case times | n/a: compiles no rules (P38 n) | - |
| N38 | binary size by crate | `P39-binary-bytes` | Integrator |
| N39 | compile time by crate | `P40-compile-s` | Integrator |
| N40 | tool: clock | clock row per point in the metered run; none with InstrumentsOff | Integrator |
| N41 | tool: allocations | allocations row per point | Integrator |
| N42 | tool: counts | counts row per point; `screen_enters_every_point` passes | Builder (test), Integrator (run) |
| N43 | tool: trace | a trace span per point | Integrator |
| N44 | tool: instructions | Callgrind trace at the points holds only them | Integrator |
| N45 | tool: samples | point markers in the perf run | Integrator |
| N46 | tool: heap | heap row per point | Integrator |
| N47 | tool: hardware | hardware row or `unsupported` | Integrator |
| N48 | run counters only through the adapter | n/a: reads no run counter; the `CHECK_SESSION` keys are execute's | - |
| N49 | every service `new` takes the adapter, generic; never handed to a crate-private service | api.txt factories; `profiling.py static application/screen` | Builder |
| N50 | `ScreenPoint` and its From (private); no `PointName(` outside types.rs | api.txt NO LONGER PUBLIC; `git grep -n 'PointName(' -- src` only in types.rs | Builder |
| N51 | no point in a per-element or per-token loop | NOT MEASURED AT A POINT lines of item 6 | Builder |
| N52 | swappable parts injected | `Price`, `Clauses`, `WitnessRun` through `new` | Builder |
| N53 | only edges pick the tools | check B6 for `pair-diagnostics`, `VEC_` .. `Meter` prints nothing; `profiling.py static` | Builder |
| N54 | zero cost off | gate images compose `InstrumentsOff`; G1, G4 and G5 at the gate | Integrator |
| N55 | per-step points have a landing gate | LANDING GATE lines of item 6; `profiling.py static` | Builder (static), Integrator (run) |
| N56 | brief has its PROFILE item | item 6; `profiling.py static application/screen` prints nothing | Builder |
| N57 | IMPORTS and MAY IMPORT name measure | sheet.md section 9 IMPORTS; item 6 MAY IMPORT | Builder |
| N58 | no withdrawn design on the listing | `profiling.py static` | Builder |
| N59 | the crate appears in every per-crate measure | `profiling.py outputs /tmp/ryo_screen-profile --crate ryo_screen` prints no MISSING | Integrator |

## 5. Done when

9. DONE WHEN:

### Builder checks (in your worktree, against the stubs; these finish the bead)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| B1 | the crate compiles with every warning as an error | `RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-screen --all-targets --all-features --offline` | exits 0 with no warning |
| B2 | the public interface equals api.txt | see B2 below | prints nothing (rustdoc JSON of the crate may stand in for the text; listing-diff.py normalises paths, whitespace and notations) |
| B3 | every test that reaches no stub body passes | `cargo test -p idiomatic-sh-ryo-screen --features fixtures --no-fail-fast` | none ignored; each failing test panics at a stub's `todo!()` (a path under the stub workspace) and build-notes.md lists it by name as STUB-GAP |
| B4 | the 33 tests of tests.tsv whose destination is in this crate exist | see B4 below | prints nothing |
| B5 | clippy is clean | `cargo clippy -p idiomatic-sh-ryo-screen --all-targets --all-features -- -D warnings` | exits 0 |
| B6 | no diagnostics feature, switch, clock or meter is left | see B6 below | prints nothing |
| B7 | `Screens` is Send + Sync, keeps no words of its own and no thread-local | see B7 below | prints nothing |
| B8 | the PROFILE item and the listing agree | `python3 $C/checks/profiling.py static application/screen` | prints nothing |

```bash
# B2: list the built crate's public items and compare them with api.txt.
cargo public-api -p idiomatic-sh-ryo-screen -sss > /tmp/ryo_screen.api && \
  python3 $C/checks/listing-diff.py ryo_screen /tmp/ryo_screen.api
# B4: every tests.tsv test whose destination is in this crate is in the built test list.
cargo test -p idiomatic-sh-ryo-screen --features fixtures -- --list > /tmp/screen-tests.txt; \
  awk -F'\t' 'NR > 2 && $4 ~ /^crates\// {print $3}' $C/application/screen/tests.tsv | sort -u \
  | while read t; do grep -q "$t: test" /tmp/screen-tests.txt || echo "MISSING $t"; done
# B6: build 139's diagnostics feature, switches, clocks and meters stay behind.
git grep -n -E 'pair-diagnostics|VEC_|PAYREGEX|PAYPROOF|PROVEN|thread_cpu|cpu_time|Instant::now|const PROFILE|Meter\b' \
  -- crates/ryo/crates/application/idiomatic-sh-ryo-screen
# B7: no cell copy, bit mask, old tree type, run dictionary, thread-local or RefCell in Screens (its patterns bind once
# through a OnceLock, spec decision 8).
git grep -n -E 'RefCell|Rc<|Mutex|thread_local|Vec<CellWord>|&\[u64\]|NodeTable|run\.sym' \
  -- crates/ryo/crates/application/idiomatic-sh-ryo-screen/src/domain/screening/screens
```

### Integrator checks (bead .26, when the crate joins the integration branch; not yours)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| I1 | the crate imports exactly MAY IMPORT | `cargo tree -p idiomatic-sh-ryo-screen -e normal --depth 1 --prefix none \| sort -u` | lists exactly the 8 Ryo crates of MAY IMPORT, idiomatic-sh-ryo-measure and regex, smallvec, rustc-hash, bumpalo |
| I2 | every tests.tsv test passes against the real crates | `cargo test -p idiomatic-sh-ryo-screen --features fixtures` | passes, no test ignored |
| I3 | Tastemaker passes on the crate | `(cd crates/ryo && tm check crates/application/idiomatic-sh-ryo-screen)` | exits 0 with the tree-built tm |
| I4 | findings, parity and pairs asked equal build 139 | see I4 below | prints "step 4 exit 0", and its pair counts equal build 139's (row 19 199,111; row 35 Django 111,944; row 28 hono 4,196) |
| I5 | instructions within +0.2% of build 139 (gate G1) | see I5 below | prints the ryo_screen row no more than +0.2% against build 139 for each project and no BREACH line |
| I6 | allocator calls within +0.5% of build 139 (gate G3) | see I6 below | prints MALLOC no more than +0.5% on each and no BREACH line |
| I7 | the twelve workloads equal build 139's | `bash /workspaces/ryo-poc-evidence/next/build/ports/short-check.sh $(git rev-parse HEAD)` | prints PASS for every step and exits 0 |
| I8 | the crate bench runs at N and 4N | `cargo bench -p idiomatic-sh-ryo-screen --bench performance -- --sample-count 3` | exits 0 and prints the three growth measures for each bench |
| I9 | the crate appears in every per-crate measure | `benchmark-collector profile crate:ryo_screen --by-crate --observers all --out /tmp/ryo_screen-profile` | exits 0 and writes /tmp/ryo_screen-profile/by-crate.json |
| I10 | no per-crate measure is missing | `python3 $C/checks/profiling.py outputs /tmp/ryo_screen-profile --crate ryo_screen` | prints nothing |

```bash
# I4: build the landing images, then run the landing gate against build 139.
bash /workspaces/ryo-poc-evidence/next/build/ports/images.sh $(git rev-parse HEAD) \
  /workspaces/idiomatic-target/screen-landing-images && \
  bash /workspaces/ryo-poc-evidence/next/build/ports/landing/landing-gate.sh $(git rev-parse HEAD) \
  $(git rev-parse --show-toplevel) /workspaces/idiomatic-target/screen-landing-images
# I5: instruction counts by crate on each gate workload, compared with build 139 (gate-nocopy.md G1).
for p in fastapi dagster hono ripgrep root; do
  PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 $S/price-root-split.py "$(git rev-parse --short=9 HEAD)" || echo "BREACH $p"
done
# I6: allocator calls on each gate workload, compared with build 139 (gate-nocopy.md G3).
for p in fastapi dagster hono ripgrep root; do
  python3 $S/price-malloc-calls.py "$(git rev-parse --short=9 HEAD)" $p || echo "BREACH $p"
done
```

## 6. If the work order is wrong

1. Stop on that item only.
2. Write the exact fix (file, line, replacement text) in C/application/screen/build-notes.md beside this brief.
3. Carry on with the rest. The PM folds the fix into the contracts; never edit them yourself.

## 7. Do not

10. DO NOT:

| Rule |
|---|
| add a public item or change a line of api.txt; remove a contract |
| use `Option` in a public signature, a bare primitive, or a silenced lint (`#[allow]`, `#[expect]`) |
| take a dictionary in any call but `prepare_screens` (decision 7), or a store or a `FileFacts` in any call; read a word's text other than through `ScreenFile::text` |
| copy a column out of the store |
| add a cargo feature or read an environment switch (`pair-diagnostics`, `VEC_PAIR_*`, `VEC_PAY_PREP` stay behind); read a clock |
| hand the measuring adapter to a crate-private service |
| prepare anything per file but a pattern's bind at its first use (decision 8), or share one `Screens` across workers (M14); compute a rule's file requirements per worker (decision 9) |
| screen both passes in one call, or add a pass-mode argument (M15) |
| read `host_columns`, `Layout` or a language crate |
| decide rule applicability (execute's) |
| add a verify call after `Verdict` |
| time, count or trace anything outside the injected adapter; import a profiling-tool crate; build an adapter or a tool inside the crate |
| put a point inside a per-cell, per-row, per-element or per-token loop |
| touch anything outside your crate folder, the files moves.tsv names, and build-notes.md; touch another crate, the workspace manifest or lock, `main`, CI, or the contracts |

Decisions this page applies (spec.md section 10):

1. The operator's part of screening is read from operators' `Gate`/`StepSummary` and each node's `call`/`inputs`; the
   language-aware part is here.
2. `Answered` rows equal evaluated rows (the case table, row 10).
3. Built per worker on execute's first file of the language in the worker (M14).
4. Two calls, `contents` then `checks`, execute's fill between (M15).
5. Rule applicability stays in execute: none here.
6. Same-layer imports when acyclic: execute imports this crate; nothing to build here.
7. `prepare_screens` takes the worker's `BoundPrograms` and lent dictionary and interns the clause words into it; it
   calls `ryo_relations::Description::class_of` to skip engine relations, as build 139's check_session/pairs.rs:87.
8. Each glob and regex is bound through operators' `Compare` at its first use and kept in a `OnceLock` in `Screens`;
   build 139's literal gate stays in front of a glob disjunction.
9. A rule's file requirements once per rule and language in the `ScreenRequirements` lint keeps beside the loaded
   `Programs`, handed through execute's `ScanInputs`, shared by every worker.
10. Build 139's compiled-pattern memo is kept: one memo `(Function, pattern text) -> Arc<bound comparison>` in the
    use case behind a lock for the linter's life; each `Screens`' `OnceLock` fills from it.
11. The pattern answers per `TextId` live in the worker's `ScreenScratch`, one per worker and `Screens`, across files.
12. A cut rule's steps reach the merged plan through `BoundPrograms::node`; `domain_steps` reads `Crossing.bound`.
13. `screen.prepare.arrange` covers `Price::arrange` only.
14. Build 139's `Clauses` is `ClauseList`, `cost::Price` is `TestPrice`, the compiler concept is `compile`.
15. `ScreenFile::parse` answers `ParseRecovery`; on `Recovered`, `checks` runs no witness program (check_session.rs:1280)
    and makes a rule the contents pass excluded `Skip` when nothing it reads is read in part (:1524).
