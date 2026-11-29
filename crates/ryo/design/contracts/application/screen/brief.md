# Build application/screen

BEAD: ryo-fmx3.1.13.23.5.12            WORKTREE: /workspaces/ryo-build/screen
CRATE: crates/ryo/crates/application/idiomatic-sh-ryo-screen      (package idiomatic-sh-ryo-screen, library ryo_screen)

C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts (the evidence repository). Your sheet: C/application/screen/
{sheet.md, api.txt, moves.tsv, tests.tsv, summary.md}.

## What you are building

screen decides, before a file's rules run, for each rule whether it can find anything in that file: no (`Skip`), maybe
(`Run`), only through inputs carried from other files (`Absent`), or exactly these nodes (`Answered`, no run needed).
application/execute calls it: `PrepareScreensUseCase::prepare_screens` when a worker opens, once per language the worker reads
(and once for files no language claims), from the worker's `Programs` and `BoundPrograms`, interning the clause words into the
worker's lent dictionary; then `ScreenUseCase::contents` before execute's fill and `ScreenUseCase::checks` after it, on each file.
The use cases are handed, through `new`, their injected parts (`Price` for prepare; `Clauses` and `WitnessRun` for the two passes)
and the measuring adapter `I: Instruments`; the file comes in each call as `F: ScreenFile`, which execute implements.

This build moves build 139's mechanisms behind the contract, never redesigned (mechanisms.md): M14 the screens prepared per
worker (decision 3); M15 two calls per file with execute's fill between (decision 4); M16 `facts` reads a store-table copy made
as build 139 copies for the screen. Flags audit F2: the two passes are two methods, `contents` and `checks` (same arguments, no
`ScreenPass`); where moves.tsv says `ScreenPass::Contents`/`::Checks`, read `contents`/`checks`. F14: the dropped
`pair-diagnostics` blocks are named in moves.tsv rows 3, 40, 49 and the DONE WHEN grep is widened.

## Success: the crate passes when every row holds

| Criterion | Measure | Pass | Checked by | When |
|---|---|---|---|---|
| Compiles clean | `RUSTFLAGS=-Dwarnings cargo check .. --all-targets --all-features`; `cargo clippy .. -D warnings` | both exit 0, no warning | Builder | item 9 BUILDER |
| Public interface equals api.txt | `cargo public-api` + `listing-diff.py ryo_screen` | prints nothing (102 listing lines) | Builder | item 9 BUILDER |
| Every tests.tsv test exists and passes | `cargo test .. --features fixtures`; the `--list` check | the 29 tests whose destination is in this crate exist and pass, none ignored (row 26 is the listing check) | Builder (stub run), Integrator (full run) | item 9 |
| No flag, clock or meter left | `git grep` of the dropped diagnostics | prints nothing | Builder | item 9 BUILDER |
| Screens is Send + Sync, words frozen | `git grep` over src/domain/screening/screens | prints nothing | Builder | item 9 BUILDER |
| Checklist A-N | item 8 | every line PASS or n/a with its reason | Builder and Integrator | before done |
| Findings and parity identical to build 139 | landing-gate.sh; three-scores.py; short-check.sh | parity 412/413 on three Python benches and 411/413 on dagster; cases 12,770, Oxlint 2,644, Clippy 1,015, Tastemaker 294; 12 of 12 workloads equal | Integrator | at join |
| Pairs asked equal to build 139 | landing-gate.sh step 4 | equal on every workload: row 19 199,111; row 35 Django 111,944; row 28 hono 4,196 | Integrator | at join |
| G1 instructions, this crate | `PRICE_BY_CRATE=1 price-root-split.py`, `CRATE ryo_screen` | no more than +0.2% against build 139 on fastapi, dagster, hono, ripgrep, root (gate-nocopy.md:13, :70-73) | Integrator | at join |
| G1 instructions, program total | the same run, `TOTAL` | no more than +0.2% on the same five (gate-nocopy.md:13, :77-78) | Integrator | at join |
| G3 allocator calls | `price-malloc-calls.py` | no workload more than build 139 +0.5% (gate-nocopy.md:15, :88-96) | Integrator | at join |
| G2 peak | window (landing-gate) | no workload worse than build 139 beyond its noise floor (gate-nocopy.md:14) | Integrator | at join |
| G4 | `nm` over tm, vec, vec_ts, vec_rust | 0 `Crossings`, `CountingStore`, `CountingAllocator` symbols (gate-nocopy.md:16) | Integrator (gate .27) | at the gate |
| Ten-worker wall cells (held to the floor: M14 prepares per worker) | ten workers, CPUs 0-9 | dagster <= 4,385.3 ms x (1 + 1.15%); Django <= 1,898.9 x (1 + 1.90%); pandas <= 2,141.9 x (1 + 2.58%); fastapi <= 807.1 x (1 + 3.95%); hono <= 189.6 x (1 + 5.32%); vite <= 328.7 x (1 + 10.55%); ripgrep <= 117.7 x (1 + 8.84%); clap <= 129.2 x (1 + 16.36%) (gate-outcome.md:172-221) | Integrator | at join |
| Bar-cell rule, every cell | gate-outcome.md:41-53 | no cell worse than build 139 beyond that cell's measured noise floor: build 139 re-measured in the same window, medians of three passes, NF from nf139 (never "+0.5%"); an expected improvement that does not show is OWED | Integrator | at join and gate |
| Per-step landing gate: `screen.screen.contents`, `screen.contents.populate` | instructions, InstrumentsOff | +0.2% instructions or less against build 139 on fastapi and dagster (profiling-beads/9-screen.md:104) | Integrator | at join |
| Per-step landing gate: `screen.screen.checks`, `screen.checks.row_guards`, `screen.checks.witness`, `screen.checks.exact` | same | +0.2% instructions or less against build 139 on fastapi and dagster (profiling-beads/9-screen.md:105) | Integrator | at join |
| Per-step landing gate: the injected per-file seams `Clauses::contents`, `WitnessRun::checks` | same | +0.2% instructions or less against build 139 on fastapi and dagster | Integrator | at join |
| Expected improvement | none of its own: gate-outcome.md:441 names no screen item; row 13 (the frozen prepared set shared by every worker) is a later perf iteration | - | Integrator | at join |
| Crate bench | `cargo bench .. --bench performance` | prints the three growth measures for every bench | Integrator | after .25 joins |
| Crate profile | `benchmark-collector profile crate:ryo_screen` + `profiling.py outputs` | by-crate.json written; no `MISSING` line | Integrator | after .25 joins |

## Before you start

- Read: api.txt (102 public lines above `# NO LONGER PUBLIC`: 44 USE CASES, 40 PORTS, 18 FACTORIES; the private lines under
  NO LONGER PUBLIC stay private); sheet.md sections 5 (the drafted interface), 5u (domain pattern), 5t (Files), 5x (the screening
  split into concepts), 5j (injection), 5n (hot data stays in the store), 5r (re-review: M14, M15, M16), 7 (perf gains),
  8 (benchmarks), 9 (checks), 10 (decisions), PROFILING 29 Nov; C/flags-audit.md F2, F14; C/BUILD.md step 3.
- Your dependencies are the generated stubs (BUILD.md step 3):
  `git -C /workspaces/idiomatic-public-benchmark show 2a207464c:crates/ryo/Cargo.lock > <scratch>/Cargo.lock`, then
  `STUB_LOCK=<scratch>/Cargo.lock python3 C/checks/stub-workspace.py C <out>`. Your crate is its own workspace root (an empty
  `[workspace]` table), each Ryo dependency an absolute path into `<out>`, build 139's lock beside it, resolved offline.
  Stubs have no `fixtures` feature: leave it off stub dev-dependencies.
- MAY IMPORT: Ryo crates table, tree, symbols, relations, operators, plan, programs, language (exactly these 8), and measure
  (idiomatic-sh-ryo-measure, the injected adapter). Outside crates at build 139's versions: regex =1.13.1, smallvec =1.16.3,
  rustc-hash =2.1.3, bumpalo =3.20.3. Dev: idiomatic-sh-ryo-table with features ["fixtures"], idiomatic-sh-ryo-measure with
  features ["fixtures"]. No execute, no project, no matching (the compiled glob comes from operators' `PreparedProgram::call`),
  no execution_domain.

1. CREATE THE CRATE
   Cargo.toml (moves.tsv row 1):
   ```
   [dependencies]       ryo_table, ryo_tree, ryo_symbols, ryo_relations, ryo_operators, ryo_plan, ryo_programs, ryo_language, ryo_measure
                        (package idiomatic-sh-ryo-<name>); regex, smallvec, rustc-hash, bumpalo
   [dev-dependencies]   idiomatic-sh-ryo-table with features ["fixtures"]; idiomatic-sh-ryo-measure with features ["fixtures"]
                        (RecordingInstruments, CountingAllocator); divan =0.1.21 (bench)
   [[bench]] performance, path benches/performance.rs, harness = false
   [features]           fixtures = []   (test-only: gates src/inbound/use_cases/screen/fixtures, the fake ScreenFile and the
                        contract cases execute runs; tests/parity.rs and tests/crossings.rs use it)
   [lints] workspace = true
   ```
   No `pair-diagnostics` feature. The src tree (sheet 5t "Files" and 5x; nu-hex 0.4.0; every `<dir>.rs` holds `mod` lines only):
   ```
   src/
   ├── lib.rs                     pub mod inbound; pub mod domain; the flat re-exports of the types (no use case)
   ├── inbound.rs, inbound/use_cases.rs
   ├── inbound/use_cases/prepare_screens.rs, prepare_screens/
   │   ├── interface.rs           PrepareScreensUseCase
   │   ├── use_case.rs            PrepareScreensUseCaseImpl<P, I>
   │   ├── types.rs               ScreenTarget, ScreenLanguage, RelationOffer, Offered, Numbering, Availability
   │   └── use_case_test.rs
   ├── inbound/use_cases/screen.rs, screen/
   │   ├── interface.rs           ScreenUseCase { contents, checks }
   │   ├── use_case.rs            ScreenUseCaseImpl<C, W, I>
   │   ├── types.rs               ScreenFile (the value trait execute implements), Verdict, Completeness, ProjectionCoverage, Facts,
   │   │                          PositionWords, RowsKnown, WordScan, WordMatch
   │   ├── use_case_test.rs
   │   └── fixtures.rs, fixtures/{fake.rs, contract.rs}       (feature `fixtures`)
   ├── domain.rs, domain/screening.rs, domain/screening/
   │   ├── interface.rs, service.rs, service_test.rs        Screening, ScreeningService: the pair decisions
   │   ├── types.rs               LocationColumn, LocatedNodes, Occupancy, Presence; ids, inputs, Domain, Need, ...
   │   ├── constants.rs           SYNTAX, CHILD (compared through ryo_relations catalog words)
   │   ├── node_set.rs, node_set/{value.rs, value_test.rs}             NodeSet
   │   ├── screen_scratch.rs, screen_scratch/{value.rs, value_test.rs} ScreenScratch
   │   └── screens.rs, screens/{value.rs, value_test.rs}               Screens
   └── domain/{summarize, atoms, filters, selections, witness_program, optimize, price, projections, predicates, guards,
       certify, evaluate, witness_run, clauses}/   each interface.rs (one trait) + service.rs (+ service_test.rs, types.rs,
       constants.rs, values) as sheet 5x and moves.tsv send them:
       summarize/summary/value.rs; optimize/collections/passes/{interface.rs, compact, groups, paths, patterns, precheck,
       project, regexes}/item.rs; price/{types.rs, constants.rs, schedule_plan/value.rs, fixtures/contract.rs};
       evaluate/{types.rs, collections/domains/{interface.rs, tree, logic, axes, rows, text, fact}/item.rs};
       clauses/{bound_summary/value.rs, projection/value.rs, fixtures/contract.rs}; witness_run/fixtures/contract.rs
       (`Price`, `Clauses`, `WitnessRun` are public ports; the other eleven are `pub(crate)`)
   tests/{parity.rs, allocations.rs, crossings.rs, points.rs}; benches/performance.rs
   ```
   No error type (neither use case can fail, no errors.rs). Every file within 400 lines (file-length). Private values beyond
   sheet 5t's list: none: every private struct with an inherent impl lands in `Screens`, `ScreenScratch`, `NodeSet` or a value
   of a concept of sheet 5x (`Summary`, `SchedulePlan`, `BoundSummary`, `Projection`, `FileSymbols`); the compiler's `Builder`
   methods are split across `summarize`, `atoms`, `filters`, `selections`; enums go to types.rs, literals to constants.rs.

2. MOVE THE CODE (moves.tsv, 108 rows)
   Counts: 102 rewritten (44 of them new files, source `-`), 2 path-only, 4 left-behind = 108. 6,882 tip lines without tests;
   every file is rewritten because the inputs change: typed plan nodes for `FinishStep`, `TreeRead` for `NodeTable`, `TextId`
   for `run.sym`. All sources at 2a207464c:crates/ryo/crates/executor/src unless named.
   | Destination | Rows | Source -> destination | Kind | What changes |
   |---|---|---|---|---|
   | Cargo.toml, lib.rs, inbound.rs, inbound/use_cases.rs, domain.rs | 5 | new; executor Cargo.toml and lib.rs restated | 5 new | deps as item 1; no `pair-diagnostics` feature and no `VEC_PAIR_*`/`VEC_PAY_PREP` read (F14) |
   | inbound/use_cases/prepare_screens/ | 11 | check_session/pairs.rs 13-27, 28-33, 34-167, 427-483; check_session.rs 72-85, 959-974; reader_run/pairs.rs; first.rs 7-47; new module file, interface, use_case_test | 8 rewritten, 3 new | `Checks` fields become the prepared `Screens`; called per worker by execute's `open`, once per language (M14; `Retained::merged`); the per-shard requirement cache; `reader_declaration(parser)` -> `ScreenLanguage` data; `vocabulary(parser)` over `Option<&L>` -> the two cases of `ScreenTarget`; `Vocab`, `WalkFact`, `Language` -> `ScreenTarget`, `ScreenLanguage`; words interned into the lent dictionary (decision 7 (b)) |
   | inbound/use_cases/screen/ | 10 | check_session/pairs.rs 168-352, 353-392; check_session.rs 1179-1183; new module file, interface, types, use_case_test, fixtures, fixtures/fake, fixtures/contract | 3 rewritten, 7 new | `Checks::exclude`, `asked_first`, `exact_locations`: two calls per file, `contents` then `checks` (M15, F2); `asked_first` computed at prepare, read as `Screens::asked_first`; the driver's `Demand` -> `Completeness`; a fake `ScreenFile` and its contract cases |
   | domain/screening/ | 22 | pair_summary.rs 1-40, 41-108, 109-128, 129-153; exact.rs 1-62; pair_checks.rs 172-376; pair_skip.rs 423-527; check_session/pairs/atoms.rs; check_session/pairs.rs 393-426; reader_run.rs 12-42; first.rs 4-5, 48-50; new module files, interface, node_set/{value, value_test}, screen_scratch/value_test, screens/value_test, types | 12 rewritten, 10 new | ids, `Domain` (28 variants), `Need` (12), `Attribute`, `Column`; the compiled witness `Program` without its `RefCell<Scratch>` -> `Screens`; `Table.cells`/`WitnessTables` column storage does NOT move into `ScreenScratch` (M16: the cells are execute's store-table copy, lent by `facts`); `FileSummary` per file in `ScreenScratch`; `Atoms::bind` once in `Screens`; `host_executable` via `ScreenFile::facts`; `span_bytes` over `TreeRead::{starting_at, ending_at}` |
   | the fourteen concepts of sheet 5x | 53 | pair_summary.rs 154-239, 240-529, 530-745, 746-1055, 1056-1334, 1622-1892; pair_summary/{compact, cost 1-107, 108-206, 207-323, exact 63-314, 315-587, 588-712 + 1026-1061, 713-1025, groups, paths, patterns, precheck, project, regexes}.rs; pair_checks.rs 1-171, 377-618, 619-668, 669-764, 765-850, 851-908, 909-1022, 1023-1121, 1122-1162, 1163-1330, 1331-1378; pair_checks/{counts, witness}.rs; pair_skip.rs 1-251, 252-372, 373-422, 528-610; 16 new (the interfaces, optimize/service.rs, passes/interface.rs) | 35 rewritten, 16 new, 2 path-only (the witness tests to evaluate/service_test.rs, the four content-screen tests to clauses/service_test.rs) | summarize, atoms, filters, selections, witness_program, optimize + passes, price (arrange; `Meter`, `Sample` and the switch-reading `omitted` dropped), projections, predicates, guards, certify (behind `Verdict::Answered`), evaluate + six domain families (`nodes_miss` split by its `Domain` arms, each under 120 lines), witness_run, clauses; `allowed` (pair_checks.rs:1062) read by cursor, not collected; pair_summary.rs:1771-1783 (`VEC_PAIR_METER`, the `PAYREGEX` print) and exact.rs:776-784, :898-905, :906-921 (`VEC_PAY_PREP`/`PAYPROOF`, `VEC_PAIR_TRACE`/`PROVEN`, `VEC_EXACT_DIAG`/`PROOF`) dropped (F14) |
   | tests/ | 3 | new tests/allocations.rs, parity.rs, crossings.rs | 3 new | the reader `facts` lends is over execute's store-table copy (M16); the screen never changes a finding; crossings equal the cells read |
   (Rows: 5 + 11 + 10 + 22 + 53 + 3 = 104 moved, 4 left behind = 108.)

   LEFT BEHIND (4 rows), and code that is not this crate's:
   | What | Goes to | Why |
   |---|---|---|
   | host_columns.rs 12-16 (`host_columns::fill`, `supplies`) | application/execute | rows come through `ScreenFile::facts` |
   | f4ae3bd802 execution_domain operator/contract/presence/types.rs (`PresenceMask`, `InputMask`, `RowFailure`) | domain/operators `Gate` | decision 9.1 |
   | f4ae3bd802 core file_analysis/gating/service.rs (`gate_rules`) | application/execute | applicability is execute's (decision 9.5) |
   | f4ae3bd802 execution_runtime file_pass/types.rs 264-271 (`NodeMove::Empty`) | operators' `Run::run` | per-node emptiness (perf row 38) |
   Also not here: check_session.rs:1159-1200, 1280-1311 and finish/session.rs:546-572 (the gate, the calls, `publish_locations`)
   are application/execute's; reader_run/packet.rs, host_columns.rs are execute's behind `ScreenFile` (`executable` outbound/corpus);
   project.rs:134-158 (`witness_columns`) is application/project's, rows through execute's `ScreenFile::facts`.

3. MATCH THE PUBLIC INTERFACE (api.txt, 102 lines)
   102 non-comment lines before `# NO LONGER PUBLIC`: 44 USE CASES, 40 PORTS, 18 FACTORIES. The built listing must equal the
   three sections with the tags removed.
   | Group | Items |
   |---|---|
   | Use cases | `PrepareScreensUseCase::prepare_screens(&Programs, &BoundPrograms, ScreenTarget<'_>, &mut impl Intern) -> Screens`; `ScreenUseCase::contents<F: ScreenFile>` and `ScreenUseCase::checks<F: ScreenFile>` (same arguments: `&Screens, &[RuleOrdinal], &F, &mut ScreenScratch, &mut [Verdict]`) |
   | Use-case types | Verdict (Skip, Run, Absent, Answered); Screens (`asked_first`, `requirement_programs`); ScreenScratch (`absent`, `located`, `literal_positions`, Default); ScreenTarget, ScreenLanguage, RelationOffer, Offered, Presence, Numbering, Availability; LocationColumn, NodeSet (`iter`, `occupancy`), Occupancy, LocatedNodes |
   | Ports | `Price::arrange(&mut WitnessProgram)` and `WitnessProgram`; `Clauses::contents`; `WitnessRun::checks`; `ScreenFile` (Tree, Reader, any_word, facts, complete, path, read_in_part, rows_known, source, tree, words) and Completeness, Facts, PositionWords, RowsKnown, WordScan, WordMatch, ProjectionCoverage |
   | Factories (not a contract) | `PrepareScreensUseCaseImpl<P, I>` + `new(P, I)`; `ScreenUseCaseImpl<C, W, I>` + `new(C, W, I)`; `PriceService<I>`, `ClausesService<I>`, `WitnessRunService<I>`, each `new(I)` and Clone |
   | Points | `ScreenPoint` (types.rs) and its `From<ScreenPoint> for PointName`: private, under NO LONGER PUBLIC |
   MUST NOT be public: `ScreenPass` (F2: deleted); `Screens::symbols`; `ScreenLanguage.number`; the eleven crate-private concepts;
   every item NO LONGER PUBLIC lists with its reason.

4. DEPENDENCY INJECTION AND NO FLAGS
   a) Constructors:
   | Constructor / factory | What it is handed | Who calls it |
   |---|---|---|
   | `PrepareScreensUseCaseImpl::new(P, I)` | the price (`P: ryo_screen::domain::price::interface::Price`); the adapter (`I: ryo_measure::instruments::interface::Instruments`) | edges/cli (`resources::run`), edges/sdk (`Linter::new`, `query::run`) compositions; handed to application/execute |
   | `ScreenUseCaseImpl::new(C, W, I)` | the contents pass (`C: Clauses`); the checks pass (`W: WitnessRun`); the adapter | the same edges; handed to application/execute |
   | `PriceService::new(I)`, `ClausesService::new(I)`, `WitnessRunService::new(I)` | the adapter | the same edges, passed into the two use cases |
   All generic (form A), never `dyn`. The file is `F: ScreenFile`, generic per call, so no call is virtual.
   b) The crate must NEVER build or reach for: a `PriceService`, `ClausesService` or `WitnessRunService` inside a use case (they
   come through `new`), and never hand the adapter to a crate-private service; a store, a `FileFacts` or a dictionary in any call
   but `prepare_screens` (the dictionary is lent within that one call, decision 7); a column copied out of the store; one
   `Screens` shared across workers; `host_columns`, `Layout` or a language crate; execute or project; a clock (`thread_cpu`,
   `cpu_time`, `Instant::now`), a `Meter`, a `const PROFILE`; a global, static, `RefCell`, `Rc` or `Mutex` (PATTERN.md section 7;
   `checks/check-di.py`, no exemption).
   c) NO CONFIG FLAGS: no cargo feature but the test-only `fixtures`; no environment read; no mode or boolean argument that picks an
   algorithm (F2: `ScreenPass` became two methods); no cfg switch (cfg(test) only). Build 139's flags in this code and what replaced
   them:
   | Build 139 flag | Where | Replaced by |
   |---|---|---|
   | cargo feature `pair-diagnostics` | executor Cargo.toml:50 | left behind (F14); the phase clock becomes the `screen.prepare.*` points |
   | `VEC_PAIR_METER`, `VEC_PAIR_TRACE`, `VEC_PAIR_OMIT`, `VEC_PAIR_FULL`, `VEC_PAY_PREP`, `VEC_EXACT_DIAG` | pair_summary.rs:1711, :1771-1783, :1877; cost.rs:244; exact.rs:776-784, :898-905, :906-921 | left behind (F14); the counters become the injected adapter's points |
   | `ScreenPass { Contents, Checks }` mode argument | the drafted `screen` | two methods, `contents` and `checks` (F2) |
   | `Meter`, `Sample`, `phase(..)` clock, `const PROFILE` | cost.rs 207-323, pair_summary.rs, pair_checks.rs | dropped; points through the injected adapter |
   Swappable parts instead: `Price` (prepare's arrange), `Clauses` (the contents pass), `WitnessRun` (the checks pass).
   d) Measuring: 14 points through the injected adapter; six are per step (per file) and have landing-gate lines; none inside a
   per-element or per-token loop. Default compositions pass `ryo_measure::InstrumentsOff`.
   4. PROFILE (item 4 d)
   TAKES INSTRUMENTS: `PrepareScreensUseCaseImpl::new`, `ScreenUseCaseImpl::new`, `PriceService::new`, `ClausesService::new`, `WitnessRunService::new`: each `I: ryo_measure::instruments::interface::Instruments` (generic, never dyn), or `E::Instruments` of its environment; the edge hands a clone of its adapter (`ryo_measure::InstrumentsOff` in the product and gate images)
   POINTS: `screen.prepare_screens` (`PrepareScreens`); `screen.prepare.live` (`PrepareLive`); `screen.prepare.proof` (`PrepareProof`); `screen.prepare.rows_and_skips` (`PrepareRowsAndSkips`); `screen.prepare.roots` (`PrepareRoots`); `screen.prepare.arrange` (`PrepareArrange`); `screen.prepare.bind_clauses` (`PrepareBindClauses`); `screen.prepare.bind_atoms` (`PrepareBindAtoms`); `screen.screen.contents` (`ScreenContents`) (per step); `screen.contents.populate` (`ContentsPopulate`) (per step); `screen.screen.checks` (`ScreenChecks`) (per step); `screen.checks.row_guards` (`ChecksRowGuards`) (per step); `screen.checks.witness` (`ChecksWitness`) (per step); `screen.checks.exact` (`ChecksExact`) (per step)
   NOT MEASURED AT A POINT: each place below is per element or per token; measured out of process by crate
      engine-relation skip (`Description::class_of`): none: per-element
      step compiler (`Builder::step`, domains, needs): none: per-element
      one witness test (`File::pass`, `pass_miss`): none: per-element
      node-set evaluation (`nodes_miss`, six domain families): none: per-element
      regex and glob tests (`Matcher::is_match`): none: per-token
      distinct-word scan (`FileSymbols::any`): none: per-token
      per-family test counters (`Meter`, `Sample`, PAY lines): none: per-element
      each rule's verdict (`Skip`, `Run`, `Absent`, `Answered`): none: per-element; counted as rows in (rules screened) and rows out (rules left `Run`) at `screen.screen.contents` and `screen.screen.checks`, and by execute's `CHECK_SESSION` `skipped`, `certified`
   SWAPPABLE PARTS: prepare phase "arrange": cost order, then `paths::compile` -> `screen.prepare.arrange`; trait `Price` (domain/price/interface.rs); contents pass (`FileSummary::excludes`) -> `screen.screen.contents`; trait `Clauses` (domain/clauses/interface.rs); checks pass (`Checks::exclude`) -> `screen.screen.checks`; trait `WitnessRun` (domain/witness_run/interface.rs)
   OWNS: P32 (`bound_proofs`, `certified_pairs`, `literal_positions`, `requirement_programs`, `requirement_bindings`)
   BENCH: benches/performance.rs (divan, harness = false) through the crate's public `new` with `InstrumentsOff::new()` and its `fixtures`: `prepare_screens/*`, `screen/*`, `price/arrange`, `clauses/contents`, `witness_run/checks`, each at N and 4N printing ns-per-element, ns-per-element-4n, growth-percent
   LANDING GATE:
      `screen.screen.contents`, `screen.contents.populate` (per file): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff.
      `screen.screen.checks`, `screen.checks.row_guards`, `screen.checks.witness`, `screen.checks.exact` (per file): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff.
      The two injected per-file seams (`Clauses::contents`, `WitnessRun::checks`, generic, never `dyn`): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff.
   MAY IMPORT gains: measure (idiomatic-sh-ryo-measure); dev: idiomatic-sh-ryo-measure with features ["fixtures"] (RecordingInstruments, CountingAllocator)
   DONE WHEN: (Integrator, after benchmarks (.25) joins; the same three lines are in item 9 INTEGRATOR)
      cargo bench -p idiomatic-sh-ryo-screen --bench performance -- --sample-count 3   exits 0 and prints the three growth measures for each bench
      benchmark-collector profile crate:ryo_screen --by-crate --observers all --out /tmp/ryo_screen-profile   exits 0 and writes /tmp/ryo_screen-profile/by-crate.json
      python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py static application/screen && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py outputs /tmp/ryo_screen-profile --crate ryo_screen   prints nothing

5. WRITE THE TESTS (tests.tsv, 30 rows)
   7 carried, 23 new = 30 (29 in this crate; row 26 is the listing check run by listing-diff.py). main's gating test goes to
   application/execute (decision 9.5).
   | What it proves | Tests (tests.tsv row) | Kind |
   |---|---|---|
   | The content screen as today | `a_missing_shape_leaves_word_projection_unasked` (2), `incomplete_alternatives_cannot_prove_absence` (3), `programs_share_a_clause_and_reset_its_answer_for_a_new_version` (4), `projection_keeps_codes_outside_the_dense_prefix` (5) (clauses/service_test.rs) | carried |
   | The witness screen as today | `a_partial_read_leaves_no_word_or_row_in_the_next_file` (6), `absent_symbol_matches_the_empty_literal_and_keeps_its_identity` (7), `reserved_reason_has_a_spelling_but_does_not_equal_a_literal_with_that_..` (8) (evaluate/service_test.rs) | carried |
   | Findings never change | `the_screen_never_changes_a_finding` (9, tests/parity.rs); `answered_rows_equal_evaluated_rows` (10, decision 9.2) | new |
   | The two passes (M15) | `the_contents_pass_reads_no_fact_and_its_skips_stand` (11) | new |
   | Hot data read in place | `a_screened_relation_is_read_in_place` (12, tests/allocations.rs); `screen_crossings_equal_the_cells_read` (13, tests/crossings.rs); `screen_allocations_independent_of_n` (28, N and 4N) | new |
   | ScreenFile guards | `unknown_facts_never_skip` (14), `a_partial_read_never_skips_nor_answers` (15), `probes_never_fill` (16) | new |
   | Prepare per worker (M14) | `a_clause_word_and_a_file_word_share_one_id` (17), `screens_prepared_per_worker_answer_alike` (18), `prepare_builds_and_screen_builds_nothing` (19) | new |
   | Compiler and values | `witness_compiler_case_table` (20), `asked_first_is_fixed_at_prepare` (21), `node_set_iterates_each_position_once` (22), `a_scratch_keeps_nothing_of_the_last_file` (23), `screen_writes_no_row` (25) | new |
   | Contracts | `screen_file_contract` (24, the cases execute runs); `price_service_passes_the_price_contract` (29), `clauses_service_passes_the_clauses_contract` (30), `witness_run_service_passes_the_witness_run_contract` (31) | new |
   | Listing | nodes leave as a NodeSet (26, checks) | new |
   | Measuring | `screen_enters_every_point` (27, tests/points.rs) | new |
   (Row numbers count the column header of tests.tsv as row 1, so the 30 tests are rows 2-31.)

6. HOLD THE PERFORMANCE
   | Perf gain it carries (perf-gains.tsv row) | Where it lives in this crate | What in the interface it depends on |
   |---|---|---|
   | 11: empty-answer verifier removed from screening | screen use case | `Verdict` is final: no verify call on `ScreenUseCase`; execute does not re-check a `Skip` |
   | 19: pair screen across the session (22.34 -> 17.04 CPU-s; pairs 557,238 -> 199,111) | prepare_screens | `prepare_screens` per worker at `open` (M14), the merged screen of the worker's admitted rules, read by every file of the worker |
   | 21: literal glob compiled once, answer reused per interned subject (57.226 -> 36.237 CPU-s) | prepare_screens, optimize/passes/regexes | clause words and literal patterns bound to `TextId`s once per worker into `Screens`; the glob from operators' `PreparedProgram::call` |
   | 28: pair decisions for TypeScript and Rust (hono 19,716 -> 4,196 pairs) | prepare_screens types | `ScreenLanguage` is data; `SYNTAX`/`CHILD` are catalog names through `ryo_relations` |
   | 29: first-half tests ordered by cost (Django 9.93 -> 8.91) | price/ | the order fixed inside `Screens` at prepare (`Price::arrange`); `screen` never looks a cost up |
   | 35: step summaries decide pairs (Django 11.60 -> 9.10) | prepare_screens | `PreparedProgram::{gate, summary}` read from the plan's steps |
   | 49: requirement cache per prepared program and reader (5,110 -> 552) | Screens | content clauses computed in `prepare`, once per program, language and worker |
   | 12 (through ScreenFile): fill on first use | ScreenFile port | `facts` fills on the first ask; `rows_known`, `read_in_part`, `any_word` never fill |
   | 24 (through asked_first): one provider call per file | Screens | `Screens::asked_first` |
   Row 38 is execute's. Rows 26, 46 lost. Row 13 (parked: the frozen set shared by every worker) is NOT carried: M14 prepares per
   worker; a later perf iteration. The port is crossed once per relation per file; no `dyn`; fact cells read in place.
   The `CHECK_SESSION` names `screen`, `bound_proofs`, `skipped`, `certified` stay (execute times and counts them);
   `literal_positions` and `requirement_programs` are read from this crate (`ScreenScratch::literal_positions`,
   `Screens::requirement_programs`) into execute's counters.
   Mechanisms it must not change (mechanisms.md): M14 (prepare per worker, once per language, at execute's `open`); M15 (two calls
   per file, `contents` before execute's fill, `checks` after); M16 (`facts` reads execute's store-table copy, lent, never copied here).
   How each perf criterion is measured (all Integrator, item 9):
   | Criterion | Command | Workload |
   |---|---|---|
   | Pairs, parity, findings, peak, ten-worker wall | `landing-gate.sh` (step 4 pairs) | the gate's workloads against build 139's images |
   | G1 crate and total, landing-gate lines | `PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 .../price-root-split.py <tag>` | fastapi, dagster, hono, ripgrep, root |
   | G3 | `python3 .../price-malloc-calls.py <tag> $p` | the same five |
   | Allocation and crossing tests | `cargo test .. --features fixtures` | tests/allocations.rs, tests/crossings.rs |
   | Crate bench and profile | `cargo bench`, `benchmark-collector profile`, `profiling.py` | fixtures at N and 4N |

6b. THE BENCHMARKS THAT PROVE IT
   | Benchmark | What it proves for this crate | Command | Pass | Builder or Integrator |
   |---|---|---|---|---|
   | The crate's own `benches/performance.rs` (divan) | `prepare_screens/*`, `screen/*`, `price/arrange`, `clauses/contents`, `witness_run/checks` grow linearly; Asymptote `performance/screen` lock entries | `cargo bench -p idiomatic-sh-ryo-screen --bench performance -- --sample-count 3` | exits 0, three growth measures per bench | Integrator |
   | Linter parity (Ruff 12,770 of 13,167, Oxlint 2,644 of 2,687, Clippy 1,015 of 1,015) | the screen changes no finding | `ONE_PATH_IMAGES=/workspaces/idiomatic-target/screen-landing-images TIP_TREE=$(git rev-parse --show-toplevel) TIP_PYTHON_PACK=$(git rev-parse --show-toplevel)/crates/ryo/crates/languages/idiomatic-sh-ryo-python/benchmarks/linters/ruff python3 /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/three-scores.py gate$(git rev-parse --short=9 HEAD)` (benchmarks/brief.md item 7) | prints `SCORES ruff 12770 of 13167 \| oxlint 2644 of 2687 \| clippy 1015 of 1015` | Integrator (once benchmarks joins) |
   | Landing gate (pairs, parity, findings) | pairs asked equal to build 139 (rows 19, 35, 28) | the landing-gate line of item 9 | "step 4 exit 0", pair counts equal | Integrator |
   | 12-workload findings check | findings identical to build 139 | `bash /workspaces/ryo-poc-evidence/next/build/ports/short-check.sh $(git rev-parse HEAD)` | every step PASS, exit 0 | Integrator |
   | Bar-table window (window-nine) | ten-worker wall cells held at build 139 | `bash /workspaces/ryo-poc-evidence/next/build/codex/lane.sh window bash /workspaces/ryo-poc-evidence/next/build/tm-int/scripts/window-nine.sh gate-screen "b139=$REFERENCE_IMAGES@$REFERENCE_REVISION,new=/workspaces/idiomatic-target/screen-landing-images@$(git rev-parse HEAD)"` | each cell at build 139 or better beyond nf139's floor | Integrator |
   | Price line by crate | G1: ryo_screen, the total, the per-step points' landing gate | the PRICE_BY_CRATE loop of item 9 | within +0.2% | Integrator |
   | Allocator calls | G3 | the price-malloc-calls loop of item 9 | within +0.5% | Integrator |
   | Allocation tests | per-file allocations constant at N and 4N; fact cells read in place; crossings equal the cells read | `cargo test -p idiomatic-sh-ryo-screen --features fixtures --test allocations --test crossings` | passes | Builder (where no stub is reached), Integrator |
   The lint images (`vec`, `vec_ts`, `vec_rust`, `tm`) run the screen end to end through the SDK and name nothing here.

7. TASTEMAKER ENTRIES (tm-entries.md)
   - `crate-screen` (at crates/application/idiomatic-sh-ryo-screen)
   - `nu-hex-screen` (nu-hex 0.4.0 with concept 0.2.1 for `domain/screening`)
   - `internal-package-allowlist` of screen's Cargo.toml (section 2): the 8 crates and measure
   - `static-domain-interfaces` (5c)
   - `no-cell-copies` (6a: no `Vec<CellWord>` here)
   - `test-only-features` (6a: this crate's `fixtures`)
   - `crate-layers` (screen < execute)
   - `no-public-options` 0.3.0 (section 4)
   - `service-takes-instruments`, `instruments-composed-at-edge`, `no-local-timing` (section 10b)

8. CHECKLIST: verify every line before you say done
   | # | Check | How you verify it for this crate | Builder or Integrator |
   |---|---|---|---|
   | A1 | api.txt has USE CASES, PORTS, FACTORIES, then NO LONGER PUBLIC | api.txt:46, :94, :138, :173 | Builder |
   | A2 | each use case one trait named like its directory | `PrepareScreensUseCase` (prepare_screens/), `ScreenUseCase` (screen/, two methods with the `ScreenFile` contract cases); `Price`, `Clauses`, `WitnessRun` are ports | Builder |
   | A3 | each port declared by the crate that uses it | the three parts used by the use-case impls; `ScreenFile` used by `contents`/`checks` | Builder |
   | A4 | an implementer has everything public | execute implements `ScreenFile`; reads `ScreenScratch::{absent, located}`, `LocatedNodes`, `NodeSet` | Builder |
   | A5 | everything else private, with a reason | NO LONGER PUBLIC items are `pub(crate)` or gone (item 3) | Builder |
   | A6 | one factory per adapter; only edges call factories | one `new` per impl/service (api.txt:138-172) | Builder |
   | A7 | built API equals api.txt | `cargo public-api` + `listing-diff.py ryo_screen` prints nothing | Builder |
   | B1 | no public Option | `python3 C/checks/check-plain.py C` | Builder |
   | B2 | no bare primitives | the same script (WordMatch, Occupancy, Presence, ProjectionCoverage in place of bool) | Builder |
   | B3 | one definition per concept | `python3 C/checks/check-types.py C` | Builder |
   | B4 | enums list variants, structs fields | built listing equals api.txt | Builder |
   | B5 | no layout word in a signature | no mask, row, column or slot word; nodes cross as `NodeSet`, `Position` | Builder |
   | C1 | long-lived deps injected once through `new` | item 4 a) | Builder |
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
   | D5 | imports only allowed; IMPORTS = MAY IMPORT | the `cargo tree` line of item 9; `check-graph.py` | Integrator |
   | E1 | no open tm-violations row | V3, V17, V33, V52, V58, V79 FIXED | Builder |
   | E2 | crate-screen and its spec entry at the new path | tm-entries.md:89-93 (allowlist with measure) | Builder |
   | E3 | rules with old paths re-pointed | no rule hard-codes an old executor path for this crate | Builder |
   | E4 | new rules drafted | no-cell-copies, static-domain-interfaces, test-only-features, the 10b rules | Builder |
   | F1 | every live gain names a listing item | item 6 table | Builder |
   | F2 | hot data stays in the store | `ScreenFile::Reader<'r>: TableRead + Copy`; no owned cell list; `allowed` read by cursor | Builder |
   | F3 | allocation and crossing tests listed | rows 12, 13, 28 | Builder |
   | F4 | gate cells, bar-cell rule, G1, improvements stated | Success table and item 6 ("none of its own") | Builder |
   | G1 | every benchmark reaching this crate still builds and measures the same | item 6b; sheet 8 | Integrator |
   | G2 | stderr keys and tracing events still produced | `CHECK_SESSION` `screen`, `bound_proofs`, `skipped`, `certified`, `literal_positions`, `requirement_programs` still printed (execute counts them) | Integrator |
   | H1 | Owns is one thing | sheet.md:21 | Builder |
   | H2 | each lever changeable inside the crate | L22 ONE-CRATE (levers.md:67); L20, L7 later iterations | Builder |
   | I1 | no open choice; DONE WHEN lines are commands | `python3 C/checks/check-workorders.py C` | Builder |
   | I2 | moves.tsv covers every file | `coverage.py`; 108 rows accounted for in item 2 | Builder |
   | I3 | tests.tsv carries every old test | rows 2-8 carry the 7 old tests; contract cases rows 24, 29-31 | Builder |
   | I4 | every DONE WHEN command runs as written | item 9: values, not prose; result after each | Builder |
   | I5 | contracts compile together | stub workspace 0 errors 0 warnings | Builder |
   | J1 | quoted signatures match the code | `check-quotes.py` | Builder |
   | J2 | no trait without a fate | `check-ledger.py` | Builder |
   | J3 | summary matches the listing | summary.md FACTORIES with the parts and the adapter | Builder |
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
   | N12 | instructions, G1 +0.2%, PRICE_BY_CRATE command | the PRICE_BY_CRATE loop of item 9 | Integrator |
   | N13 | inclusive instructions and calls | `P14-inclusive`; counts rows carry `calls` | Integrator |
   | N14 | cache misses | `P15-cache-misses` | Integrator |
   | N15 | branch mispredictions | `P16-branch-misses` | Integrator |
   | N16 | hardware counters | cycles and IPC, or `unsupported` | Integrator |
   | N17 | peak RSS | `P18-peak-rss` | Integrator |
   | N18 | peak heap | `P19-peak-heap`; G2 | Integrator |
   | N19 | heap at peak by crate | `P20-heap-at-peak` | Integrator |
   | N20 | allocator calls, G3 | `P21-alloc-calls`; allocations rows carry `allocs`; the malloc loop of item 9 | Integrator |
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
   | N35 | growth at N and 4N | BENCH line of item 4 d | Integrator |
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
   | N51 | no point in a per-element or per-token loop | NOT MEASURED AT A POINT lines of item 4 d | Builder |
   | N52 | swappable parts injected | `Price`, `Clauses`, `WitnessRun` through `new` (profiling-beads/9-screen.md:15, :20, :22) | Builder |
   | N53 | only edges pick the tools | the DONE WHEN grep for `pair-diagnostics|VEC_|..|Meter` prints nothing; `profiling.py static` | Builder |
   | N54 | zero cost off | gate images compose `InstrumentsOff`; G1, G4 and G5 at the gate | Integrator |
   | N55 | per-step points have a landing gate | LANDING GATE lines of item 4 d; `profiling.py static` | Builder (static), Integrator (run) |
   | N56 | brief has its PROFILE item | item 4 d; `profiling.py static application/screen` prints nothing | Builder |
   | N57 | IMPORTS and MAY IMPORT name measure | sheet.md section 9 IMPORTS; "Before you start" MAY IMPORT | Builder |
   | N58 | no withdrawn design on the listing | `profiling.py static` | Builder |
   | N59 | the crate appears in every per-crate measure | `profiling.py outputs /tmp/ryo_screen-profile --crate ryo_screen` prints no MISSING | Integrator |

9. DONE WHEN:
   BUILDER (in your worktree, against the generated stubs, BUILD.md step 3; these and only these finish the bead):
      RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-screen --all-targets --all-features --offline   exits 0 with no warning
      cargo public-api -p idiomatic-sh-ryo-screen -sss > /tmp/ryo_screen.api && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_screen /tmp/ryo_screen.api   prints nothing (rustdoc JSON of the crate may stand in for the text; listing-diff.py normalises paths, whitespace and notations)
      cargo test -p idiomatic-sh-ryo-screen --features fixtures --no-fail-fast   every test that reaches no generated stub body passes, none ignored; each test that fails panics at a stub's `todo!()` (a path under the stub workspace), and build-notes.md lists it by name as STUB-GAP
      cargo test -p idiomatic-sh-ryo-screen --features fixtures -- --list > /tmp/screen-tests.txt; awk -F'\t' 'NR > 2 && $4 ~ /^crates\// {print $3}' /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/application/screen/tests.tsv | sort -u | while read t; do grep -q "$t: test" /tmp/screen-tests.txt || echo "MISSING $t"; done   prints nothing (the 29 tests of tests.tsv whose destination is in this crate)
      cargo clippy -p idiomatic-sh-ryo-screen --all-targets --all-features -- -D warnings   exits 0
      git grep -n -E 'pair-diagnostics|VEC_|PAYREGEX|PAYPROOF|PROVEN|thread_cpu|cpu_time|Instant::now|const PROFILE|Meter\b' -- crates/ryo/crates/application/idiomatic-sh-ryo-screen   prints nothing
      git grep -n -E 'RefCell|Rc<|Mutex|Vec<CellWord>|&\[u64\]|NodeTable|run\.sym' -- crates/ryo/crates/application/idiomatic-sh-ryo-screen/src/domain/screening/screens   prints nothing (Screens is Send + Sync, words frozen)
      python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py static application/screen   prints nothing
   INTEGRATOR (bead .26 runs these in its per-layer check once this crate joins; not yours: they need real dependencies, the tree-built tm or images, domain/operators/trial.md:885):
      cargo tree -p idiomatic-sh-ryo-screen -e normal --depth 1 --prefix none | sort -u   lists exactly the 8 Ryo crates of MAY IMPORT, idiomatic-sh-ryo-measure and regex, smallvec, rustc-hash, bumpalo
      cargo test -p idiomatic-sh-ryo-screen --features fixtures   passes, no test ignored
      (cd crates/ryo && tm check crates/application/idiomatic-sh-ryo-screen)   exits 0 with the tree-built tm
      bash /workspaces/ryo-poc-evidence/next/build/ports/images.sh $(git rev-parse HEAD) /workspaces/idiomatic-target/screen-landing-images && bash /workspaces/ryo-poc-evidence/next/build/ports/landing/landing-gate.sh $(git rev-parse HEAD) $(git rev-parse --show-toplevel) /workspaces/idiomatic-target/screen-landing-images   prints "step 4 exit 0", and its pair counts equal build 139's (row 19 199,111; row 35 Django 111,944; row 28 hono 4,196)
      for p in fastapi dagster hono ripgrep root; do PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price-root-split.py "$(git rev-parse --short=9 HEAD)" || echo "BREACH $p"; done   prints the ryo_screen row no more than +0.2% against build 139 for each project and no BREACH line (gate-nocopy.md G1)
      for p in fastapi dagster hono ripgrep root; do python3 /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price-malloc-calls.py "$(git rev-parse --short=9 HEAD)" $p || echo "BREACH $p"; done   prints MALLOC no more than +0.5% on each and no BREACH line (gate-nocopy.md G3)
      bash /workspaces/ryo-poc-evidence/next/build/ports/short-check.sh $(git rev-parse HEAD)   prints PASS for every step and exits 0 (the twelve workloads equal build 139's)
      cargo bench -p idiomatic-sh-ryo-screen --bench performance -- --sample-count 3   exits 0 and prints the three growth measures for each bench
      benchmark-collector profile crate:ryo_screen --by-crate --observers all --out /tmp/ryo_screen-profile   exits 0 and writes /tmp/ryo_screen-profile/by-crate.json
      python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py outputs /tmp/ryo_screen-profile --crate ryo_screen   prints nothing

10. DO NOT
   - add a public item or change a line of api.txt; remove a contract
   - take a dictionary in any call but `prepare_screens` (decision 7), or a store or a `FileFacts` in any call
   - copy a column out of the store
   - add a Cargo feature or read an environment switch (`pair-diagnostics`, `VEC_PAIR_*`, `VEC_PAY_PREP` stay behind)
   - hand the measuring adapter to a crate-private service
   - prepare anything per file, or share one `Screens` across workers (M14)
   - screen both passes in one call, or bring back `ScreenPass` (M15, F2)
   - read `host_columns`, `Layout` or a language crate
   - decide rule applicability (execute's)
   - add a verify call after `Verdict`
   - time, count or trace anything outside the injected adapter; import ryo_profile; build an adapter or a tool inside the crate
   - put a point inside a per-cell, per-row, per-element or per-token loop
   - touch anything outside your crate folder, the files moves.tsv names, and build-notes.md; edit a contracts page
   - When an item here is wrong: stop on that item only, write the exact fix (file, line, replacement) in C/application/screen/build-notes.md, carry on

Settled decisions this page applies (DECISIONS.md, accepted 29 Nov): 9.1 the operator's part of screening read from operators'
`Gate`/`StepSummary` and each node's `call`/`inputs`, the language-aware part here; 9.2 `Answered` rows equal evaluated rows;
9.3 and 9.4 as changed by MOVE (M14: built per worker at execute's `open`; M15: two calls, `contents` then `checks`, execute's
fill between); 9.5 rule applicability stays in execute (no applicability here); 9.6 same-layer imports when acyclic: execute
imports this crate (nothing to build here). Sheet decision 7, built to its recommendation (b): `prepare_screens` takes the
worker's `BoundPrograms` and lent dictionary and interns the clause words into it; `prepare_screens` calls
`ryo_relations::Description::class_of` to skip engine relations, as check_session/pairs.rs:87.
