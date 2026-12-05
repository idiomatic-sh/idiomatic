# Build application/project

BEAD: ryo-fmx3.1.13.23.5.14            WORKTREE: /workspaces/ryo-build/project
BRANCH: claude/ryo-tree-project            PR BASE: claude/ryo-tree-execute
CRATE: crates/ryo/crates/application/idiomatic-sh-ryo-cross_file  (package idiomatic-sh-ryo-cross_file, library
ryo_cross_file)
The contract folder stays application/project; the crate is named `cross_file` (DECISIONS.md 11.1). Write no
`ryo_project` name.

**What you are building.** cross_file owns the cross-file phase of a lint call: the rules that look across files. It
reads each project's own facts
(manifests, layout) once per project, holds what each file hands over until its last reader, and runs the cross-file
rules
once, after the last file, for every request of the call. Today this is spread through build 139's executor
(`frontier.rs`,
`project.rs`, `finish/population.rs`, `finish/session.rs`, `replay/readers.rs`, `closed_workers.rs` and the 223-line
`finish_projects`), about 4,400 lines with no contract; its disk reads leave. inbound/lint calls its three use cases:
`project_population` once per project, `receive` after the shard’s last scan, `cross_file` once per call.
Through `new` it is handed
the language port, the store factory, tree's locate, the injected spread (which holds the scheduler), the rule budget
and
the `I: Instruments` adapter.

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.5.14 | this build (the BEAD line above) | open |
| ryo-fmx3.1.13.23.4.171.15 | the spec this build follows (spec.md section 0) | open |
| ryo-fmx3.1.13.23.5.26 | the layer-by-layer integration that runs the INTEGRATOR lines of item 9 | open |
| none yet | a follow-up found while building (one per item in build-notes.md) | none |

## 1. Inputs

| File | What it gives you |
|---|---|
| spec.md | what the crate is: contract, requirements, behaviour, decisions |
| api.txt | the exact public interface (90 public lines: 51 USE CASES, 9 PORTS, 30 FACTORIES) your built crate must equal |
| moves.tsv | every file or range to move, from where, and how it changes (95 rows) |
| tests.tsv | every test that must pass (100 rows) |
| sheet.md | the evidence: sections 5b-5d (each line, what it needs from other sheets, inside the crate), 5j (injection), 5t (files and each concept's line budget), 5u (domain pattern), 6n (hot data stays in the store), 7 (perf gains), 9 (checks), 10 decisions 11 to 23, and the sections "Reconciled with the other crates' needs", "The closed population, read by the run" and "Profiling" |
| ../../BUILD.md | the shared rules, the stubs (section 3 step 3), the lint settings, the PR stack |
| ../../mechanisms.md | M3, M4, M5, M12, M17: the mechanisms this crate carries unchanged |

- Your dependencies are the generated stubs (BUILD.md section 3 step 3:
  `STUB_LOCK=<scratch>/Cargo.lock locked generation from BUILD.md step 3.3`, the lock from
  `2a207464c:crates/ryo/Cargo.lock`).
  Compile project probes against the listed stubs. Run private project tests on the built crate.
  Ryo crates you import (12): idiomatic-sh-ryo-table, -tree (`Locate` only), -symbols, -relations, -operators, -plan
  (only where
  `Programs` hands plan types), -programs, -execute, -language, -scheduler, -corpus (file versions and missing
  contributions), -measure.
  Outside crates: rustc-hash =2.1.3 (build 139's workspace version). Dev: divan (bench).

Decisions already made (spec.md section 10; build as written):

- 11.1: the crate is `cross_file` (package idiomatic-sh-ryo-cross_file, library ryo_cross_file); write no `ryo_project`
  name.
- 11.3: no carried row crosses the cache; on a full scope hit the phase is not entered.
- 11.4: `Environment` and `Authority` move to outbound/corpus; use the supplied FileProject and CorpusPort here.
- 11.5: the budget guard is restored (injected as `RuleBudget`); an over-budget rule answers
  `RuleAnswer::Refused(FileRefusal::OverBudget)`.
- 11.7: same-layer imports when acyclic: this crate imports application/execute.
- 11.8: `cross_file` locates its rows from `RequestFile::Read` bytes through `ryo_tree::LocateService::place_of` per
  row,
  `next_file` between files; write no locate code here.
- 11.11: the project population's cells live in the store. Build `src/domain/population/service.rs` so the read opens a
  store
  from the injected factory. Pass ProjectFileRows to the visit reader, drain_into the fill writer, and pack once per
  file
  (`Tables::pack`, one `S::Packed` block per (relation, file), as build 139's `Part.rows` keys rows by file); build
  `project_population/value.rs` holding those blocks (the owned `ProjectPopulation<K, I>`, Send + Sync), its
  `file_tables`
  writing each
  wanted relation into the lent `fills[n]` by reading the file's block in place through its cursor (build 139's
  `slice`), into
  the store's own spare (`TableFill::take`/`column`). No `HashMap<String, Vec<u64>>` and no owned cell list in any type.
  Lint retains the layout across calls and lends it at scan time. It lends closed_populations to cross_file.
- Borrow SourcePath text for transfer and closed paths. Read Programs::bases for every selected ordinal and
  match every repeated node of an incomplete relation. Return original dependency fingerprints or absence and observed
  kinds for lint's stored proof.
- 11.12 Select layout relations from the supplied load and selected RuleOrdinals. Both lookup keys include root,
  repository base or Given, declared/undeclared search scope and ordered roots, full ordered inventory. Layout keys
  add selected relations; closed collection validates its wanted union. Align inventory_files
  with inputs.inventory independently of admitted files. At collection use
  corpus.missing_contribution only for missing contributions, preserving the actual open error. Lint retains
  ClosedPopulations across calls. Match the full authority, inventory, wanted relations and valid evidence before
  gathering notes. On miss collect from every inventory slot, retain failures and evidence, and release transient
  tables after their last reader.
- 11.14 Borrow sink.numbers(CarrySource) for pack, mapping referenced files and spellings by first encounter, public
  unknowns by reserved identity and the checked absent ID separately. End the borrow before rows. Finalize only the
  transfer dictionary suffix once per shard. Join blocks once in file order.
- 11.15: the cross-file run runs `Programs::plan(rule)` (each rule's own load-time plan) from a `FileBuffers` opened per
  job; a `Crossing.step` or `PlanEmit.step` `n` is `PlanNodeId(n)` of that plan; `request_ended` after each request.
- 11.16 Group by loaded program and canonical host schema. Durable publication supplies capacity one, memory/off the
configured count. Spread only with capacity > 1,
  registered_work >= 128 and multiple nonempty program groups. Use min(capacity, groups) interleaved shards. Serial uses
  accepted_files(files, skipped), workers their job files.
- 11.17 Keep earlier unknowns. For an empty listed frontier request over nonempty inventory emit a file partial for
each inventory path with “project
  phase diagnostic emit: named producer is incomplete: every source partition was explicitly skipped”; skipped stays
  empty. With all syntax rejected append one diagnostic per sorted rejected path and keep those paths as skipped.
- 11.18 Use each request’s loaded plan, binding, actual host values, admitted files and RowKeeping. Validate
  candidates before deduplication. EveryRow keeps duplicates; OnePerKey keeps the lexicographically first typed
  payload. Publish with one AnswerWords per serial run or shard, cloning the handle into each Rows.
- 11.19: skipped files and partial places are named by `ryo_language::FilePath`.
- 11.20: lint checks the project root and hands `ProjectInputs.root_check`; a refused root refuses every project read
  as `FileRefusal::Project(ProjectRefusal::from(String::from(text.as_ref())))`.
- 11.22 Reject reversed spans first. For a file subject with a non-null span key, fetch that file’s bytes, try keys
  in order then subject, skip spans ending beyond the bytes and use the first locatable start. Default to (0, 0).
  Keep a Locate clone per file, next_file once.
- 11.23 Require may_repeat(scope), empty unknowns, incompleteness and skipped lists. Use store-owned same_rows and
  saturated cells through FileBuffers, including shared handles, file-only and zero-width inputs. Preserve schema,
  piece order and owner, the 4096/16384-cell and 32-row limits.
- Picks: lint holds `ProjectPopulationUseCase` directly (pick 4); closed workers seeded by `Dictionary::share` +
  `Dictionary::seeded`; population.rs 374-673 and `bind_tables` are claimed by outbound/store and inbound/lint; test
  groups are
  `<x>_test/<group>/test.rs`.

The population environment receives the language port, store factory, catalog, description and measuring kit at new.
For each ordinal resolve its lowered bases in order, deduplicate project relations within that rule and share only
matching ordered sets. Description.needs_notes partitions the layout. The retained population owns its kit.
Pre-screen witness reads only precollected parts, including known typed empties. Unavailable discards tentative
rows. Combine reads_in_visit with the separate contribution demand before screening. A later file_tables call
uses binary search in the sorted inventory and returns `{path} is not in the project inventory` on a miss.

Sort and deduplicate requested paths for each provider phase, then call observe.entries once. A supported reader's
ordered receipt must equal its input before rows become visible. Otherwise refuse with
`project observation receipt differs from its input`. Unsupported leaves the requested typed tables empty.
Count each successful in-visit read including an unclaimed file, and zero for precollected-only.
Return the original read fingerprint or Missing for every consulted dependency, including unlisted files.
On an inventory-only miss call corpus.missing_contribution(inputs.root, path). Preserve an existing unread refusal.
Publish through execute's `AnswerTable::<S>::publish` with the job store fixed on the type. Construct BindingRefusal,
ProjectRefusal, PartialCause and AnswerText via `From<String>`. Borrow their text and InputReadFailure via `AsRef<str>`.
Move an owned InputReadFailure into String when transferring its text to a report.

The run indexes bindings[rule.binding] for coverage, GivenBase aliases and ordered supplier/local-table pairs.
Use the request's hosted array with the scan's supplier numbering. Use registered_work before closed filtering,
effective capacity above one and multiple nonempty groups to select parallel work at 128. Shard indices interleave
the groups. Serial uses accepted files; shards use job files. Hold one buffer per group plan across requests.
Locate and publish from those buffers before request_ended on every exit. Spread replacements accumulate tagged
answers with JobAnswers::append. Scatter by original request. Drop borrowed callbacks on their owner after join.

Seed the transfer world from the frozen dictionary, destination absent identity and reader vocabularies in order.
Resolve reserved identities by source language and reason position before looking up an ordinary spelling.
Memoize translated words and paths per source world. Missing destination absent returns MissingPublicNull.
Pass normalized Crossing.columns unchanged to pack. At join use Vec<Half> for both renumber maps. A stored Name
contains only its hash. Read packed values through StoredRead and use TableRead::rows_of on the worker piece.
Before nearest selection call as_of_excluding on restricted rows, then read its saved result before request release.

Each budget records cross_file.budget.check with exactly one of fits, exceeds or read_error. Constants live in
the measuring concept's constants.rs. Fits continues, Exceeds refuses that rule with OverBudget. Err returns
CrossFileError::MemoryRead with the original reason. Only lint maps it to the corpus I/O error.

Upgrade 2.6 retains each rule’s own plan and measures the append remainder. Upgrade 4.6 leaves the cost
of shared frozen project tables outside vec open; keep the twelve answer cells and five paired G1 workloads.

## 2. Success criteria

| ID | Criterion | Measure | Pass | Checked by | When |
|---|---|---|---|---|---|
| S1 | Compiles clean | `cargo check --all-targets --all-features`, clippy | 0 errors, 0 warnings | Builder (item 9) | in the worktree, against the stubs |
| S2 | Public interface equals api.txt | `cargo public-api -sss` through `checks/listing-diff.py` | prints nothing (90 public lines) | Builder (item 9) | in the worktree |
| S3 | Every tests.tsv test passes | `cargo test`; the MISSING loop over tests.tsv | every test that reaches no stub passes, none ignored, the 8 compile_fail doctests included; stub failures listed as STUB-GAP; no MISSING line | Builder; Integrator for the full run | worktree; bead .26 |
| S4 | Checklist A-N | section 4 | every line PASS or `n/a` with its reason | Builder and Integrator per row | before done |
| S5 | Findings identical to build 139 | the twelve workloads, `short-check.sh` | identical findings on all twelve | Integrator, gate | after the layer joins |
| S6 | Instructions in this crate (G1) | Callgrind exclusive Ir of `ryo_cross_file::`, `price-root-split.py` with `PRICE_BY_CRATE=1` | at >=1% reference share, no more than +0.2% against build 139 on fastapi, dagster, hono, ripgrep, root (gate-nocopy.md:13) | Integrator | after G1 step 1 traced HEAD |
| S7 | Program total instructions (G1) | the same traces, total Ir | no more than +0.2% on the same five workloads (gate-nocopy.md:13) | Integrator, gate | as above |
| S8 | Allocator calls (G3) | `price-malloc-calls.py` | no workload more than build 139's count +0.5% (gate-nocopy.md:15) | Integrator, gate | as above |
| S9 | Peak memory (G2) | heap high water, nine benches of `window-nine.sh` | at build 139 or better beyond noise, median of three passes (gate-nocopy.md:14) | gate | quiet window |
| S10 | Test-only symbols (G4) | `nm` over tm, vec, vec_ts, vec_rust | 0 symbols matching `Crossings`, `CountingStore`, `dhat` (gate-nocopy.md:16) | Integrator, gate | images built |
| S11 | Bar cell dagster total CPU, one worker (row 7) | window-nine | `median(new) <= median(b139) x (1 + NF)`; b139 18.167 CPU-s, NF 0.75% (gate-outcome.md:299); row 7's 22.12 CPU-s was the figure when it landed | gate | quiet window |
| S12 | Bar cell dagster peak, one worker (row 7) | heap observer high water | as above; b139 419.3 MiB, NF 0.00% (gate-outcome.md:301); row 7's 477.0 MiB was the figure when it landed | gate | quiet window |
| S13 | Bar cell Django peak, one worker (row 23) | heap observer high water | as above; b139 386.1 MiB, NF 0.00% (gate-outcome.md:308) | gate | quiet window |
| S14 | Bar cells Django warm rerun and one edit (decision 11.6) | paired-tag comparison in I5 | no worse than build 139 in the same window beyond NF; nf139 85.8 ms NF 6.67% (gate-outcome.md:309), 2,313.2 ms NF 6.05% (:310); build 139's own earlier figures 68.8 ms and 2,469 ms CPU (checks/stub-workspace.py) | Integrator | quiet window |
| S15 | Per-step seams' landing gate | Callgrind with `InstrumentsOff` | `cross_file.receive`, `cross_file.population.file_tables`, `cross_file.evaluate.memo_hit`, `cross_file.evaluate.memo_miss`, the per-rule-per-request points, `cross_file.spread.job` and the injected `CrossFileSpread::spread` seam: each +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff | Integrator | with G1 |
| S16 | Expected improvements | none of its own: the one-edit and store cells K improves (Django 2,469 -> 475 ms, pandas 389 ms, fastapi 301 ms; row 53) are outbound/cache's and inbound/lint's | this crate must not widen them | gate | quiet window |
| S17 | Bar-cell rule | every cell | no cell worse than build 139 beyond that cell's measured noise floor, build 139 re-measured in the same window, medians of three passes, NF from nf139; an expected improvement that does not show is OWED (gate-outcome.md "The rule") | gate | quiet window |
| S18 | `project=` key kept (G2 of the checklist, N31) | `CHECK_SESSION` | `project=` keeps its name and meaning: `cross_file.cross_file` (build 139's `clocks.project` for `finish_projects`, batch.rs:675-776, :885) plus `cross_file.spread.job` (`project_workers_cpu`, off the owner thread, jobs.rs:11-15), plus inbound/lint's registration share of `clocks.project` (batch.rs:313-365), as build 139's `c.project + c.project_workers_cpu` | Integrator | after lint and sdk join |

## 3. Steps

1. CREATE THE CRATE
   Cargo.toml:
      [package] name = "idiomatic-sh-ryo-cross_file"; [lib] name = "ryo_cross_file"; [lints] workspace = true
      [dependencies] exactly: idiomatic-sh-ryo-table, idiomatic-sh-ryo-tree, idiomatic-sh-ryo-symbols,
      idiomatic-sh-ryo-relations,
         idiomatic-sh-ryo-operators, idiomatic-sh-ryo-plan, idiomatic-sh-ryo-programs, idiomatic-sh-ryo-execute,
         idiomatic-sh-ryo-language, idiomatic-sh-ryo-scheduler, idiomatic-sh-ryo-corpus, idiomatic-sh-ryo-measure,
         rustc-hash
      [dev-dependencies] dhat = "=0.3.3"; divan; and the checks crates `idiomatic-sh-ryo-operators-test`,
      `idiomatic-sh-ryo-execute-test` and `idiomatic-sh-ryo-table-test` (dev-dependencies only; not in IMPORTS). All
      other Ryo collaborators come from the normal imports above.
      Keep the test store, language, point logger and scheduler private to the tests and benchmarks that use them.
      Declare no Cargo features. Build private unit tests under #[cfg(test)].
      [[bench]] name = "performance", harness = false
      Nothing else: no store, cache, screen, rayon, serde.
   The src tree (sheet 5t; every file named by its primitive; each file within 400 lines):

   ```text
   idiomatic-sh-ryo-cross_file/
   ├── Cargo.toml                                 # the manifest of this step: dependencies and benchmark target
   ├── benches/                                   # the crate's benches
   │   └── performance.rs                         # the divan bench: every public method at N and 4N
   ├── tests/                                     # the integration tests
   │   ├── allocations.rs                         # receive, cross_file and file_tables allocate nothing per cell (sheet 6n)
   │   ├── crossings.rs                           # crossings equal the cells read (sheet 6n)
   │   └── points.rs                              # the services enter every point over `PointLog`
   └── src/                                       # the crate's source
       ├── lib.rs                                 # pub mod inbound; pub mod domain; flat pub use of the types and errors
       ├── inbound.rs                             # pub mod use_cases
       ├── inbound/use_cases.rs                   # pub mod project_population; pub mod receive; pub mod cross_file
       ├── inbound/use_cases/project_population.rs  # the population use case's module file
       ├── inbound/use_cases/project_population/  # the project's facts, read once per project
       │   ├── interface.rs                       # `ProjectPopulationUseCase`
       │   ├── use_case.rs                        # `ProjectPopulationUseCaseImpl`
       │   ├── types.rs                           # `ProjectInputs`
       │   └── use_case_test.rs                   # registered real implementation cases
       ├── inbound/use_cases/receive.rs           # the receive use case's module file
       ├── inbound/use_cases/receive/             # one file's hand-over kept after `scan`
       │   ├── interface.rs                       # `ReceiveUseCase`
       │   ├── use_case.rs                        # `ReceiveUseCaseImpl`
       │   └── use_case_test.rs                   # registered real implementation cases
       ├── inbound/use_cases/cross_file.rs        # the cross-file use case's module file
       ├── inbound/use_cases/cross_file/          # the cross-file run, once per call
       │   ├── interface.rs                       # `CrossFileUseCase`
       │   ├── use_case.rs                        # the driver only: `CrossFileUseCaseImpl<E>`, `CrossFileEnv`
       │   ├── types.rs                           # the run, request and answer types and `BudgetCheck` (api.txt USE CASES)
       │   ├── errors.rs                          # `CrossFileError`
       │   ├── use_case_test.rs                   # the case table; use_case_test/<group>.rs and <group>/test.rs per group of item 5
       │   ├── acceptance.feature                 # the two scenarios restated from build 133
       │   └── acceptance.rs                      # their runner
       ├── domain.rs                              # pub mod population; carry; joined; last_reader; repeats; evaluate; spread; budget
       ├── domain/population.rs                   # the population concept's module file
       ├── domain/population/                     # the project read
       │   ├── interface.rs                       # `Population`
       │   ├── service.rs                         # `PopulationService`: the read through the store (decision 11)
       │   └── service_test.rs                    # its cases
       │   ├── types.rs                           # `ProjectReach`
       │   ├── project_population.rs              # module file of the value below
       │   └── project_population/value.rs        # the owned `ProjectPopulation<K, I>` (+ value_test.rs)
       ├── domain/carry.rs                        # the carry concept's module file
       ├── domain/carry/                          # a file's hand-over into the worker's
       │   ├── interface.rs                       # `Carry`
       │   ├── service.rs                         # `CarryService` and `FileHandover`'s `CrossFileSink` impl
       │   └── service_test.rs                    # its cases
       │   ├── types.rs                           # `FileHandover`, `Handovers`
       │   ├── handover.rs                        # module file of the value below
       │   └── handover/value.rs                  # `Handover` (+ value_test.rs)
       ├── domain/joined.rs                       # with joined/{interface, service, service_test}.rs: joined inputs, release
       ├── domain/last_reader.rs                  # with last_reader/{interface, service, service_test}.rs: last-reader counts
       ├── domain/repeats.rs                      # with repeats/{interface, service, service_test}.rs: equal answers once
       ├── domain/evaluate.rs                     # with evaluate/{interface, service, service_test}.rs: one program run
       ├── domain/spread.rs                       # the spread concept's module file
       ├── domain/spread/                         # the call's jobs on workers
       │   ├── interface.rs                       # `CrossFileSpread`, pub (a PORT)
       │   ├── service.rs                         # `SpreadService`
       │   └── service_test.rs                    # its cases
       ├── domain/budget/constants.rs             # budget outcome names
       ├── domain/budget.rs                       # the budget concept's module file
       └── domain/budget/                         # the per-rule budget
           ├── interface.rs                       # `RuleBudget`, pub (FACTORIES)
           ├── service.rs                         # `UnboundedBudget`
           └── service_test.rs                    # its cases
   ```

   Each crate-private concept: `<c>.rs` (mod lines), `interface.rs` (one `pub(crate)` trait), `service.rs`
   (`<C>Service`, stateless).
   `CrossFileSpread` and `RuleBudget` are public (a PORT and a FACTORIES trait); `CrossFilePoint` lives in
   cross_file/types.rs as `pub(crate)`.
2. MOVE THE CODE (moves.tsv, 95 rows)
   Counts by kind: 69 rewritten + 12 left-behind + 6 restored-133 + 4 restored-main + 2 path-only + 1 signature = 94.
   Revisions: X = 2a207464c:crates/ryo/crates/executor/src (build 139), E = f0219b3b3:crates/ryo/crates/engine/src
   (133),
   M = f4ae3bd802 (main). Destinations are under src/ unless shown; "new" rows (source `-`) are files this crate
   creates.

   | Destination | Source -> kind | What changes |
   |---|---|---|
   | Cargo.toml, lib.rs, inbound.rs, inbound/use_cases.rs | 4 new (Cargo.toml and lib.rs restate execute's executor rows) | the manifest of item 1; module files; the root re-exports types only |
   | inbound/use_cases/project_population.rs, interface.rs | 2 new | `ProjectPopulationUseCase::project_population(&Programs, selected_ordinals, ProjectInputs) -> ProjectPopulation` |
   | inbound/use_cases/project_population/use_case.rs | X/check_session/project.rs:52-121 rewritten | `layout(..)` becomes `project_population`: one layout per distinct project relation set of the loaded rules, keyed by (root, full scoped authority, ordered inventory, relation set); the read opens a store from the injected factory, the language fills it, each relation packed once per file (decision 11.11); owned, kept by lint (11.21) |
   | inbound/use_cases/project_population/types.rs | X/check_session/project.rs:629-648 signature | only the shape: `ProjectInputs { root, authority, root_check, inventory, scope, given_inventory, observe, corpus }` and `ProjectRoot { Usable, Refused(ToolMessage) }`; `Environment` and `Authority` are outbound/corpus's |
   | inbound/use_cases/receive.rs, interface.rs | 2 new | receive(&mut Handover) |
   | inbound/use_cases/receive/use_case.rs | X/check_session/worker.rs:190 rewritten | finalize the transfer suffix once per shard |
   | inbound/use_cases/cross_file.rs, interface.rs | 1 new; E/inbound/use_cases/project/interface.rs restored-133 | 133's one-call shape renamed `CrossFileUseCase::cross_file`; body per api.txt (`type Store`, `cross_file(CrossFileRun, Handovers, &mut ClosedPopulations)`) |
   | inbound/use_cases/cross_file/use_case.rs | E/.../project/use_case.rs restored-133; X/check_session/replay/batch.rs:664-886 rewritten; M core/src/application/cross_file/ordinary/service.rs restored-main; X/check_session.rs:284-298 rewritten | `CrossFileUseCaseImpl<E: CrossFileEnv>`; `finish_projects` is the body of `cross_file` (each missing closed population collected from the hand-overs' notes and manifests, 11.12; rules grouped across requests, each running `Programs::plan(rule)`, 11.15; inputs joined in file order, run, place, release); main's budget guard is `E::Budget::check(rule) -> Result<BudgetCheck, ToolMessage>` asked once before each cross-file rule, the memory reading at the edge; `locate_closed` becomes the injected `Locate::place_of` per row, one clone per file id, `next_file` per file (11.22) |
   | inbound/use_cases/cross_file/errors.rs | E/.../project/errors.rs restored-133; M core/src/application/cross_file/errors.rs restored-main | `CrossFileError { WorkersFailed, MemoryRead(ToolMessage) }`; refusals are execute's `FileRefusal::Relation`; no `Budget` variant: over budget is `FileRefusal::OverBudget` per rule |
   | inbound/use_cases/cross_file/types.rs | 1 new | the request and answer types of api.txt |
   | inbound/use_cases/cross_file/acceptance.feature, acceptance.rs, use_case_test.rs | E/.../project/ three files restored-133 | the two scenarios; the runner over `CrossFileUseCaseImpl` with local mocks; the restated main suites go under `use_case_test/` |
   | domain.rs | 1 new | `pub mod` lines of the eight concepts (budget among them) |
   | domain/population.rs, interface.rs, types.rs, service_test.rs | 4 new | crate-internal `Population { reach, populate }`; `ProjectReach { PerFile, WholeProject }`; `reach` over a two-file `Programs` |
   | domain/population/service.rs | X/check_session/project.rs:342-582 rewritten | `request_of`, `visit_of`, `collect`: the project's relations read through `LanguagePort::project`, by both reads (11.12) |
   | domain/population/project_population.rs, value.rs, value_test.rs | 1 new; X/check_session/project.rs:21-51, 122-182, 183-275 rewritten; X/check_session/project_test.rs path-only | `Layout` made opaque as the owned `ProjectPopulation<K, I>` (K = the store's `S::Packed`, one block per (relation, file), one layout per relation set); `slice` is the body of `ProjectTables::file_tables` (reads the block in place and calls file_entries with current path/notes, observes, then calls file_rows); `reads_in_visit` becomes `per_file(rule)`; the two population tests |
   | domain/carry.rs, interface.rs | 2 new | crate-internal `Carry { receive, join }` |
   | domain/carry/service.rs | X/check_session/frontier.rs:290-300, 304-406, 448-555 rewritten; 1 new | `insert_empty` is the `CutFrontier::Empty` arm of `CrossFileSink::frontier`; `Carry::receive` moves the packed blocks execute made (packed once at `rows` by execute, M3) and finalizes the transfer world’s used suffix at shard end (11.14); `transfer`/`receive` are `Carry::join` (workers' `Handovers` joined in file order, blocks re-numbered once, `Tables::renumber`, M4); `CarryService` and `FileHandover`'s `CrossFileSink` impl |
   | domain/carry/types.rs | X/check_session/frontier.rs:186-203 and X/check_session/project.rs:276-282 rewritten | `Part`, `EmptyFrontier`, `FileFrontier` become `FileHandover<'h, S>` (`#[must_use]`, not `Send`) and `Handovers<S>` |
   | domain/carry/handover.rs, value.rs, value_test.rs | 2 new; X/check_session/frontier.rs:204-289, 301-303, 437-447, X/check_session/project.rs:290-299 rewritten | `World` made opaque as `Handover<S>` (`new`, `file`); `Handover::new(seed, absent, vocabularies)` seeds its dictionary per worker with the declared words (M12), not a layer over a frozen base |
   | domain/joined.rs, interface.rs, service_test.rs | 3 new | `Joined { inputs, release }`; a withheld input answers `RuleAnswer::Empty { partial }` with `CrossFileAnswer.skipped` (11.17) |
   | domain/joined/service.rs | X/check_session/frontier.rs:407-436, X/check_session/replay/closed_workers.rs:1-140 rewritten; M execution_runtime/.../project_pass/service/inputs/service.rs restored-main | a rule's joined input read in place from the store's `Population` (M5), released after its last reader; the private `impl PlanInputs` and `impl Resources` of a cross-file job |
   | domain/last_reader.rs, interface.rs | 2 new | `LastReader { count, release }` |
   | domain/last_reader/service.rs, service_test.rs | X/check_session/replay/readers.rs:1-209 rewritten; M execution_runtime/.../project_pass/service.rs restored-main; X/check_session/replay/readers.rs:210-248 path-only | last-reader counts per carried table over every request (rows 7, 23); `uses_of`; `a_shared_frontier_lives_until_its_last_closed_reader` |
   | domain/repeats.rs, interface.rs, service_test.rs | 3 new | `Repeats { prior, remember, seed }` |
   | domain/repeats/service.rs | X/check_session/replay/readers.rs:249-297, X/finish/session/reuse.rs rewritten | `Evaluated`: an equal rule over equal inputs answered once across the requests; `Reuse` is carried (M17) through operators' `FileBuffers::seed` |
   | domain/evaluate.rs, interface.rs, service_test.rs | 3 new | `Evaluate { program }` |
   | domain/evaluate/service.rs | X/check_session/hosted.rs:136-185, X/finish/session.rs:33-284 rewritten | `execute_ids` and `evaluate_covered`: one cross-file program through `Run::run` with the request's hosted tables, `PlanInputs::phase() -> RunPhase::AfterLastFile`; answers published by execute's `AnswerTable::<S>::publish(&run_words, buffers, plan, emit, absent, ..)` with `AdmittedFiles::Listed` and each row's place from the `Locate` clone through the closure |
   | domain/spread.rs, interface.rs, service_test.rs | 3 new | `CrossFileSpread` (pub, a PORT) |
   | domain/budget.rs, interface.rs, service.rs, service_test.rs | 4 new | `RuleBudget { check(RuleOrdinal) -> Result<BudgetCheck, ToolMessage> }` (pub), called once per cross-file rule; `UnboundedBudget` (`new(kit)`, always `Ok(Fits)`); `an_unbounded_budget_fits_every_rule` |
   | domain/spread/service.rs | X/check_session/replay/closed_workers.rs:188-331 rewritten | `Job`, `run`: the cross-file jobs through `SchedulerPort::run` only for a large cohort (more than one worker, at least 128 works, more than one rule group, batch.rs:766), as `min(capacity, nonempty groups)` shards, each opening its store from the injected factory with its `WorkerShare` (11.16) |
   | tests/allocations.rs, tests/crossings.rs | 2 new | NOCOPY 6n |
   | crates/ryo/crates/outbound/idiomatic-sh-ryo-store/src/domain/tables/{population,carried_block}/value.rs | X/finish/population.rs:374-571, 572-673 (2 rows, rewritten) | moved by outbound/store, not by you |

   LEFT BEHIND (12 rows; leave each in place for its owner):

   | Source | Goes to |
   |---|---|
   | E/.../project/fixtures.rs | gone: built over 133's `FrontierSource` and `FoundRows` |
   | X/check_session/stored_block.rs | nothing carried is stored (DECISIONS.md 11.3) |
   | X/finish/population.rs:371-373 | outbound/store: the packed column layout of carried rows (`Tables::pack`, `Tables::renumber`, `Population`, M3-M5) |
   | X/check_session/replay/closed_workers.rs:141-187 | `SharedTable`, `SharedPopulation`: the store's packed form (`Tables::Packed: TableRead + Send + Sync`) |
   | X/check_session/frontier.rs:1-9 | application/execute: what one file carries, in the file's lend |
   | X/check_session/source.rs:66-69 | `takes_environment`: the language's `uses_project`, declared at link (perf row 4, outbound/language) |
   | M execution_runtime/src/outbound/facts/interface.rs | no spill adapter (store decision 3); the worker's store holds carried tables |
   | M execution_runtime/.../program/project_phase/** | replaced by `CrossFileUseCase` (its proof restated, tests.tsv) |
   | M execution_runtime/.../program/observation_stage/** | replaced by `cross_file`'s jobs through the scheduler |
   | M core/src/application/cross_file/service.rs | replaced by `CrossFileUseCaseImpl::new`; publication is inbound/lint's |
   | X/check_session/hosted.rs:8-55 | `Snapshot`: the whole-session replay is dropped |
   | X/check_session/hosted.rs:56-134 | `bind_tables`: moved by inbound/lint |

   Also left (named in the sheet, other crates' code): project.rs:283-289, 300-337, 583-628 (`Authority`, `Environment`,
   std::fs)
   to
   outbound/corpus (decision 11.4); frontier.rs:266-273 (restore) nowhere (decision 11.3); finish/subject_scope.rs,
   partition.rs,
   session/demand.rs to domain/plan at load and operators' `SubjectScope`; jobs.rs to outbound/scheduler;
   replay/batch.rs:280-350 to
   inbound/lint (the route per request); main's facts port, project_phase, observation_stage and
   core
   `CrossFile` replaced by the three use cases.

3. MATCH THE INTERFACE (api.txt, 90 lines)
   The built crate's generated listing must equal the three sections of api.txt with the tags removed.

   | Group | Lines | Items |
   |---|---|---|
   | USE CASES | 51 | The three use cases and their request, population, handover, evidence and report types are listed in api.txt. |
   | PORTS | 9 | `CrossFileSpread<S>::spread`, `CrossFileJobs`, `JobAnswers` |
   | FACTORIES (not a contract) | 30 | `CrossFileUseCaseImpl<E>` with `new(Arc<dyn LanguagePort>, E::Stores, E::Run, E::Locate, E::Spread, E::Budget, E::Instruments)`, its impl and `Store`; `CrossFileEnv` with `Stores`, `Run`, `Locate`, `Instruments`, `Spread`, `Budget`; `ProjectPopulationUseCaseImpl<E>` with `new(port, stores, catalog, description, kit)` and its impl; `ReceiveUseCaseImpl<I>` with `new(I)` and its impl; `SpreadService<I>` with `new(Arc<dyn SchedulerPort>, WorkerCount, I)` and its `CrossFileSpread` impl; `RuleBudget::check`, `UnboundedBudget` with `new` and its impl |

   Must NOT be public (NO LONGER PUBLIC): `CrossFilePoint` (28 variants) and its `From<CrossFilePoint> for PointName`
   stay
   `pub(crate)`; the earlier `new`s (with the scheduler, without the adapter), `ReceiveUseCaseImpl` without `I`,
   `CrossFileEnv::Profile`, `CrossFileRun.budget`, and every main and executor item listed there stay gone. The seven
   unit
   services are crate-private.

4. WIRE ITS DEPENDENCIES
   a) Constructors

   | Constructor / factory | What it is handed | Who calls it |
   |---|---|---|
   | `CrossFileUseCaseImpl::<E: CrossFileEnv>::new(Arc<dyn LanguagePort>, E::Stores, E::Run, E::Locate, E::Spread, E::Budget, E::Instruments)` | the language port (`ryo_language::LanguagePort`, crossed once per project), the store factory (`ryo_table::StoreFactory`), operators' run (`ryo_operators::Run<Store>`, generic: build 139's `finish::Exec` per cross-file program), tree's locate (`ryo_tree::Locate + Clone + Send + Sync`, one clone per file id), the spread (`CrossFileSpread<Store>`), the rule budget (`RuleBudget`), the adapter `I: ryo_measure::Instruments` | the edges (`ryo_cli::resources::run`, `ryo::linter::Linter::new`, `ryo::query::run`), handed to inbound/lint |
   | `ProjectPopulationUseCaseImpl::<E>::new(port, stores, catalog, description, kit)` | the language port, store factory, catalog, description and adapter | the same edges |
   | `ReceiveUseCaseImpl::<I>::new(I)` | the adapter | the same edges |
   | `SpreadService::<I>::new(Arc<dyn SchedulerPort>, WorkerCount, I)` | the scheduler port (`ryo_scheduler::SchedulerPort`, crossed once per job batch), the effective worker capacity the cohort rule and the shards read (one for durable publication, configured capacity for memory/off), the adapter | the same edges, as `E::Spread` |
   | `UnboundedBudget::new(kit)` | the kit to record Fits | the lint edge; the rows edge passes lint's `ResidentMemoryBudget` instead |

   Form B for the use case (one `CrossFileEnv`, seven collaborators); form B for the population (ProjectPopulationEnv,
   five collaborators). Every
   collaborator is
   generic; `dyn` only on `Arc<dyn LanguagePort>`, `Arc<dyn SchedulerPort>` (once per project or job batch), `&dyn
   HostTables`,
   and `&(dyn FileProject + Sync)`.
   b) Never built or reached for here: a store (made only from the injected factory, per job with its `WorkerShare`), a
   store type by name, a scheduler or a thread or rayon (the scheduler comes in through `SpreadService`), a memory
   reading
   (the budget
   comes in), a clock, a cache, the disk or an `Environment` (`std::fs`), another crate's service, a global, static or
   singleton,
   an `Instruments` adapter or a real tool. No method takes a store or a factory (PATTERN.md section 7; `check-di.py`,
   no exemptions).
   c) No config flags. No Cargo features; no environment read; no mode or boolean argument
   that
   picks an algorithm; no `cfg` switch.

   | Build 139 flag in this code | Replaced by |
   |---|---|
   | main's `run.budget` (`within(memory.resident_bytes()?, run.budget, ..)`, ordinary/service.rs:34; build 139 has no budget) | the injected `CrossFileEnv::Budget: RuleBudget` (`UnboundedBudget` here; `ResidentMemoryBudget` in lint) |
   | the operators' `Profile` ledger (`enter`/`leave` project.rs:423-569, batch.rs:676-810, `flush` closed_workers.rs:308) | dropped; the adapter's points replace it |
   | build 139's `thread_cpu()` around the cross-file run (batch.rs:675, :758, :776) | dropped: the edge times `cross_file`; the jobs' CPU off the owner thread (jobs.rs:13) is `InstrumentsRunCountersAdapter`' reading at `cross_file.spread.job` |
   | the stored-frontier restore (`restore_frontier`, `SharedWords`) | gone: nothing carried crosses the cache (decision 11.3) |

   Kept as data, not switches: `ProjectReach { PerFile, WholeProject }`, `ProjectRoot::{Usable, Refused}`,
   `RequestFile::{Read, Unread, Absent}` (computed from data). Swappable parts taken instead: `CrossFileSpread`
   (cohort rule and jobs) and
   `RuleBudget`.
5. WRITE THE TESTS (tests.tsv, 100 rows)
   Register each unit test under the destination module (including test.rs as test) followed by the entire
   tests.tsv test_name. Keep same-named source cases in their distinct submodules. In interface.rs mark each
   compile_fail block with a doc line `/// // SOURCE_PATH:SOURCE_LINE` immediately above its fence. Register the
   two feature scenarios in acceptance.rs as empty_rule_set and frontier_row.
   Register private tests for population routing, final shard transfer and cross-file behavior in their use_case_test
   modules. B3 exercises the project implementations of ProjectTables and CrossFileSink directly.
   B4 checks their harness names. I2 executes them.
   Run the contract checks of spec 5.5 with five calls: `ryo_operators_test::plan_inputs_cases!` and
   `ryo_operators_test::resources_cases!` in `src/domain/joined/service_test.rs`,
   `ryo_execute_test::project_tables_cases!` in `src/domain/population/project_population/value_test.rs` and
   `ryo_execute_test::cross_file_sink_cases!` and `ryo_table_test::carry_numbers_cases!` in
   `src/domain/carry/handover/value_test.rs`. Each `<make>` is the
   expression of the spec 5.5 table. tests.tsv has one row for each call.
   Counts: 71 restated, 3 carried, 26 new = 100.
   Restate 36 project-phase cases including lineage::succeeds. The ten cutting and rewrites tests go to domain/plan.
   Restate refusal_order/frontiers, core cross_file (rendering goes to execute), project budget, file-analysis
   manifest; project_input; frontier_coverage; project_pass; frontiers; project_source; 8 compile_fail doctests;
   133's test and two scenarios. The budget tests are restated against `FileRefusal::OverBudget`; the frontiers test
   and the two refusal_order/frontiers tests against `RuleAnswer::Empty` with its partials and `CrossFileAnswer.skipped`
   (11.17). The tip's four environment tests (`takes_environment`) are inbound/lint's (ledger L43).
   Carried: the shared-frontier and two population tests.
   The local adapter tests exercise ProjectPopulation reads and FileHandover transfers with project-owned inputs.
   Other new tests cover allocations, silent files, read-once populations, run-once rules, points, the spread policy,
   budget's service test, the listing check. `a_declaration_is_told_by_its_content_not_by_the_room_it_was_in` goes to
   outbound/store.
   Each test uses private local mocks for external ports. Tests are grouped by file below.
   File `src/inbound/use_cases/cross_file/use_case_test/applicability/test.rs` (restated, 1): through `cross_file`: the
   project...
      `applicability::project_frontiers_distinguish_explicit_rejection_from_missing_or_conflicting_inputs`
   File `src/inbound/use_cases/cross_file/use_case_test/axis/test.rs` (restated, 3): through `cross_file`: the project
   phase's a...
      `axis::an_axis_after_the_files_answers_the_parents_it_answers_in_each_file`,
      `axis::a_join_with_reach_after_the_files_answers_what_it_reaches_in_each_file`,
      `axis::an_anti_join_over_the_self_join_of_syntax_child_ordinals_answers_the_first_token`
   File `src/inbound/use_cases/cross_file/use_case_test/consumers/test.rs` (restated, 3): through `cross_file`: the
   project phas...
      `consumers::two_project_consumers_bind_their_own_slots_to_the_same_producer_in_both_orders`,
      `consumers::every_callback_numbers_an_occurrence_by_its_place_among_all_declared_occurrences`,
      `consumers::a_publication_held_past_its_stage_is_refused_by_the_next_stage`
   File `src/inbound/use_cases/cross_file/use_case_test/declared_empty/test.rs` (restated, 3): through `cross_file`: the
   project...
      `declared_empty::declared_empty_observation_defers_in_file_and_publishes_typed_empty_in_project`,
      `declared_empty::no_query_is_unavailable_rather_than_an_empty_population`,
      `declared_empty::missing_declarations_outputs_and_mismatched_schemas_are_not_closed_empty`
   File `src/inbound/use_cases/cross_file/use_case_test/grouping/test.rs` (restated, 1): through `cross_file`: the
   project phase...
      `grouping::project_grouping_reads_only_actual_captured_function_names`
   File `src/inbound/use_cases/cross_file/use_case_test/members/test.rs` (restated, 2): through `cross_file`: the
   project phase'...
      `members::each_member_of_a_binding_reads_its_own_producer`,
      `members::each_member_of_a_file_binding_reads_its_own_producer`
   File `src/inbound/use_cases/cross_file/use_case_test/merged/test.rs` (restated, 1): through `cross_file`: the project
   phase's...
      `merged::a_partial_input_and_an_inapplicable_input_merge_into_a_partial_answer`
   File `src/inbound/use_cases/cross_file/use_case_test/named_selection/test.rs` (restated, 1): through `cross_file`:
   the projec...
      `named_selection::named_function_selection_replays_without_running_project_steps_or_hiding_absence`
   File `src/inbound/use_cases/cross_file/use_case_test/negative/test.rs` (restated, 2): through `cross_file`: the
   project phase...
      `negative::deferral::a_file_emit_defers_at_project_scope_but_its_real_file_failure_is_not_deferred`,
      `negative::deferral::a_skipped_project_frontier_preserves_the_later_original_file_error_index`
   File `src/inbound/use_cases/cross_file/use_case_test/pass/test.rs` (restated, 1): through `cross_file`: the project
   phase's p...
      `pass::succeeds`
   File `src/inbound/use_cases/cross_file/use_case_test/population_reads/test.rs` (restated, 2): through `cross_file`:
   the proje...
      `population_reads::two_declared_roots_of_one_population_read_the_provider_once`,
      `population_reads::an_observed_population_is_a_separate_acquisition_with_the_same_answer`
   File `src/inbound/use_cases/cross_file/use_case_test/restoration/test.rs` (restated, 7): through `cross_file`: the
   project ph...
      `restoration::partition::modes::named_absence_keeps_good_file_bags_and_orders_while_bad_file_stays_unknown`,
      `restoration::partition::modes::partial_left_and_complete_empty_right_preserve_known_positive_rows`,
      `restoration::partition::modes::empty_rekeying_join_widens_uncertainty_but_file_equality_keeps_good_files_known`,
`restoration::partition::modes::current_partial_project_publication_retains_owner_provenance_through_real_consumer`,
      `restoration::partition::modes::current_project_relation_coverage_precedes_rekeying_and_survives_named_handover`,
      `restoration::partition::modes::a_rule_with_inapplicable_files_reads_a_restored_observation_as_a_rule_without`,
      `restoration::restored_named_frontier_keeps_skipped_partition_provenance_despite_complete_readiness`
   File `src/inbound/use_cases/cross_file/use_case_test/row_by_row/test.rs` (restated, 2): through `cross_file`: the
   project pha...
      `row_by_row::row_by_row_refusals_and_their_readers_after_the_files_answer_as_the_interpreter`,
      `row_by_row::multi_column_readers_after_the_files_answer_as_the_interpreter`
   File `src/inbound/use_cases/cross_file/use_case_test/settle/test.rs` (restated, 1): through `cross_file`: the project
   phase's...
      `settle::succeeds`
   File `src/inbound/use_cases/cross_file/use_case_test/skipped_frontier/test.rs` (restated, 1): through `cross_file`:
   the proje...
      `skipped_frontier::wholly_skipped_frontier_is_unavailable_without_fabricating_a_schema_or_rows`
   File `src/inbound/use_cases/cross_file/use_case_test/text_identity/test.rs` (restated, 1): through `cross_file`: the
   project...
      `text_identity::project_text_identity_does_not_depend_on_inherited_arenas`
   File `src/inbound/use_cases/cross_file/use_case_test/union/test.rs` (restated, 3): through `cross_file`: the project
   phase's...
      `union::project_observation_union_semantic_calls_use_members_without_a_restored_union`,
      `union::refused_project_union_frontier_prevents_union_semantic_calls_with_available_members`,
      `union::project_hosted_text_joins_named_publication_text_by_spelling`
   File `src/inbound/use_cases/cross_file/use_case_test/refusals/test.rs` (restated, 2): refusals over carried inputs
   answer as...
      `refusal_order::frontiers::refusals_handed_across_the_files_answer_as_the_interpreter`,
      `refusal_order::frontiers::refusals_over_a_frontier_no_file_handed_over_answer_as_the_interpreter`
   File `src/inbound/use_cases/project_population/use_case_test.rs` (restated, 1): a request's project input reaches the
   populat...
      `project_input::succeeds`
   File `src/domain/joined/service_test.rs` (restated, 1): a withheld carried input answers `RuleAnswer::Empty` with
   its partials and skipped files
      `frontiers::succeeds`
   File `src/domain/last_reader/service_test.rs` (restated, 2): held once
      `project_pass::handovers::succeeds`, `project_pass::reads::succeeds`
   File `src/domain/population/service_test.rs` (restated, 1): the project's relations are read from the language's
   project answer
      `project_source::succeeds`
   File `src/inbound/use_cases/receive/use_case_test.rs` (restated, 2): a manifest file reaches the hand-over through
   `CrossFile`...
      `manifest::succeeds`, `manifest::refuses`
   File `src/inbound/use_cases/cross_file/use_case_test/cross_file/test.rs` (restated, 10): main's
   cross-file application: publi...
      `publication::succeeds`, `cross_file::succeeds`, `cross_file::refuses`, `budget::succeeds`, `fed::succeeds`,
      `generation::succeeds`, `partials::succeeds`, `population::succeeds`, `root_set::succeeds`,
      `single_rule::succeeds`
   File `src/inbound/use_cases/cross_file/use_case_test/budget/test.rs` (restated, 3): decision 11.5:
   `BudgetCheck::Exceeds` bef...
      `project_budget::succeeds`, `project_budget::refuses`, `project_budget::fails`
   File `src/domain/carry/service_test.rs` (restated, 2): a carried input's coverage: partial files are reported, never
   answered...
      `frontier_coverage::succeeds`, `frontier_coverage::refuses`
   File `src/inbound/use_cases/cross_file/interface.rs` (restated, 8): the seam holds at compile time: `Handover`'s
   fields canno...
      `compile_fail doctest at line 14`, `compile_fail doctest at line 25`, `compile_fail doctest at line 29`,
      `compile_fail doctest at line 39`, `compile_fail doctest at line 98`, `compile_fail doctest at line 17`,
      `compile_fail doctest at line 21`, `compile_fail doctest at line 29`
   File `src/domain/last_reader/service_test.rs` (carried, 1): a carried table lives until its last reader in any
   request, resta...
      `a_shared_frontier_lives_until_its_last_closed_reader`
   File `src/domain/population/project_population/value_test.rs` (2 carried, 1 new): a file's slice through
   `ProjectTables::file_tables`.
      `a_relation_read_in_the_visit_gives_each_file_the_rows_the_project_phase_gives_it`,
      `a_language_that_does_not_answer_one_file_alone_keeps_its_relation_on_the_closed_path`, `population_reports_visit_reads`
   File `src/inbound/use_cases/cross_file/use_case_test.rs` (restated, 1): the cross-file use case's case table
      `succeeds`
   File `src/inbound/use_cases/cross_file/acceptance.feature` (restated, 2): 133's cross-file acceptance, over `receive`
   then `cross_file`.
      `Scenario: an empty rule set's project pass finds nothing`,
      `Scenario: a frontier row emitted by a file reaches the project pass`
   File `tests/allocations.rs` (new, 3): NOCOPY 6n: equal allocations at 1,000 and 4,000 rows.
   Exercise the same paths at 100,000 rows in a separate stress case.
      `cross_file_allocates_nothing_per_cell`, `peak_does_not_grow_with_files_times_rules`,
      `project_tables_allocate_nothing_per_cell`
   File `tests/crossings.rs` (new, 1): NOCOPY 6n: `owned_cell == 0`, `fact_cell + fact_at == 4 * N`, `pack == 4`,
   `renumber` once per block, `population` once per joined input, no `lend`, per job
      `cross_file_crossings_equal_the_cells_read`
   File `src/inbound/use_cases/cross_file/use_case_test.rs` (new, 1): planted bugs each fail: release before the
   last reader
      `cross_file_contract`
   File `src/domain/carry/handover/value_test.rs` (new, 1): a `FileHandover` no sink method was called on adds nothing
   to the `H`...
      `handover_keeps_nothing_of_a_silent_file`
   File `src/domain/budget/service_test.rs` (new, 1): `UnboundedBudget` answers `Ok(Fits)` for every rule
      `an_unbounded_budget_fits_every_rule`
   File `src/domain/population/service_test.rs` (new, 1): `populate` asks the language for each project relation once
   per project
      `population_reads_each_relation_once`
   File `src/domain/carry/service_test.rs` (new, 1): assert joined rows and file identity after FileHandover transfer.
      `file_handover_keeps_packed_rows`
   File `src/inbound/use_cases/cross_file/use_case_test/cross_file/test.rs` (new, 2): over two requests of three files
   each, wit...
      `cross_file_rules_run_once_per_run`, `nothing_is_carried_between_runs`
   File `src/inbound/use_cases/cross_file/use_case_test.rs` (new, 3): the closed read and the request's files
      `a_refused_project_root_refuses_every_rule_that_reads_the_project`,
      `the_closed_population_reads_the_handed_notes_and_manifests`,
      `a_listed_file_that_is_not_there_is_named_by_the_file_inventory`
   checks (every gate) (new, 1): the built listing equals api.txt: cross_file answers execute's RuleAnswer per rule
   plus...
      `listing: one answer type`
   File `src/inbound/use_cases/cross_file/use_case_test/lineage/test.rs` (restated, 1): through `cross_file`: a step
   each file h...
      `lineage::succeeds`
   File `tests/points.rs` (new, 1): the crate's services over `PointLog` (`PointLog::default()`) run
   the local workload and require a positive, balanced count for each expected point.
      `project_enters_every_point`
   File `src/domain/spread/service_test.rs` (new, 1): `SpreadService` over the local scheduler runs
   serial and interleaved shard assignments.
      `spread_service_passes_the_cross_file_spread_contract`
   File `src/inbound/use_cases/cross_file/use_case_test.rs` (new, 1): a recording `CrossFileSpread` fixture swapped in
   through a...
      `cross_file_calls_the_injected_spread_once_per_call`

6. PROFILE (locked spec: spec.md section 9; read by checks/profiling.py)
   Default compositions pass `InstrumentsOff`.
   `Instruments` has `enter`, `leave`, `outcome` only, so this crate reads no thread CPU: build 139's clock keys it fed
      are
   `ryo_profile::outbound::instruments::adapters::run_counters::adapter::InstrumentsRunCountersAdapter`' readings at
      this crate's points, printed by that adapter under build 139's names.
   TAKES INSTRUMENTS: `CrossFileUseCaseImpl::new`, `ProjectPopulationUseCaseImpl::new`, `ReceiveUseCaseImpl::new`,
      `SpreadService::new`, `UnboundedBudget::new` each `I: ryo_measure::instruments::interface::Instruments` (generic,
      never dyn), or
      `E::Instruments` of its environment; the edge hands a clone of its adapter (`ryo_measure::InstrumentsOff` in the
      product and gate images)
   POINTS: `cross_file.project_population` (`ProjectPopulation`); `cross_file.population.files` (`PopulationFiles`);
      `cross_file.population.entries` (`PopulationEntries`); `cross_file.population.observe` (`PopulationObserve`);
      `cross_file.population.numbers` (`PopulationNumbers`); `cross_file.population.provider` (`PopulationProvider`);
      `cross_file.population.file_tables` (`PopulationFileTables`) (per step); `cross_file.receive` (`Receive`) (per
      step); `cross_file.cross_file` (`CrossFile`); `cross_file.carry.join` (`CarryJoin`);
      `cross_file.last_reader.count` (`LastReaderCount`); `cross_file.joined.inputs` (`JoinedInputs`);
      `cross_file.repeats.prior` (`RepeatsPrior`) (per step); `cross_file.joined.number` (`JoinedNumber`);
      `cross_file.evaluate.program` (`EvaluateProgram`); `cross_file.evaluate.bind_hosted` (`EvaluateBindHosted`);
      `cross_file.evaluate.setup` (`EvaluateSetup`); `cross_file.evaluate.memo_hit` (`EvaluateMemoHit`) (per step);
      `cross_file.evaluate.memo_miss` (`EvaluateMemoMiss`) (per step); `cross_file.evaluate.frame` (`EvaluateFrame`);
      `cross_file.evaluate.publish` (`EvaluatePublish`); `cross_file.locate` (`Locate`) (per step);
      `cross_file.last_reader.release` (`LastReaderRelease`) (per step); `cross_file.spread` (`Spread`);
      `cross_file.spread.job` (`SpreadJob`) (per step); `cross_file.share` (`Share`); `cross_file.locate.next_file`
      (`LocateNextFile`); `cross_file.budget.check` (`BudgetCheck`)
   WHO ENTERS WHICH: `ProjectPopulationUseCaseImpl` enters `cross_file.project_population` during layout creation; the
   retained kit times file_tables on every visit.
      The coordinator enters collection subpoints on closed misses; each budget enters cross_file.budget.check;
      `ReceiveUseCaseImpl` enters `cross_file.receive`; `SpreadService` enters `cross_file.spread` and
         `cross_file.spread.job`;
      `CrossFileUseCaseImpl` enters the rest, around its calls into the private services. The last two points are the
      per-call calls of symbols and tree their locked specs assign to the caller.
   NOT MEASURED AT A POINT: each place below is per cell, per row, per element or per token; measured out of process by
      crate
      relations split by notes (`Description::needs_notes`): none: per-element
      provider cells decoded into the population: none: per-cell
      one row located: none: per-row
      keyed reads of joined blocks (`Tables::pieces`, each piece read in hand): none: per-row
      the six unit services (`PopulationService`, `CarryService`, `JoinedService`, `LastReaderService`,
         `RepeatsService`, `EvaluateService`): take no adapter; measured at the use cases' points around them
   OUTCOMES: each answer is its own point: `cross_file.evaluate.memo_hit` and `cross_file.evaluate.memo_miss`;
      `cross_file.repeats.prior` counts 1 on a hit and 0 on a miss. Budget emits exactly one fits, exceeds or read_error
      outcome.
   SWAPPABLE PARTS: spreading the call's work on workers (cohort rule, jobs) -> `cross_file.spread`; trait
      `CrossFileSpread` (domain/spread/interface.rs; the locked spec's `Spread`, named `CrossFileSpread` on the
      listing); the per-rule budget -> trait `RuleBudget` (domain/budget/interface.rs)
   OWNS: P3 (`project`: the cross-file jobs' CPU, `InstrumentsRunCountersAdapter`' reading at `cross_file.spread.job`;
      the edge adds its own timing of `cross_file`), P32 (`visit_projects`: one per successful layout visit whose
      project tables
      `ProjectTables::file_tables` lends, counted by execute's scan in `ScanCounters.visit_projects`, as build 139's
      visit counts it, check_session.rs:1405)
   BENCH: benches/performance.rs (divan, harness = false) through the crate's public `new` with `InstrumentsOff::new()`
      and local benchmark inputs: `project_population/project_population`, `receive/receive`, `cross_file/cross_file`,
      `spread/spread`, `budget/check`, over the local language mock, each at N and 4N printing ns-per-element,
      ns-per-element-4n,
      growth-percent
      The population bench calls project_population with two selected sets. Receive ends the file borrow before
      finalizing a packed shard. Cross-file evaluates a nonempty closed group. Inject a bench-local spread around
      SpreadService. Time spread when cross_file supplies its real jobs.
      Run cross_file with that policy before timing and check the original request order.
      Budget calls UnboundedBudget::new(kit).check(rule) and consumes Fits. Register all five in performance/cross_file.
   LANDING GATE:
      `cross_file.receive` (per shard) and `cross_file.population.file_tables` (per layout visit): +0.2% instructions
      or less against build
         139 on fastapi and dagster, with InstrumentsOff.
      `cross_file.evaluate.memo_hit` and `cross_file.evaluate.memo_miss` (per plan node, the per-step class): +0.2%
         instructions or less against build 139 on fastapi and dagster, with InstrumentsOff.
      The per-rule-per-request points (`cross_file.joined.*`, `cross_file.repeats.prior`, `cross_file.evaluate.*`,
         `cross_file.locate`, `cross_file.last_reader.release`) and `cross_file.spread.job`: +0.2% instructions or less
         against build 139 on fastapi and dagster, with InstrumentsOff.
      The injected `CrossFileSpread::spread` seam (per call, generic, never `dyn`): +0.2% instructions or less against
         build 139 on fastapi and dagster, with InstrumentsOff.
   MAY IMPORT: table, tree, symbols, relations, operators, plan, programs, execute, language, scheduler, corpus, measure
      (idiomatic-sh-ryo-measure); dev dependencies are dhat and divan.
      PointLog and the publication lookup are private to the tests.
   DO NOT: time, count or trace anything outside the injected adapter; import ryo_profile; build an adapter or a tool
      inside the crate; put a point inside a per-cell, per-row, per-element or per-token loop; hand the adapter to a
      crate-private service
   DONE WHEN: I7, I8, I9

7. HOLD THE PERFORMANCE
   Rows 4, 7, 23 (perf-gains.tsv; sheet.md section 7), and 18, 1, 2, 14, 53 touched; row 13 is not carried (M12).

   | Perf gain it carries (perf row, what it is) | Where it lives in this crate | What in the interface it depends on |
   |---|---|---|
   | 4 project environment only for files whose language uses the project (without it +25% CPU, +70 MiB) | never builds an environment; project relations read once per key only for relations a loaded rule reads | the supplied FileProject for entries and CorpusPort for late missing contributions; the language's `uses_project` at link |
   | 7 file-local rules leave the cross-file phase; inputs released after the last reader (dagster 26.13 -> 22.12 CPU-s, 1,245.4 -> 477.0 MiB) | carry/ takes only what execute sends; last_reader/ counts readers per carried table and releases inside the run | `ReceiveUseCase::receive`, `FileHandover: CrossFileSink`, `CrossFileUseCase::cross_file` |
   | 23 shared project populations; closed capture by subject (peak 9,487.7 -> 1,874.2 MiB; project 29.3 -> 3.6) | one closed population per project shared by every request that reads it, retained by lint when reusable; transient tables released after their last reader; joined input read by key, pieces in hand (`Tables::pieces(&joined, column, key)`, `Tables::reach`; build 139's `Population::find`, `contains_keys`, `neighbors`, `probe`, population.rs:490-567), `full()` made once for a whole read; equal producers share one held table | `CrossFileRequest.inputs`, `ProjectPopulation<K, I>` |
   | 18 answers as packed tables per rule | each `CrossFileAnswer` holds one execute `RuleAnswer::Rows` per rule, no per-row callback | `CrossFileAnswer.answer: RuleAnswer<S>` |
   | 1 the cut computed once when rules load | read from `Programs`, never recomputed here | `CrossFileRequest.programs` |
   | 2, 53, 14 nothing carried crosses the cache; on a full scope hit the phase is not entered | no call writes or restores carried rows (decision 11.3) | nothing in this interface |

   Rules: carried tables packed once at `rows` by execute, re-numbered once at the join, read in place through
   `population` once per joined input, released after the last reader in any request inside the run; one
   validated collection per scoped inventory and wanted set; equal hand-overs held once; cross-file jobs through
   `SchedulerPort::run`
   only for a
   large cohort; no carried row in the cache.
   Mechanisms you must not change (mechanisms.md): M3 `pack` runs at `CrossFileSink::rows` (build 139's `World::carry`);
   M4 no
   `lend`: the join re-numbers each block once (`Tables::renumber`, build 139's `World::receive`); M5 cross-file kernels
   read the
   store's `Population` in place; M12 `Handover::new` seeds its dictionary per worker, not a layer over a frozen
   base; M17 `Reuse` is carried through
   `FileBuffers::seed`.
   How each perf criterion of the Success table is measured:

   | Criterion | Command and workload | Who |
   |---|---|---|
   | G1 per crate and total | the `PRICE_BY_CRATE=1` loop of item 9 over fastapi, dagster, hono, ripgrep, root, after gate-nocopy.md G1 step 1 traced HEAD | Integrator |
   | G3 allocator calls | `price-malloc-calls.py` over the same traces (gate-nocopy.md:88) | Integrator, gate |
   | G2 peak and the bar cells | `window-nine.sh` three passes beside build 139 (gate-outcome.md "Commands") | gate |
   | Django warm rerun and one edit | paired-tag comparison in I5 (item 9) | Integrator |
   | G4 | `nm --defined-only OUTDIR/{tm,vec,vec_ts,vec_rust}` counted for `Crossings`, `CountingStore`, `dhat`: 0 (gate-nocopy.md:100) | Integrator, gate |
   | Landing-gate lines | the G1 traces with `InstrumentsOff`, fastapi and dagster | Integrator |
   | Allocation and crossing tests | `cargo test -p idiomatic-sh-ryo-cross_file --all-features --test allocations --test crossings -- --test-threads=1` | Integrator |

   The benchmarks that prove it:

   | Benchmark | What it proves for this crate | Command | Pass | Builder or Integrator |
   |---|---|---|---|---|
   | benches/performance.rs (divan): `project_population/project_population`, `receive/receive`, `cross_file/cross_file`, `spread/spread`, `budget/check` | each public method alone is no slower and grows no worse than linearly; held by the `performance/cross_file` Asymptote lock | `cargo bench --manifest-path "$T" -p "$PKG" --bench performance -- --sample-count 3` | exits 0, prints ns-per-element, ns-per-element-4n, growth-percent for each bench | Builder compiles it (`--all-targets`); Integrator runs it |
   | the crate's profile | every per-crate measure reports `ryo_cross_file` | I8 and I9: separate build, bench, exercising and zero-file profiles through matrix-set, then metered evidence | no `MISSING` line | Integrator |
   | allocation tests (`dhat`, N and 4N) | `receive`, `cross_file` and `file_tables` allocate nothing per cell; peak does not grow with files times rules; crossings equal the cells read | `cargo test -p idiomatic-sh-ryo-cross_file --all-features --test allocations --test crossings -- --test-threads=1` | passes | Integrator |
   | price lines by crate (Callgrind) | exclusive Ir of `ryo_cross_file::` within +0.2% | the `PRICE_BY_CRATE=1` loop of item 9 | a `CRATE ryo_cross_file` line within +0.2% at >=1% reference share, no BREACH | Integrator |
   | window-warm | Django warm rerun and one edit (decision 11.6) | paired-tag comparison in I5 | no worse than build 139 beyond NF | Integrator |
   | the four whole-run images (`vec`, `vec_ts`, `vec_rust`, `tm`) | the measure of "not lost" for rows 4, 7, 23 (peak and CPU); they reach this crate through the SDK only | built by the gate's images.sh | build unchanged | Integrator, gate |
   | twelve-workload findings | the engine gives build 139's findings | `bash /workspaces/ryo-poc-evidence/next/build/ports/short-check.sh <rev>` | every step PASS, findings identical | Integrator after the layer, gate |
   | Ruff, Oxlint, Clippy parity | the 7 of 413 Ruff programs that are cross-file are the parity proof here | `python3 $EVIDENCE/build/one-engine/scripts/three-scores.py gate<rev>` (benchmarks/brief.md DONE WHEN) | prints SCORES ruff 12770 of 13167, oxlint 2644 of 2687, clippy 1015 of 1015 | gate |
   | bar-table windows | the cells of the Success table | `window-nine.sh` three passes beside build 139 (benchmarks/brief.md DONE WHEN) | every cell at build 139 or better beyond its noise floor | gate |
   | the `project=` phase clock (benchmark `profile_evidence.rs:253`, Tastemaker `measure.py`) | the "project" column keeps its meaning | printed by the edge from `cross_file`'s timing and `InstrumentsRunCountersAdapter` | name and meaning unchanged | Integrator |
   | Tastemaker `benchmarks/project/live/capture.rs`, `store_matrix.py` | the capture calls the SDK; the store matrix's closed-contribution row changes meaning under decision 11.3 | run by the gate | unchanged through the SDK | gate |

8. TASTEMAKER (tm-entries.md)

   | Entry | What it holds |
   |---|---|
   | `crate-cross_file` | (section 2): the crate at crates/application/idiomatic-sh-ryo-cross_file. |
   | `nu-hex-cross_file` | (section 2): nu-hex 0.4.0 with concept 0.2.1 (`domain/population`, `domain/carry`). |
   | `internal-package-allowlist` | of cross_file's Cargo.toml (section 2), with `idiomatic-sh-ryo-measure`. |
   | `static-domain-interfaces` | (5c). |
   | `no-cell-copies` | (6a: no `subjects.0.to_vec()`), `test-only-features` (6a). |
   | `crate-layers` | (execute < cross_file). |
   | `env-beside-struct` | `CrossFileEnv` sits in `cross_file/use_case.rs` beside `CrossFileUseCaseImpl<E>`, its one type parameter; the edge names one marker type that implements it |
   | `use-case-ports` | 0.2.0 (`Arc<dyn LanguagePort>`; the scheduler held by `SpreadService`; the collaborators one `CrossFileEnv`, form B) and `no-public-options` 0.3.0 (section 4). |
   | `service-takes-instruments` | , `instruments-composed-at-edge`, `no-local-timing` (section 10b). |

## 4. Checklist

C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts.

| # | Check | How you verify it for this crate | Builder or Integrator |
|---|---|---|---|
| A1 | api.txt has exactly USE CASES, PORTS, FACTORIES, then NO LONGER PUBLIC | api.txt section headings and their live declarations | Builder |
| A2 | each use case one trait named like its directory; nothing else public but reachable types | api.txt USE CASES: the three use-case traits and the types they reach; `CrossFileSpread` sits under PORTS | Builder |
| A3 | each port declared by the crate that uses it | api.txt PORTS declares CrossFileSpread and RuleBudget at their consuming crate | Builder |
| A4 | everything an implementer needs for a port is public | `locked generation from BUILD.md step 3.3` then the locked all-target, all-feature check of the generated project package: 0 errors, 0 warnings; the item compiles in your crate | Builder |
| A5 | everything else private, with a reason under NO LONGER PUBLIC | api.txt NO LONGER PUBLIC: `CrossFilePoint` and the withdrawn lines, each with its reason; build `CrossFilePoint` `pub(crate)` | Builder |
| A6 | one factory per adapter; only edges call factories | one `new` per impl (item 4); you call none; only edges compose them | Builder |
| A7 | built public API equals api.txt line for line | B2 compares all-feature cargo public-api output to the listing and requires an empty diff | Builder |
| B1 | no `Option` public anywhere | `python3 "$C"/checks/check-plain.py "$C"` prints nothing for application/project | Builder |
| B2 | no bare primitives in public signatures or fields | `python3 "$C"/checks/check-plain.py "$C"` prints nothing for application/project | Builder |
| B3 | one definition per concept; every type in exactly one listing | `python3 "$C"/checks/check-types.py "$C"` prints nothing for application/project | Builder |
| B4 | every enum lists its variants, every struct its fields | `locked generation from BUILD.md step 3.3` then the locked all-target, all-feature check of the generated project package: 0 errors, 0 warnings; the item compiles in your crate | Builder |
| B5 | no layout word in a signature | the listing lends typed requests and keeps store representations behind handles | Builder |
| C1 | long-lived dependencies injected once, through `new` | every collaborator through `new` (item 4) | Builder |
| C2 | no use-case or port method takes or returns the worker's store | `python3 "$C"/checks/check-di.py "$C"` prints nothing for application/project | Builder |
| C3 | methods take only what they act on, plus lent dictionary and writers | `receive` takes the shard’s mutable handover, nothing else | Builder |
| C4 | injected types generic; more than three dependencies means one environment trait | `CrossFileEnv` and ProjectPopulationEnv supply the associated types for their seven- and five-argument factories | Builder |
| C5 | `dyn` only where crossed once per call or file, never on a domain trait | `Arc<dyn LanguagePort>`, `Arc<dyn SchedulerPort>` crossed once per project or job batch; no `dyn` on a domain trait | Builder |
| C6 | only edges name concrete implementations | item 9 INTEGRATOR `tm check` exits 0 (Tastemaker `factory-calls`) | Integrator |
| C7 | a fixture can implement each use case and port in a few lines; a test drives the crate through fakes | tests `cross_file_calls_the_injected_spread_once_per_call`, `spread_service_passes_the_cross_file_spread_contract`, `population_reports_visit_reads`, `file_handover_keeps_packed_rows`, `cross_file_contract` pass | Builder |
| D1 | the crate's spec matches its namespace | nu-hex 0.4.0 (application): tm-entries.md `crate-cross_file`, `nu-hex-cross_file` | Builder |
| D2 | every destination path is a concept directory plus a primitive file name | `python3 "$C"/checks/check-files.py "$C"` prints nothing for application/project | Builder |
| D3 | each concept's behaviour one trait in interface.rs, implemented in service.rs | each concept dir of item 1 has one trait in interface.rs implemented in its service.rs; no I/O | Builder |
| D4 | no file over the length rule; no catch-all names | each file within 400 lines (sheet 5t's budgets); item 9 INTEGRATOR `tm check` exits 0 | Integrator |
| D5 | imports only what the directions allow; IMPORTS equals MAY IMPORT | `python3 "$C"/checks/check-graph.py "$C"` prints nothing for application/project | Builder |
| E1 | no open row in tm-entries.md section 5.15 for the crate | tm-entries.md section 5.15 V2, V16, V32, V43, V78 FIXED | Builder |
| E2 | `crate-<name>` and its spec entry exist in tm-entries.md at the new path | tm-entries.md `crate-cross_file`, `nu-hex-cross_file`, and the allowlist with `idiomatic-sh-ryo-measure` | Builder |
| E3 | any rule hard-coding an old path has its new version | tm-entries.md lists the project-to-cross_file renames | Builder |
| E4 | every new rule the crate relies on is drafted | the rules of item 8 are drafted in tm-entries.md 5c, 6a, 10b | Builder |
| F1 | every live gain names an item on the listing that keeps it | each row of item 7 names the listing item that keeps it | Builder |
| F2 | hot data stays in the store: readers borrow, cursors Copy, no owned cell lists | packed blocks only; the item 9 git grep prints nothing; tests `cross_file_allocates_nothing_per_cell`, `cross_file_crossings_equal_the_cells_read` pass | Integrator |
| F3 | allocation and crossing tests listed where the crate touches hot data | tests.tsv rows tests/allocations.rs (3) and tests/crossings.rs (1) exist and pass | Integrator |
| F4 | the work order names the gate cells, the bar-cell rule, G1 +0.2%, and every expected improvement | the Success table: the cells, the bar-cell rule, G1 +0.2%, "none of its own" with K assigned to cache and lint | Builder |
| G1 | every benchmark that reaches the crate still builds and measures the same thing | the images and the Tastemaker check reach it through the SDK; `benches/performance.rs` builds (`--all-targets`) | Builder |
| G2 | stderr keys and tracing events the gate reads are still produced | `project=` keeps its name and meaning (the edge's timing of `cross_file` plus the jobs' CPU at `cross_file.spread.job`) | Integrator |
| H1 | "Owns" is one thing, without "and" | api.txt:7: one thing | Builder |
| H2 | each perf lever could be changed inside this crate alone | levers L10, L11 behind `CrossFileSpread`; L33, L13 the store's; L35 inside | Builder |
| H3 | project tests build on the listed imports | Run the Tastemaker check below. Expect zero project findings. B1 and I2 exercise local mocks and the five `_cases!` calls of spec 5.5. | Builder |
| H4 | every exported item has a consumer | Run the same Tastemaker check below. Expect zero project findings. B2 checks the built surface against api.txt. | Builder |
| I1 | no open choice; every DONE WHEN line starts with a command | `python3 "$C"/checks/check-workorders.py "$C"` prints nothing for application/project | Builder |
| I2 | moves.tsv covers every file of the concept, paths and ranges real | `python3 "$C"/checks/coverage.py "$C"` prints nothing for application/project | Builder |
| I3 | tests.tsv carries every old test or says why; contract tests for each port | tests.tsv accounts for all 100 cases, including new registration and behavior cases; direct tests of project implementations (item 5) | Builder |
| I4 | every DONE WHEN command runs as written, its result stated | run each item 9 line as written; each prints its stated result | Builder |
| I5 | the contracts still compile together | `locked generation from BUILD.md step 3.3` then the locked all-target, all-feature check of the generated project package: 0 errors, 0 warnings; the item compiles in your crate | Builder |
| J1 | every quoted signature matches the code at its revision | `python3 "$C"/checks/check-quotes.py "$C"` prints nothing for application/project | Builder |
| J2 | the ledger has no trait without a fate | `python3 "$C"/checks/check-ledger.py "$C"` prints nothing for application/project | Builder |
| J3 | the spec matches the listing | spec.md section 5 shows PORTS `CrossFileSpread`, the seven-argument `new` and the imports as api.txt does | Builder |
| K1 | the crate's nodes and edges in dataflow.dot match its listing | dataflow.dot: the nodes, `implements`/`calls` edges, and `builds` edges for each `new` including `SpreadService::new` | Builder |
| K2 | checks/dataflow.py passes | `python3 "$C"/checks/dataflow.py "$C"` prints nothing for application/project | Builder |
| K3 | the composition probe type-checks | `cargo check -p idiomatic-sh-ryo-probe` in the stub workspace, `-D warnings`: 0 errors 0 warnings | Integrator |
| K4 | probes use the real caller inputs and test the moved behavior | locked all-targets, all-features project stub check with warnings denied; exercise each corresponding tests.tsv case at build | Builder |
| L1 | no language concept outside languages/ | `python3 "$C"/checks/leaks.py "$C"` prints nothing for application/project | Builder |
| L2 | no linter or benchmark rule concept | `python3 "$C"/checks/leaks.py "$C"` prints nothing for application/project | Builder |
| L3 | every relation, kind and word is declared by a language | `python3 "$C"/checks/leaks.py "$C"` prints nothing for application/project | Builder |
| L4 | benchmark packs live only under tools/ and languages/*/benchmarks/ | `python3 "$C"/checks/leaks.py "$C"` prints nothing for application/project | Builder |
| M1 | a new family of semantic relations needs no contract change | project relations come from the language contract and the catalog (`Description::needs_notes`) | Builder |
| M2 | nothing assumes a relation is filled by the parser | a project relation may come from any language source (`ProjectInputs`); nothing assumes a parser | Builder |
| M3 | repository-wide answers can reach the rules | this crate is the repository-wide phase: `cross_file` over every request | Builder |
| M4 | a whole-program phase before the per-file one could be added | `project_population` runs before the first file | Builder |
| M5 | nothing semantic is folded or dropped | unread files are reported per request (`RequestUnread`); partial reads travel (`CrossFilePartial`) | Builder |
| N1 | wall time P1 | I8 captures the source profile; I9 verifies the exact kind, unit, components and raw receipts | Integrator |
| N2 | CPU time P2 | I8 captures the source profile; I9 verifies the exact kind, unit, components and raw receipts | Integrator |
| N3 | phase clocks P3 under build 139's names | OWNS P3 `project`: printed under build 139's name from `InstrumentsRunCountersAdapter` at `cross_file.spread.job` plus the edge's timing; check `CHECK_SESSION` of a `*_metered` image | Integrator |
| N4 | start-up P4 | n/a: no start-up (P4 `n`) | - |
| N5 | warm and one edit P5 | n/a: no warm or edit figure of its own (P5 `n`) | - |
| N6 | CPU samples P6 | I9 requires P6-samples > 0 for this library on the exercising closed-rule workload. | Integrator |
| N7 | off-CPU P7 at every point | I8 captures the source profile; I9 verifies the exact kind, unit, components and raw receipts | Integrator |
| N8 | call time P8 at every point | I8 captures the source profile; I9 verifies the exact kind, unit, components and raw receipts | Integrator |
| N9 | latency distribution P9 | I8 captures the source profile; I9 verifies the exact kind, unit, components and raw receipts | Integrator |
| N10 | thread utilisation P11 | n/a: the scheduler runs the workers (P11 `n`) | - |
| N11 | start-up by crate P12 | n/a: no start-up work (P12 `n`) | - |
| N12 | instructions P13; +0.2% G1; `PRICE_BY_CRATE=1` in the brief | item 9 INTEGRATOR: the `PRICE_BY_CRATE=1` loop prints `CRATE ryo_cross_file` within +0.2% at >=1% reference share, no BREACH | Integrator |
| N13 | inclusive instructions and calls P14 | I8 captures the source profile; I9 verifies the exact kind, unit, components and raw receipts | Integrator |
| N14 | simulated cache misses P15 | I8 captures the source profile; I9 verifies the exact kind, unit, components and raw receipts | Integrator |
| N15 | branch mispredictions P16 | I8 captures the source profile; I9 verifies the exact kind, unit, components and raw receipts | Integrator |
| N16 | hardware counters P17 (or `unsupported`) | I8 captures the source profile; I9 verifies the exact kind, unit, components and raw receipts | Integrator |
| N17 | peak RSS P18 | I8 captures the source profile; I9 verifies the exact kind, unit, components and raw receipts | Integrator |
| N18 | peak heap P19; G2 | I8 captures the source profile; I9 verifies the exact kind, unit, components and raw receipts | Integrator |
| N19 | heap at peak by crate P20 | I8 captures the source profile; I9 verifies the exact kind, unit, components and raw receipts | Integrator |
| N20 | allocator calls P21; G3 +0.5% | I6 and I9 require positive gate totals within +0.5%, P21-alloc-calls and allocs at each point. | Integrator |
| N21 | allocated bytes P22 | I8 captures the source profile; I9 verifies the exact kind, unit, components and raw receipts | Integrator |
| N22 | allocations independent of N P23: an allocation test | tests.tsv `cross_file_allocates_nothing_per_cell`, `project_tables_allocate_nothing_per_cell`: equal at 1,000 and 4,000 on identical files; separate stress case at 100,000 | Integrator |
| N23 | cell crossings P24: a crossing test | tests.tsv `cross_file_crossings_equal_the_cells_read`: `owned_cell == 0` | Integrator |
| N24 | retained bytes P25 as a DONE WHEN line | n/a: keeps no answers past the run (P25 `n`) | - |
| N25 | page faults P26 | I8 captures the source profile; I9 verifies the exact kind, unit, components and raw receipts | Integrator |
| N26 | context switches P27 | I8 captures the source profile; I9 verifies the exact kind, unit, components and raw receipts | Integrator |
| N27 | CPU migrations P28 | I8 captures the source profile; I9 verifies the exact kind, unit, components and raw receipts | Integrator |
| N28 | system calls by crate P29 | I8 captures the source profile; I9 verifies the exact kind, unit, components and raw receipts | Integrator |
| N29 | file bytes by crate P30 | I8 captures the source profile; I9 verifies the exact kind, unit, components and raw receipts | Integrator |
| N30 | kept-store size P31 | n/a: keeps no records (P31 `n`) | - |
| N31 | session counters P32 keep build 139's names | `project=` (G2 above); `visit_projects` counted by execute's scan per `ProjectTables::file_tables` read | Integrator |
| N32 | node counters P33 | n/a: counts no node runs (P33 `n`) | - |
| N33 | rows in and out P34 at row-making points | I8 captures the source profile; I9 verifies the exact kind, unit, components and raw receipts | Integrator |
| N34 | outcomes P35 counted at a point | I9 checks P35 outcomes, including budget fits, exceeds and read_error plus memo and repeat results. | Integrator |
| N35 | growth P36: N and 4N | `python3 "$C"/checks/profiling.py static application/project` prints nothing | Builder |
| N36 | micro-bench P37 over every public method | I7 runs every registered method through production new with Off and fixture inputs at N and 4N. | Builder |
| N37 | per-rule compile and case times P38 | n/a: compiles no rules | - |
| N38 | binary size by crate P39 | I8 and I9 require build-only P39-binary-bytes for every linked image with raw symbol sizes. | Integrator |
| N39 | compile time by crate P40 | I8 and I9 require build-only P40-compile-s for the actual compiled unit and its Cargo receipt. | Integrator |
| N40 | tool: clock rows per point | I8 captures the source profile; I9 verifies the exact kind, unit, components and raw receipts | Integrator |
| N41 | tool: allocations rows per point | I8 captures the source profile; I9 verifies the exact kind, unit, components and raw receipts | Integrator |
| N42 | tool: counts; tests.tsv has `<crate>_enters_every_point` | `python3 "$C"/checks/profiling.py static application/project` prints nothing | Builder |
| N43 | tool: trace span per point | I8 captures the source profile; I9 verifies the exact kind, unit, components and raw receipts | Integrator |
| N44 | tool: instructions at the points | I8 captures the source profile; I9 verifies the exact kind, unit, components and raw receipts | Integrator |
| N45 | tool: samples markers | I8 captures the source profile; I9 verifies the exact kind, unit, components and raw receipts | Integrator |
| N46 | tool: heap row per point | I8 captures the source profile; I9 verifies the exact kind, unit, components and raw receipts | Integrator |
| N47 | tool: hardware row per point | I8 captures the source profile; I9 verifies the exact kind, unit, components and raw receipts | Integrator |
| N48 | run counters read only through the adapter; 0 under `InstrumentsOff` | the item 9 BUILDER grep for `thread_cpu(`, `cpu_time`, `Instant::now` prints nothing; clock keys print 0 under `InstrumentsOff` | Builder |
| N49 | every crossed constructor takes `I: Instruments`, generic | `python3 "$C"/checks/profiling.py static application/project` prints nothing | Builder |
| N50 | typed points: `<Crate>Point` and its `From` | `python3 "$C"/checks/profiling.py static application/project` prints nothing | Builder |
| N51 | no point inside a per-cell/row/element/token loop | `python3 "$C"/checks/profiling.py static application/project` prints nothing | Builder |
| N52 | every part worth swapping injected through `new` | SWAPPABLE PARTS `CrossFileSpread` = spec.md section 9's `Spread`, and `RuleBudget`, both injected through `CrossFileEnv` | Builder |
| N53 | only edges pick the tools; no clock, counter or span in the crate | `python3 "$C"/checks/profiling.py static application/project` prints nothing | Builder |
| N54 | zero cost off: G1, G4, G5 | item 9 INTEGRATOR: the `PRICE_BY_CRATE=1` loop prints `CRATE ryo_cross_file` within +0.2% at >=1% reference share, no BREACH | Integrator |
| N55 | each per-step point has its landing-gate line | `python3 "$C"/checks/profiling.py static application/project` prints nothing | Builder |
| N56 | the PROFILE block with its labels and DONE WHEN | B9 and I7-I9 require exact benchmark, profile and point results. | Builder |
| N57 | IMPORTS and MAY IMPORT name `measure` | `python3 "$C"/checks/profiling.py static application/project` prints nothing | Builder |
| N58 | no withdrawn profiling design on the listing | `python3 "$C"/checks/profiling.py static application/project` prints nothing | Builder |
| N59 | the crate appears in every per-crate measure | I9 joins four separate source profiles and checks original point artifacts, components and positive samples. | Integrator |

## 5. Done when

9. DONE WHEN:

Run the blocks from the builder or integration checkout root in Bash. Bind these paths in each shell.
For I5 take the judged gate and self-floor tags from gate-outcome.md section 8.1. I6 uses the completed paired
files-mode pricing tag from gate-nocopy.md section 8.1.

```bash
set -eu -o pipefail
P=/workspaces/ryo-poc-evidence/next/build/ports
C="$P/stage2/contracts"
S="$P/../one-engine/scripts"
G="$P/../tm-int/scripts"
T=crates/ryo/crates/application/idiomatic-sh-ryo-cross_file/Cargo.toml
PKG=idiomatic-sh-ryo-cross_file
SRC=${T%/Cargo.toml}/src
```

For H3 and H4, run the versioned Tastemaker rules against the generated contracts before the build and the
assembled workspace at integration. Each command exits zero when all packages pass. The package summary must include
`idiomatic-sh-ryo-cross_file=0`.

```bash
python3 "$C/checks/checklist-workspace.py"
# Exit 0; the project package has zero findings in the generated contracts.
python3 "$C/checks/checklist-workspace.py" --sources crates/ryo
# Exit 0; the project package has zero findings in the assembled workspace.
```

### Builder checks (in your worktree, against the stubs; these finish the bead)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| B1 | the crate compiles with every warning as an error | see B1 below | exits 0 with no warning |
| B2 | the public interface equals api.txt | see B2 below | prints nothing (rustdoc JSON of the crate may stand in for the text) |
| B3 | the crate's tests pass | see B3 below | every test that reaches no generated stub body passes, none ignored; each test that fails panics at a stub's `todo!()` (a path under the stub workspace), and build-notes.md lists it by name as STUB-GAP |
| B4 | every tests.tsv test exists in the crate | see B4 below | prints nothing |
| B5 | clippy passes with warnings as errors | see B5 below | exits 0 |
| B6 | no withdrawn name, disk read or second spreading is left | see B6 below | prints nothing |
| B7 | no `Option` in the use-case code | see B7 below | prints nothing |
| B8 | the crate reads no clock and names no real tool | see B8 below | prints nothing |
| B9 | the profiling contract holds in the sources | see B9 below | prints nothing |
| B10 | the five `_cases!` calls of spec 5.5 pass | see B10 below | passes; every check of the operators, execute and table checks crates runs for the named type |

```bash
# B1: the crate compiles with every warning as an error.
RUSTFLAGS=-Dwarnings cargo check --manifest-path "$T" -p "$PKG" --all-targets --all-features --offline
# Exit 0, zero warnings.

# B2: the public interface equals api.txt.
cargo public-api --manifest-path "$T" -p "$PKG" --all-features -sss > /tmp/ryo_cross_file.api && python3 $C/checks/listing-diff.py ryo_cross_file /tmp/ryo_cross_file.api
# Exit 0 and empty listing diff.

# B3: the crate's tests pass.
cargo test --manifest-path "$T" -p "$PKG" --all-features --no-fail-fast
# All implemented cases pass; record each generated-stub panic with its test name and stack.

# B4: every tests.tsv test exists in the crate.
python3 "$C/application/project/check-tests.py" "$PWD"
# Exit 0 and no missing, unregistered or duplicate case.

# B5: clippy passes with warnings as errors.
cargo clippy --manifest-path "$T" -p "$PKG" --all-targets --all-features -- -D warnings
# Exit 0, zero warnings.

# B6: no withdrawn name, disk read or second spreading is left.
if git grep -n -E 'std::fs|rayon|restore_frontier|SharedWords' -- "$SRC"; then exit 1; else test "$?" -eq 1; fi
# Exit 0 and no matches.

# B7: no `Option` in the use-case code.
if git grep -n -E 'Option<' -- "$SRC/inbound"; then exit 1; else test "$?" -eq 1; fi
# Exit 0 and no matches.

# B8: the crate reads no clock and names no real tool.
if git grep -n -E 'thread_cpu\(|cpu_time|Instant::now|ryo_profile' -- "$SRC"; then exit 1; else test "$?" -eq 1; fi
# Exit 0 and no matches.

# B9: the profiling contract holds in the sources.
python3 "$C/checks/profiling.py" static application/project
# Exit 0, no diagnostics.
# B10: the five `_cases!` calls of spec 5.5 pass.
cargo test --manifest-path "$T" -p "$PKG" --all-features --lib -- \
  plan_inputs_cases resources_cases project_tables_cases cross_file_sink_cases carry_numbers_cases
# Exit 0; each check of the operators, execute and table checks crates passes for the named type.
```

### Integrator checks (bead .26, when the crate joins the integration branch; not yours)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| I1 | the crate depends only on its listed crates | see I1 below | lists the crate itself, exactly the 12 Ryo crates of item 1 (measure among them) and rustc-hash |
| I2 | the crate's tests pass | see I2 below | passes, no test ignored, the 8 compile_fail doctests included |
| I3 | the allocation and crossing tests pass, alone in their process | see I3 below | passes |
| I4 | Tastemaker passes on the crate | see I4 below | exits 0 with the tree-built tm |
| I5 | warm rerun and one edit no worse than build 139 | see I5 below | prints Django warm rerun and one edit CPU no worse than build 139 in the same window beyond their noise floor (gate-outcome.md:309-310; build 139's earlier 68.8 ms and 2,469 ms, checks/stub-workspace.py) |
| I6 | instructions in the crate within +0.2% of build 139 (G1) | see I6 below | prints a `CRATE ryo_cross_file` line within +0.2% when its reference share is at least 1% and no BREACH line (gate-nocopy.md G1; run from the worktree) |
| I7 | the bench runs and prints its growth measures | see I7 below | exits 0 and prints the three growth measures for each bench |
| I8 | the crate's profile is written | see I8 below | exits 0 and writes separate build and crate benchmark receipts |
| I9 | the crate is in every per-crate measure | see I9 below | prints nothing |

```bash
# I1: the crate depends only on its listed crates.
cargo tree --manifest-path "$T" -p "$PKG" -e normal --depth 1 --prefix none | sort -u
# Exit 0; exactly the twelve normal Ryo imports, rustc-hash and the package itself.

# I2: the crate's tests pass.
cargo test --manifest-path "$T" -p "$PKG" --all-features
# Exit 0; all registered tests pass, including eight compile-fail doctests, none ignored.

# I3: the allocation and crossing tests pass, alone in their process.
cargo test --manifest-path "$T" -p "$PKG" --all-features --test allocations --test crossings -- --test-threads=1
# Exit 0; equal allocation counts at 1000 and 4000, zero owned_cell, and expected pack/renumber counts.

# I4: Tastemaker passes on the crate.
(cd crates/ryo && tm check crates/application/idiomatic-sh-ryo-cross_file)
# Exit 0, zero findings on this crate with the tree-built tm.

# I5: warm rerun and one edit no worse than build 139.
python3 -IB "$G/gate-compare.py" "${GATE_TAG:?paired gate tag}" "${FLOOR_TAG:?paired self-floor tag}"
# Exit 0, three valid passes per arm and Django warm/edit medians within their matched self floors.

# I6: use both arms of the completed files-mode G1 traces (gate-nocopy section 8.1).
for p in fastapi dagster hono ripgrep root; do
  PRICE_BY_CRATE=1 MECH_PROJECT="$p" python3 "$S/price-root-split.py" "${PRICE_COMPARE_TAG:?paired price-line trace tag}"
  # Exit 0. Total Ir <= +0.2%; same individual bar for non-std crates with >=1% reference workload share.
  python3 "$S/price-malloc-calls.py" "$PRICE_COMPARE_TAG" "$p"
  # Exit 0. Positive allocator totals on both arms, candidate <= +0.5%.
done

# I7: run on both manifests with the same inputs and worker counts.
for manifest in "${REFERENCE_MANIFEST:?manifest implementing the pinned benchmark operations}" "$T"; do
  cargo bench --manifest-path "$manifest" -p "$PKG" --bench performance -- --sample-count 3
# Exit 0. All five operations print ns-per-element, ns-per-element-4n and growth-percent at matched workers.
done
# Compare N and 4N separately with performance/cross_file locks for the same operation.

# I8: collect build evidence first. Run I8 and I9 in the same Bash shell with the built collector on PATH.
test -r "$T"
CAP=$(mktemp -d)
BUILD_PROFILE="$CAP/build"
CRATE_BENCH="$CAP/bench"
benchmark-collector build-profile --out "$BUILD_PROFILE"
# Exit 0. P39-binary-bytes for every linked image and P40-compile-s for the actual Cargo unit, build profile only.
benchmark-collector profile crate:ryo_cross_file --by-crate --observers all --out "$CRATE_BENCH"
# Exit 0. Crate bench by-crate.json, benchmark names, both sizes, units and original observer artifacts.

# I9: verify each workload separately, including closed rules in the root SDK replay.
for pair in vec:fastapi vec:dagster vec_ts:hono vec_rust:ripgrep tm:root; do
  img=${pair%:*}
  job=${pair#*:}
  WORKLOAD="$CAP/$job"
  ZERO_FILE="$CAP/$job-zero"
  benchmark-collector profile "image:$img" "$job" --by-crate --observers all --out "$WORKLOAD"
  # Exit 0. Preserve by-crate.json and raw receipts including P6 samples and P21 allocator calls.
  benchmark-collector profile "image:$img" zero-file --by-crate --observers all --out "$ZERO_FILE"
  # Exit 0. The matching startup capture is independent of the exercising run.
  jq -e --arg t "image:$img" '.target==$t and (.kinds["P6-samples"].ryo_cross_file |
    .unit=="samples" and (.value | type=="number" and .>0))' "$WORKLOAD/by-crate.json" >/dev/null
  # Exit 0 only for positive attributed samples on this workload.
  jq -e '.kinds["P21-alloc-calls"].ryo_cross_file | .unit=="calls" and
    (.value | type=="number" and .>0)' "$WORKLOAD/by-crate.json" >/dev/null
  # Exit 0. Positive allocator calls on this exercising workload.
  python3 "$C/benchmarks/verify.py" matrix-set "$BUILD_PROFILE" "$CRATE_BENCH" "$WORKLOAD" "$ZERO_FILE" ryo_cross_file
  # Exit 0, empty output. Match the original artifacts by kind, image, library, unit and all required components.
done
benchmark-collector profile image:vec_metered dagster --by-crate --observers native --out "$CAP/metered"
# Exit 0. Preserve meter.txt and the finalized trace from the metered process.
python3 "$C/benchmarks/verify.py" meter "$CAP/metered"
# Exit 0. Exactly one complete row per entered project point and combined tool, with matching trace pairs.
cargo test --manifest-path "$T" -p "$PKG" --all-features --test points -- --test-threads=1
# Exit 0. Balanced points on reused layout visits, closed miss and shard finalization; one outcome per budget check.
```

The project point test drives layout, closed-miss, shard-end and budget inputs with the local recording kit.
Drive every point and every outcome (fits, exceeds, read_error, both memo branches and repeat).
Compare the captured metered workload with Off for equal answers and zero Off METER rows. Require one aggregate per
expected (point, ryo_cross_file, tool) for clock, counts, hardware, trace and run_counters. Check positive calls,
balanced leaves, rows in/out, exact outcome counts, ordered latency quantiles and paired trace events on each TID.
Verify nonzero supported cycles and raw counters against IPC. Preserve a real refusal and repeat on a supported host.
In separate single-worker allocations and heap children require calls, allocs, alloc_bytes, live_bytes, live_blocks,
peak_bytes and peak_growth_bytes. Under controlled Callgrind and perf require positive region Ir and samples and
the matching raw artifacts and enable/disable transitions. Compare project CPU on the separate CHECK_SESSION clocks
record with the matched reference. Verify live counters on the same workload, including the successful empty visit.

## 6. If the work order is wrong

1. Stop on that item only.
2. Write the exact fix (file, line, replacement text) in `build-notes.md` beside this brief.
3. Carry on with the rest. The PM folds the fix into the contracts; never edit them yourself.

## 7. Do not

10. DO NOT:

| Rule |
|---|
| add a public item or change a line of api.txt |
| read the disk or build an `Environment` |
| keep or restore a carried row through the cache |
| spread jobs with rayon (only through the injected `CrossFileSpread`) |
| copy a carried cell outside the store (pack and renumber only, M3, M4) |
| drop `Reuse` (M17: carried) |
| decide what a file carries (execute's) or compute the cut (plan's) |
| remove a contract |
| put a crate-private concept's code in another concept's file (sheet 5t holds each file's sources and its line budget) |
| hand the adapter to a crate-private service |
| time, count or trace anything outside the injected adapter, import ryo_profile, or build an adapter or a tool here |
| put a point inside a per-cell, per-row, per-element or per-token loop |
| take the budget as request data (F6: it is `CrossFileEnv::Budget`), or add a Cargo feature, an environment read or a mode argument |
| use `Option` in a public signature, a bare primitive, or any lint waiver (`#[allow]`, `#[expect]`, an allow list) |
| read a clock, an environment variable or a cargo feature to change behaviour |
| touch another crate, the workspace manifest or lock, `main`, CI, or the contracts |
