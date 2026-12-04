# Build edges/sdk

BEAD: ryo-fmx3.1.13.23.5.23            WORKTREE: /workspaces/ryo-build/sdk
BRANCH: claude/ryo-tree-sdk            PR BASE: claude/ryo-tree-lint
CRATE: crates/ryo/crates/edges/idiomatic-sh-ryo-sdk  (library ryo)

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.5.23 | this build (the BEAD line above) | open |
| ryo-fmx3.1.13.23.4.171.25 | the spec this build follows (spec.md section 0) | open |
| none yet | any follow-up found while building (one per item in build-notes.md) | none |

## 1. Inputs

The SDK is the edge a user of Ryo calls: `Linter::new`, `Linter::instrumented`, `Linter::lint`, `query::run` and
`query::validate`, plain entry functions, no traits (decision 20.9). It owns the composition: `Linter::new` builds
lint's use case, every port and adapter once (the one file that names a factory) and holds it as `Box<dyn
ryo_lint::LintUseCase>`; `query::run` and `query::validate` compose per call. Every request, report and error type is
re-exported from its one definition below (`RunError` is lint's); the SDK defines only `Linter`, `WorkerPool`,
`Workers`, the trait `cache::KeptRun` and the `cache` and `report` factories. Its callers are the lint images, the
linter benchmarks (through tools/benchmark), the benchmark's Tastemaker replay image, and later Tastemaker. It is handed
`Languages`, a `WorkerPool`, a store (`cache::off()`, `cache::memory()` or `cache::at(path)`: always one, one path,
owner D4), and in `instrumented` the caller's `Instruments` adapter and session-report adapter (owner D6).
`query describe`, `operator` and `relation` are not built (owner: "crate? delete both.").

Paths used below:

| Name | Path |
|---|---|
| C | /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts |
| $EVIDENCE | /workspaces/ryo-poc-evidence/next |

| File | What it gives you |
|---|---|
| spec.md | what the crate is: contract, requirements, behaviour, decisions |
| api.txt | the exact public interface: 143 public lines: 140 USE CASES (118 re-exports, 22 the SDK's own), 3 PORTS (`cache::KeptRun`), 0 FACTORIES |
| moves.tsv | every file or range to move, from where, and how it changes (120 rows) |
| tests.tsv | every test that must pass (121 rows) |
| sheet.md | the evidence: 5a the two calls, 5b the store, `WorkerPool` and `Workers`, 5c re-exports, 5d `RunError`, 5t Files, 5r the composition field by field, 7 perf, 8 benchmarks, 10 decisions, the reconcile and profiling sections |
| ../../BUILD.md | the shared rules, the stubs (section 3 step 3), the lint settings, the PR stack |

- Read: `api.txt` (143 public lines above NO LONGER PUBLIC), `sheet.md` sections 5a (the two calls), 5b (the store,
  `WorkerPool`, `Workers`), 5c (re-exports), 5d (`RunError`), 5t (Files), 5r (the composition, field by field), 7
  (perf),
  8 (benchmarks), 10 (decisions 10 to 17), the reconcile and profiling sections, and the flags paragraph at the top;
  `BUILD.md` section 3 step 3. `edges/sdk/fit.rs` (`compose`, `instrumented`, `rows`, `SdkRefusal`, `Measured`, the
  three stores) is the reference spelling of the composition, compiled against the stubs; `checks/dataflow_paths.py`
  `compose_ports` writes the same wiring for the composition probe.
- Your dependencies are the generated stubs (BUILD.md section 3 step 3): `git -C
  /workspaces/idiomatic-public-benchmark show "2a207464c:crates/ryo/Cargo.lock" > <scratch>/Cargo.lock`, then
  `STUB_LOCK=<scratch>/Cargo.lock python3 C/checks/stub-workspace.py C <out>`. The crate is its own workspace root, each
  Ryo dependency an absolute path into `<out>`, build 139's lock beside it, offline. Test adapters use the owners’
  fixtures features.
- Ryo crates imported (18): lint, validate, programs, ryoql, plan, operators, relations, table, tree, screen, execute,
  project (package `idiomatic-sh-ryo-cross_file`), language, store, cache, corpus, scheduler, measure.
- Outside crates: rayon for the private default pool (the SDK defines no error and no hash). Dev: tempfile, divan,
idiomatic-sh-ryo-toml.

Decisions in force (DECISIONS.md): 20.1 re-export the lower crates' types, the mapping goes; 20.2 drop
`From<Arc<rayon::ThreadPool>>`, add `WorkerPool::over(Arc<dyn SchedulerPort>, WorkerCount)`; 20.4 `reads` and `skipped`
become `ryo_language::Languages` methods; 20.6 the eight table names stay in ryo_table; 20.7 an edge may re-export the
types an inbound request or report names; 20.8 the five `ryo::languages` names re-exported from `ryo::linter`, no
`languages.rs`; 20.9 the SDK's use cases are plain entry functions; sheet decisions 3 (the corpus factories) and 5
(constructors live with their types) settled; sheet decisions 10 to 17 (spec.md section 10): owner D6 (the session
report), owner D4 (the three stores, one path), per-request store refusals, `KeptRun::skipped`, one
composition generic over kit and budget, every validate refusal worded `Rule`, a native cache directory. Requires
from inbound/lint: `RefusalPort`, `Refusal`, `LintPorts.refusal`, `KeptRunPort`, `SessionReportPort`, `RunError`,
`budget::factory::resident_memory` and their factories.

## 2. Success criteria

| Criterion | Measure | Pass | Checked by | When |
|---|---|---|---|---|
| Compiles clean | `cargo check --all-targets --all-features` with `-Dwarnings` | exit 0, 0 warnings | Builder (stubs), Integrator | bead .23; bead .26 |
| Public interface equals api.txt | B2 declaration diff and public rustdoc paths against the frozen contract | prints nothing (143 public lines: 118 re-exports, 22 the SDK's own, 3 PORTS; 0 FACTORIES) | Builder | bead .23 |
| Every tests.tsv test passes | `cargo test -p idiomatic-sh-ryo-sdk` | 103 tests by name, 0 failed, 0 ignored | Builder (stub-free), Integrator | bead .23; bead .26 |
| Checklist A-N | section 4 | every line PASS or `n/a` with its reason | Builder and Integrator | bead .23; bead .26 |
| Findings identical to build 139 | `landing-gate.sh` (12 workloads, three scores, identity receipts through the SDK replay) | prints `landing-gate: PASS` | Integrator | bead .26 |
| G1 instructions, this crate | `PRICE_BY_CRATE=1 price-root-split.py`, CRATE ryo | judged inside the TOTAL line (REQ-NOCOPY-01: a crate under 1% of build 139's total is judged only inside the total; the SDK is composition only) | Integrator | bead .26 |
| G1 program total | TOTAL line of the same run | +0.2% or less (gate-nocopy.md:13) | Integrator | bead .26 |
| G3 allocator calls | `price-malloc-calls.py` | no workload more than build 139 +0.5% (gate-nocopy.md:15) | Integrator | bead .26 |
| G4 test-only code | `nm --defined-only` over tm, vec, vec_ts, vec_rust | 0 `Crossings`, `CountingStore`, `dhat` symbols (gate-nocopy.md:16) | Integrator | bead .26 |
| G5 real tools | `nm` over the same and the release `ryo` | 0 `ryo_profile`, `idiomatic_sh_ryo_profile`, `profile_tools`, `InstrumentsOnAdapter`, `InstrumentsClockAdapter`, `InstrumentsRunCountersAdapter`, `RecordingInstruments` symbols: `Linter::new` composes `InstrumentsOff` (gate-nocopy.md:17) | Integrator | bead .26 |
| Bar cells: start-up (owned, P4) | `startup_wall`, `startup_cpu` on the eight benches | <= b139 x (1 + NF) each; values below (gate-outcome.md section 8.5) | Integrator (gate .27) | bead .27 |
| Bar cells: warm and one edit (owned, P5) | `warm_*`, `edit_*` on the eight benches | <= b139 x (1 + NF) each; values below | Integrator (gate .27) | bead .27 |
| Bar cells: CPU, ten-worker wall, peak, store | every other cell of the bar table | <= b139 x (1 + NF) (store: + byte gap); each cell's value and floor in gate-outcome.md sections 8.4 and 8.5 (the full list is in benchmarks/brief.md) | Integrator (gate .27) | bead .27 |
| Tastemaker replay cells | the replay image's `tm --tm-batch` (Tastemaker's captured calls as this SDK's `Linter::lint` calls) CPU and wall at one worker, ten-worker wall, heap at one and ten, empty-manifest start-up | held to the floor; floors measured against build 139's replay image before the gate (gate-outcome.md section 8.3) | Integrator (gate .27) | bead .27 |
| Per-step seams | none (no per-step point) | n/a | n/a | n/a |
| Expected improvement: keys only when the cache keeps (perf row 10, with lint and cache) | +600 M instructions on Root go | shows only on the Tastemaker check after Tastemaker moves to this Ryo; at this landing OWED, not credited (gate-outcome.md section 8.7, the small kept store row) | none in this build | later |
| Not its own | double admission (lint, programs: M48, upgrades.md §3 from the start); K (cache, lint) | the SDK carries no admit, hash or store | n/a | n/a |

Start-up, warm and one-edit cells (build 139 median of the nf139 copy and NF, each the row `<bench>/<cell>` of
gate-outcome.md section 8.5); pass: median(new) <= median(b139) x (1 + NF), build 139 re-measured in the same window,
medians of three passes:

| bench | startup_wall | startup_cpu | warm_wall | warm_cpu | edit_wall | edit_cpu |
|---|---|---|---|---|---|---|
| django | 300.0 ms, NF 2.69% | 298.3 ms, NF 2.71% | 86.3 ms, NF 6.67% | 86.0 ms, NF 7.20% | 2,317.8 ms, NF 6.05% | 2,283.8 ms, NF 5.01% |
| pandas | 303.1 ms, NF 3.07% | 301.3 ms, NF 2.90% | 78.0 ms, NF 28.35% | 77.8 ms, NF 28.32% | 2,521.5 ms, NF 9.25% | 2,486.4 ms, NF 4.35% |
| fastapi | 312.4 ms, NF 6.51% | 312.1 ms, NF 6.50% | 35.3 ms, NF 21.43% | 35.1 ms, NF 21.34% | 832.2 ms, NF 1.77% | 801.6 ms, NF 1.35% |
| dagster | 298.5 ms, NF 2.21% | 298.2 ms, NF 2.21% | 224.3 ms, NF 8.98% | 224.1 ms, NF 8.98% | 5,422.7 ms, NF 5.16% | 5,386.5 ms, NF 3.79% |
| hono | 27.3 ms, NF 3.20% | 27.2 ms, NF 3.11% | 6.7 ms, NF 12.61% | 6.5 ms, NF 12.77% | 54.4 ms, NF 25.57% | 46.1 ms, NF 5.35% |
| vite | 27.5 ms, NF 1.43% | 27.3 ms, NF 1.40% | 13.6 ms, NF 5.67% | 13.4 ms, NF 5.62% | 70.9 ms, NF 8.94% | 60.9 ms, NF 1.47% |
| ripgrep | 21.8 ms, NF 1.65% | 21.6 ms, NF 1.68% | 4.6 ms, NF 10.20% | 4.4 ms, NF 10.63% | 54.6 ms, NF 25.49% | 40.5 ms, NF 2.77% |
| clap | 21.7 ms, NF 1.26% | 21.5 ms, NF 1.11% | 5.6 ms, NF 4.33% | 5.5 ms, NF 4.18% | 55.4 ms, NF 13.63% | 46.4 ms, NF 2.61% |

Expected outcomes on these cells come from K (lint and cache), not the SDK: fastapi warm 23 ms, pandas warm 51 ms,
Python one edit and store (gate-outcome.md section 8.7). The Tastemaker product's own `tm check` cells are not run in
this build (Tastemaker stays pinned to build 139's Ryo).

## 3. Steps

1. CREATE THE CRATE

   Cargo.toml (package `idiomatic-sh-ryo-sdk`, library `ryo`):
   - `[dependencies]`:
`idiomatic-sh-ryo-{lint,validate,programs,ryoql,plan,operators,relations,table,tree,screen,execute,cross_file,language,store,cache,corpus,scheduler,measure}`
     and rayon for the private pool builder. No thiserror (`RunError` is lint's), globset, blake3, rustc-hash, tracing,
     executor,
     core, execution, matching, values, query_language.
   - `[features]`: none (no `bench-hooks`, F1; no `fixtures`, F16).
   - `[dev-dependencies]`: tempfile, divan,
     `idiomatic-sh-ryo-toml` (the carried integration tests' language), `idiomatic-sh-ryo-lint` with `fixtures` (the
     lint contract), `idiomatic-sh-ryo-scheduler` with `fixtures` (`SchedulerFake`), `idiomatic-sh-ryo-measure`
     with `fixtures` (`RecordingInstruments`: `sdk_enters_every_point`).
   - `[[bench]] name = "performance"`, `harness = false`.

   Source tree (sheet 5t Files, per the `sdk` spec):

   ```text
   idiomatic-sh-ryo-sdk/
   ├── Cargo.toml                                       # the manifest of item 1
   ├── LICENSE                                          # carried
   ├── README.md                                        # carried; examples re-checked
   ├── api.txt                                          # regenerated by cargo public-api; equals C/edges/sdk/api.txt without tags
   ├── src                                              # the library's source
   │   ├── lib.rs                                       # mod resources; mod domain; pub use resources::{linter, query};
   │   ├── resources.rs                                 # pub mod linter; pub mod query;
   │   ├── resources                                    # one module per resource a user calls
   │   │   ├── linter.rs                                # pub mod lint; pub mod cache; pub mod report; the ryo::linter re-exports
   │   │   ├── linter                                   # the linter resource
   │   │   │   ├── lint.rs                              # mod lines only
   │   │   │   ├── lint                                 # the public linter calls and their composition
   │   │   │   │   ├── entry.rs                         # the one impl Linter: new, instrumented, lint
   │   │   │   │   ├── composition.rs                   # the private compose(..): the one place that builds lint's use case
   │   │   │   │   ├── types.rs                         # Linter with pub(super) tuple field, WorkerPool, Workers
   │   │   │   │   ├── contract.rs                      # lint's SDK-facing contract the SDK runs
   │   │   │   │   └── entry_test.rs                    # the edge's seam tests
   │   │   │   ├── cache.rs                             # mod lines, the trait KeptRun, pub use composition::{at, at_with, memory, memory_with, off};
   │   │   │   ├── cache                                # the three stores
   │   │   │   │   ├── composition.rs                   # off, memory, at, their adapters, store_skip and normalized
   │   │   │   │   └── composition_test.rs              # main's 8 store_skip cases
   │   │   │   ├── report.rs                            # mod composition; pub use composition::{check_session_line, node_counters_event, off};
   │   │   │   └── report                               # the session-report factories
   │   │   │       └── composition.rs                   # off, check_session_line, node_counters_event
   │   │   ├── query.rs                                 # pub mod run; pub mod validate; the ryo::query re-exports
   │   │   └── query                                    # the query resource
   │   │       ├── run.rs                               # mod lines only
   │   │       ├── run                                  # query::run
   │   │       │   ├── entry.rs                         # query::run forwards the typed result
   │   │       │   ├── schemas.rs                        # check and judge the ordered headings
   │   │       │   ├── composition.rs                   # the per-call composition: the linter's compose(..) and the rows use case
   │   │       │   └── entry_test.rs                    # succeeds, refuses, the budget row (restated)
   │   │       ├── validate.rs                          # mod lines only
   │   │       └── validate                             # query::validate
   │   │           ├── entry.rs                         # query::validate
   │   │           ├── composition.rs                   # the per-call composition of validate
   │   │           └── entry_test.rs                    # succeeds, refuses (restated)
   │   ├── domain.rs                                    # pub(crate) mod wiring
   │   └── domain                                       # what the compositions share
   │       ├── wiring.rs                                # pub(crate) mod types
   │       └── wiring                                   # the marker types and SdkRefusal
   │           └── types.rs                             # the environment types, SdkRefusal, Measured, SdkPoint and its From
   ├── tests                                            # integration tests through the public surface
   │   ├── lint.rs                                      # carried end-to-end lint tests
   │   ├── lint_cache.rs                                # carried; perf row 52's gate
   │   ├── lint_host.rs                                 # carried
   │   ├── lint_parse.rs                                # carried
   │   ├── lint_provider.rs                             # carried
   │   ├── lint_refusals.rs                             # carried
   │   ├── lint_unadvertised.rs                         # carried
   │   ├── lint_unread.rs                               # carried
   │   ├── lint_entry.rs                                # main's 25 lint-entry cases, restated (24 here; the budget row in query/run)
   │   ├── rule_policies.rs                             # the ui pass case as an integration test
   │   ├── fixtures                                     # the neutral query texts the validate tests read
   │   │   └── validate                                 # one query text per refusal and per operator example
   │   └── validate_contract.rs                         # the neutral validate refusals and main's 17 operator examples
   └── benches                                          # the PROFILE bench
       └── performance.rs                               # the PROFILE bench: linter/new, linter/lint, query/run, query/validate
   ```

   No `src/resources/languages.rs` (pick 10: its five names are `ryo::linter`'s), no `operator`, `relation` or
   `query/describe`, no `query/run/errors.rs` (`RunError` is lint's). `ryo::linter::cache::{off, memory, at, KeptRun}`
   and `ryo::linter::report::{off, check_session_line, node_counters_event}`: `src/resources/linter/{cache,report}.rs`
   over `{cache,report}/composition.rs`. `cache::off()` wraps lint's `kept_run::factory::off()`; `cache::memory()`
   wraps `kept_run::factory::cached(ryo_cache::outbound::cache::factory::memory(InstrumentsOff::new()))`;
   The private factory accepts the build lookup. Production supplies running_build, and tests supply Unidentified.
   Store the Result in CacheLocation.build and retain the native path in CacheDirectory and for skipped.
   Plain keeping factories delegate with InstrumentsOff. Metered images pass kit.clone() to at_with or memory_with.
   Every wrapper forwards lookup and inherits keep(call, round). File limits only closed spread to one worker.
   Report factories delegate to lint. The caller retains its report clone for writing after lint.

2. MOVE THE CODE (moves.tsv, 120 rows)

   Counts by kind: path-only 2, signature 18, rewritten 25, restored-main 1, left-behind 74 = 120. Source revisions
   unless marked; `sdk/` = `crates/ryo/crates/sdk/`.

   | Destination concept | Source -> destination | Kind | What changes |
   |---|---|---|---|
   | crate root (5) | sdk/Cargo.toml (rewritten); LICENSE (path-only); README.md (signature); api.txt (rewritten: regenerated, must equal C/edges/sdk/api.txt without tags); benches/performance.rs (rewritten) | as kind | manifest of item 1; README is the crate doc, its examples written with the listed names so its doctests compile; the empty divan main becomes the PROFILE bench |
   | src/lib.rs, resources.rs (2) | sdk/src/lib.rs, src/resources.rs -> same | signature | `linter` and `query` only |
   | resources/linter.rs, query.rs (2) | -> same | rewritten | re-exports from each type's one definition (5c) |
   | resources/linter/cache, report (5) | new cache.rs, cache/composition.rs, report.rs, report/composition.rs (rewritten); sdk lint/walk.rs:64-113 -> cache/composition.rs (rewritten) | rewritten | the three stores and `KeptRun` (5b): `store_skip` and `normalized` move into `cache::at`'s `skipped`; the three session reports |
   | resources/linter/lint (13) | sdk domain/capacity/types.rs:1-29 -> lint/types.rs (signature); lint.rs -> lint.rs (signature); lint/composition.rs:1-67 -> composition.rs (rewritten); lint/connections.rs:1-9 -> types.rs (rewritten); lint/entry.rs:18-30 -> entry.rs (rewritten); entry.rs:31-81 -> entry.rs (rewritten); entry.rs:92-97 -> types.rs (signature); lint/types.rs:72-85 -> types.rs (signature); types.rs:129-167 -> types.rs (signature); f4ae3bd802 lint/composition_test.rs -> cache/composition_test.rs (restored-main); new contract.rs, entry_test.rs (rewritten) | signature 5, rewritten 6, restored-main 1 | `WorkerPool(Arc<dyn SchedulerPort>, WorkerCount)` with `WorkerPool::over`; `From<Workers>` through `WorkersToStartUseCaseImpl::new(machine, kit).workers_to_start(..)`; the one `impl Linter` in entry.rs: `new` and `instrumented` call the private `compose(..)` and hold `Box<dyn LintUseCase>` over `Measured` (item 4); `Linter::lint` is `self.0.lint(requests)`; `Debug` by hand; `Workers` kept, the `Cache` enum NOT built (owner D4); main's 8 `store_skip` cases restored against cache/composition.rs; contract.rs runs lint's SDK-facing contract against the composed `Linter` |
   | resources/query | validate.rs (path-only); query/run.rs, validate/entry.rs (signature); run/entry.rs:1-19,107, run/entry_test.rs, run/schemas.rs:1-37, validate/composition.rs, validate/entry_test.rs (rewritten); run/errors.rs and schemas.rs:38,70-71 left behind; lint owns 39-69 and the mapping tests | path-only 1, signature 2, rewritten 5 | `query::run` calls the linter's `compose(..)` over `cache::off()` and lint's `resident_memory` budget, in the captured lint factory; construct `RowsUseCaseImpl::new(RowsPorts { headings, lint, memory: Arc::new(sysinfo(memory)) })` and `rows(request)` once, forwarding its typed RunError; validate composes `ValidateUseCaseImpl::new(ValidatePorts { .. })` and answers validate's types with no mapping; the carried case tables become plain `#[test]` rows (`crate::cases` goes) |
   | tests (8) | sdk/tests/lint{,_cache,_host,_parse,_provider,_refusals,_unadvertised,_unread}.rs -> same | signature | the names the tests write become the listed ones (moves.tsv:106-113: `cache::{off, memory, at, memory_with, at_with}`, `Corpus::Disk(CorpusListing::..)`, the `TryFrom` inputs `QueryText`, `WrittenText`, `GlobSchema`, `FilePath`, `HostedRelation`, `ProducerSelection`) |
   | tests/rule_policies.rs (1) | sdk/tests/ui/pass_rule_policies.rs -> tests/rule_policies.rs | rewritten | the ui pass case as an integration test of the re-exported rule policies |
   | src/domain/wiring (3) | new -> src/domain.rs, src/domain/wiring.rs, src/domain/wiring/types.rs | rewritten | the nine marker types, `SdkRefusal`, `Measured`, `SdkPoint` |

   LEFT BEHIND (74 rows):

   | Source | Why |
   |---|---|
   | src/cases.rs | `ryo::cases` and the `fixtures` feature go |
   | src/domain.rs and src/domain/** (capacity, cell, file, host, language, observation, operator, parameter, place, project, query, relation; 25 rows) | the SDK's copies: each type re-exported from its one definition (decision 20.1) |
   | src/resources/linter/lint/types.rs:1-20,52,71,128,168,346-347 | request and report types to inbound/lint (re-exported); `RuleId` to plan |
   | src/resources/{operator,relation}.rs and **, query/describe.rs and** (42 rows) | dropped: "crate? delete both." |
   | query/run/errors.rs, query/run/schemas.rs:38,70-71 | `RunError`, its mapping (39-69) and its six test rows are lint's (ledger L54, L88; requests/sdk.md R-SDK-4) |
   | query/validate/schemas_test.rs, query/validate/types.rs | the mapping (about 700 lines) goes with the re-export |
   | tests/compile_fail.rs | the trybuild runner and cases go to outbound/language with the macros |
   | tests/validate_contract.rs (the oracle) | to tools/benchmark (it reads benchmark packs, checks/leaks.py) |
   | (moved by other work orders, not rows here) the lint session, executor link point, rows, walk (its lines 64-113 come here), schemas, errors; `impl Drop for Linter`; `From<Arc<rayon::ThreadPool>>`; src/resources/languages/**and tests/ui/** | inbound/lint, outbound/corpus, plan; dropped (decision 20.2); outbound/language |

3. MATCH THE INTERFACE (api.txt, 143 lines)

   | Group | Count | What |
   |---|---|---|
   | USE CASES: the SDK's own | 22 | `Linter`, `Linter::new<C: cache::KeptRun>(Languages, WorkerPool, C)`, `Linter::instrumented<C: cache::KeptRun, K: Instruments, R: SessionReportPort>(Languages, WorkerPool, C, K, R)`, `Linter::lint(&self, Vec<LintRequest>) -> Vec<Result<LintReport, LintError>>`, `Debug for Linter`; `WorkerPool`, `From<Workers>`, `WorkerPool::over(Arc<dyn SchedulerPort>, WorkerCount)`; `WorkerPool::{try_default, current_thread}`; `Workers(NonZeroUsize)`; `cache::{off, memory, at_with, memory_with}` (`impl cache::KeptRun`), `cache::at(PathBuf) -> impl cache::KeptRun`; `report::{off, check_session_line, node_counters_event}`; `query::{run, validate, operator_word}` |
   | USE CASES: re-exports | 118 | `ryo::linter::*` from lint (request, report, error words, `Glob`, `GlobSchema`, `GlobRefusal`, `PathGlobsError`, `MemoryBudget`, `MemoryBytes`), corpus, table (incl. `ByteSpan`, `Offset`, `Count`), relations, ryoql, operators, plan, execute, language (incl. `LanguageConnection`, `LanguageName`, `Recognition`, `SourcePath`, `PrimaryFileRole`, pick 10; `FixedNamesError`), cache (`CacheError`), measure (`InstrumentsOff`); `ryo::query::*` from lint (`RunRequest`, `RunReport`, `RunError`, `Heading`, `Row`, `RowLimit`), ryoql (incl. `QueryView`, `RefusedKind`, `RefusalMessage`), relations, table, operators (incl. `StepScope`, `OperatorName`), validate |
   | PORTS / FACTORIES | 3 / 0 | the trait `cache::KeptRun: ryo_lint::KeptRunPort` and its `skipped(&self, &RootPath) -> SkippedDirectories` and `closed_workers(WorkerCount) -> WorkerCount`: what `Linter::new` needs of the caller's store (sheet 5b); no factory |

   Must NOT be public (NO LONGER PUBLIC, 73 lines): `print_measurement`, `Cache::{None, At}`, `Linter::ledger`, the
   `ryo::languages` resource, `query::describe`, `operator::*`, `relation::*`, `From<Arc<ThreadPool>>`, the old free
   `lint`, `lint_with`, `Linter::prepare`, `impl Drop for Linter`, the SDK's own `RunError` (lint's now), the SDK's
   mirror types and errors, `ryo::cases`. `SdkPoint`, the marker types, `Measured`, `SdkRefusal` and the three stores'
   adapters are `pub(crate)`.

4. WIRE ITS DEPENDENCIES

   a) What the edge composes (the SDK is where `new` is called)

   | Constructor / entry | What it is handed | Who calls it |
   |---|---|---|
   | `Linter::new(languages, pool, cache)` | `Languages`; `WorkerPool` (an `Arc<dyn SchedulerPort>` and `WorkerCount`); `cache: impl cache::KeptRun`, one of `cache::{off, memory, at, memory_with, at_with}` | the lint images (`vec`, `vec_ts`, `vec_rust`), tools/benchmark's local engine adapter, the replay image; later Tastemaker |
   | `Linter::instrumented(languages, pool, cache, kit, report)` | the same, plus `K: Instruments` (the caller's adapter) and `R: SessionReportPort` | the `*_metered` images, the benchmark harness (`report::node_counters_event()`) |
   | `cache::at(path)` | `PathBuf`; the build identity from the cache's `running_build()` | the caller, before `Linter::new`; the adapter retains the Result |
   | `query::run(languages, &pool, memory, request)` | composes per call | tools/benchmark; the command line composes its own (edges/cli) |
   | `query::validate(&languages, request)` | composes per call | Tastemaker, tools/benchmark; the command line composes its own (edges/cli) |

   What `Linter::new` and `instrumented` build, once: the private `compose(..)` in
   `src/resources/linter/lint/composition.rs`, written in sheet 5r step by step and compiled as written in
   `edges/sdk/fit.rs` (`compose`, `instrumented`):
   1. `skips` from `languages.skipped()` first, then `port = Arc::new(ryo_language::outbound::language::factory::linked(
      languages, kit.clone()))`.
   2. `kit = ryo_measure::InstrumentsOff::new()` (in `instrumented`, the caller's `K`); a clone to every service's
      `new`.
   3. `stores = ryo_store::Stores::new(ColumnPoolService::new(), kit.clone())` once (row 54); clones to the scan and
      the population, the original to the cross-file.
   4. Give LowerEnv compare, catalog, description, terms, operators, passes, partition and kit. Call LoadService::new
      with parse, lower, PrepareService::new(kernels.clone(), kit.clone()), terms and kit. Supply the same preparation
      to bind. Build the screen preparer with price, compare, catalog, description and kit. Scan receives catalog and
      terms immediately before kit. SdkLint names both concrete corpus outputs as generic parameters.
   5. Collect ScopeLanguage { name, build } from each connection in registration order before moving Languages into
   linked.
      Pass the immutable Arc slice as LintPorts.scope_languages. The file adapter checks its build namespace in the
      header.
      For each rule lint frames root_id(), root() and modules().sources() in catalog order. Regular requests select
      RepositorySource::FromCorpus and ClosedInventory::FromCorpus. Carry the explicit GivenProjectInventory to memory.
      The kept wrapper forwards lookup and inherits keep(call, round). Look up once before admission. Merge changed
      scopes
      under the native directory lock. Failed publication prints the diagnostic before return and preserves every
      answer.
      One live session retains open file/binding answers, closed populations, admissions, host tables and selection
      memo.
      A second call with overlapping requests reuses the overlap. The file adapter limits closed spread to one worker,
      memory and off preserve the pool count. File spread always uses the supplied pool count.
   6. In the one `impl Linter` of `entry.rs`: enter `sdk.linter.new`, compose, leave, and hold
      `Linter(Box::new(Measured { inner: LintUseCaseImpl::new(ports), kit }))`.
   `SdkRefusal<V>(V)` implements lint's `RefusalPort` over the composed `ValidateUseCaseImpl` as build 139 maps it:
   `Refused` retains its span. With a named or traced origin, `Uncompilable` keeps its error span and `UnknownKind`
   uses the origin span. Otherwise both cover the whole root. Only `Ok` is `Unspanned` (sheet 5r).
   `query::run` calls the same `compose(..)` over `cache::off()` and `resident_memory(sysinfo(memory), bytes)` (sheet
   5r).

   Lint wraps borrowed programs::LoadRequest groups in lint::LoadGroups for one LoadPort::load call.
   Lint supplies given_sources and beside to the scope key. Beside shadows given by path, including bytes and permission.
   RowsPorts holds the query headings adapter, a memory port and a lint factory taking the captured MemoryBytes.
   After root-text verification, check each query in input order over its bundle and real named schemas, with empty
   hosts, observations and kind vocabulary. Reject a deferred typed check and return the first error with the original
   ordinal. Among several queries use `rule \`{id}\`: {reason}`. Keep JudgedQuery.headings in projection order on empty
   output. Format a deferred PlanError::Refused through RefusedQuery::from(check), as for a direct check failure.
   Only then resolve memory.budget() once and build the lint ports using resident_memory(sysinfo(memory), bytes).
   Copy MemoryBudget into both sysinfo compositions. A lint load lowers each rule only; MissingParameter and UnknownKind
   take their direct refusal paths. Other lower failures call SdkRefusal with the declarations. Explicit validate always
   checks.

   WorkerPool::try_default builds one default Rayon pool. The private adapter maps build errors to SchedulerError.
   It reads current_num_threads on that instance, checks conversion to u32 and calls rayon_over(pool, kit).
   WorkerPool::current_thread uses sequential(kit) and WorkerCount::from(1_u32). The harness passes the same session
   kit.
   Explicitly sized product pools use From<Workers>.

   b) What the SDK must never hold or build: a session, a walk, a hash or an admission (lint, corpus, cache, programs
   own them); a `static`, `thread_local!`, `OnceLock`, `LazyLock` or `OnceCell`; a `#[global_allocator]` (row 37); a
   `Drop` that does work (row 52); a type a crate below defines (re-export it); a schema mapping. Only try_default
   builds a private default Rayon pool.
   WorkerPool::over holds the caller’s pool. Only `composition.rs` files name a factory.

   c) No config flags: no cargo feature, no environment read, no mode argument, no cfg switch. Build 139's flags here
   and what replaced them (spec.md section 9):

   | Flag at build 139 | Replaced by |
   |---|---|
   | F1 `bench-hooks` forwarding lint's feature, re-exported `print_measurement` | `ryo::linter::report::{off, check_session_line, node_counters_event}` (lint's session-report adapters); `Linter::new` passes `report::off()`; `Linter::instrumented` takes `R` (owner D6); the images write `check_session_line()`'s lines from a kept clone |
   | F5 `Cache { None, At(PathBuf) }` enum matched in `new` | `cache: impl cache::KeptRun`: `cache::off()`, `cache::memory()` or `cache::at(path)`, one path, no branch on the store (owner D4); `query::run` uses `cache::off()` |
   | F16 the SDK's `fixtures` feature (`ryo::cases`) | gone; the harness drops its `ryo/fixtures` |
   | `From<Arc<rayon::ThreadPool>>` | `WorkerPool::over(Arc<dyn SchedulerPort>, WorkerCount)` (decision 20.2) |

   Swappable parts it composes instead: the kit (`InstrumentsOff` or the caller's `K`), the store, the session
   report, `SdkRefusal`, the scheduler pool, the corpus walk (behind lint's `disk_corpus`), the owner-thread hop (moved
   to lint, M19).

Lint admits once per call and skips the empty observation epoch (upgrades.md §3). Target 700,471,502 Ir for zero-file
fastapi with §2, zero empty-epoch time and Python start-up better than build 139 beyond noise on all four benches.
Hold TypeScript and Rust start-up. Preserve cross-call reuse and the Root join gain at or below 35,393,101,848 Ir.

Lint frames path, native mode and content digest for each file inside its scope. Lookup and publication use the same
frame. The ordered scope includes the registered language builds, root document and shared module catalogs. A
physical receipt that cannot represent a native path declines replay. Registration and hashing stay with their owners.

Images call Linter::instrumented with their kit and fifth report argument. Plain images pass InstrumentsOff.
Each verification keeps one linter and its session accumulator across epochs. A fresh run constructs another linter.
Use cache::memory_with for reuse, cache::at_with for warm/edit disk runs, and cache::off for one-call cold runs.
query::operator_word calls OperatorCatalogService::new(InstrumentsOff::new()).word(name) in validate/composition.rs.

5. WRITE THE TESTS (tests.tsv, 121 rows)

   All rows: carried 47, restated 40, new 20, dropped 14 = 121. In this crate: 110 rows (carried 46, restated 38,
   new 19, dropped 7), so 103 tests land here. Elsewhere: 2 restated in validate's use_case_test.rs (`succeeds`,
   `fails`: the
   validate `schemas_test` rows), 1 carried in outbound/language (`ui`, the trybuild runner), 1 Tastemaker row
   (`the-sdk-picks-nothing-below`, pre-commit), 7 dropped with no destination (the mapping's `schemas_test` rows). Build
   139's `query/run/schemas_test.rs` is lint's row (its tests.tsv, `RunError::from_lint`, ledger L54). Every carried
   case table becomes plain `#[test]` rows: `crate::cases` and `selects!` go.

   | What it proves | File | Tests |
   |---|---|---|
   | end-to-end `Linter::lint` with the toml language (42 carried from build 139, 4 from ba657e79b, ledger L43) | tests/lint.rs 5, lint_cache.rs 11, lint_host.rs 3, lint_parse.rs 2, lint_provider.rs 7, lint_refusals.rs 8, lint_unadvertised.rs 2, lint_unread.rs 8 | tests.tsv rows (a_violation_is_reported_with_its_file_and_its_place ... an_unchanged_rerun_evaluates_no_file_and_one_edit_evaluates_one) |
   | the stores (new; owner D4, finding 1) | tests/lint_cache.rs | a_memory_store_replays_an_unchanged_rerun_within_the_process, a_walk_skips_the_directory_cache_at_keeps_in_beneath_the_root |
   | main's lint-entry cases through `Linter::lint` (restated) | tests/lint_entry.rs | literal_parse_contract_changes_cannot_replay_cached_absence ... a_rule_with_wrong_text_is_refused_with_its_id (24) |
   | query run and validate entries (restated) | query/run/entry_test.rs, validate/entry_test.rs | succeeds, refuses, a_repository_that_does_not_fit_the_budget_is_refused (`MemoryBudget::Bytes(core::num::NonZeroU64::MIN)`: `RunError::TooLarge`); succeeds, refuses |
   | `store_skip` (restored) | cache/composition_test.rs | the 8 a_store_* cases |
   | the edge's seams (new) | lint/entry_test.rs | linter_and_worker_pool_are_send_and_sync, an_empty_lint_answers_an_empty_list, a_refused_rule_is_answered_rule_with_validates_span, a_rule_validate_accepts_stays_unrunnable, fewer_files_than_workers_open_each_store_with_the_active_count (row 54), sdk_enters_every_point (N42), worker_pool_over_a_callers_scheduler_runs_on_it (C7; assert forwarded jobs execute), linter_crosses_lint_once_per_call (F3), unidentified_build_refuses_each_request (M3.23) |
   | withdrawn prepare method | lint/types.rs | linter_has_no_prepare_method |
   | the rule policies build as a user writes them (restated from the ui case) | tests/rule_policies.rs | pass_rule_policies |
   | lint's SDK-facing contract | lint/contract.rs | the_composed_linter_passes_the_lint_contract |
   | validate seam (new) | tests/validate_contract.rs | validate_refuses_each_construct_from_its_own_query, validate_accepts_each_operator_example (main's 17 operator examples, texts from f4ae3bd802 execution_domain operator/constants.rs) |
   | dropped (describe, 7) | operator/describe, operator/list, query/describe, relation/describe, relation/list entry tests | not built |

   Use ryo_toml::linked(kit.clone())? in the carried suites, propagate FixedNamesError and compare typed paths.
   The faulty WalkEngine opens a NumberedReader backed by a FactSource. Inject a foreign node, past-end node, past-end
   span
   and other-file File cell. Assert producer and NodeOfAnotherFile, NodeOutsideTable, SpanOutsideFile and FileNotVisited
   respectively. Preserve surviving rows and unknown on the partial case.
   Reopen the same cache directory with the same executable and a changed registered language build; compare with fresh
   lint. Record per-file evaluations for cold, unchanged and one edit (3, 0, 1). A cross-file edit invalidates the
   answer.
   On a retained run assert cache.read, cache.read.io and cache.read.decode on the same kit passed to instrumented.
   Inject the identity lookup privately, return Unidentified and check empty and two-request batches. Also open a valid
   store via cache::at. Inject final publication failure, capture stderr and compare answers to a successful run.
   Test a lowerable typed fault against a missing root through query::run; assert the first query error and ordinal.
   Check scheduler-origin Io and corpus-origin Io both display `corpus: {reason}`. Give the recording store two active
   jobs
   and assert WorkerShare two at both calls. For routing count actual job execution through the supplied scheduler.
   Run the lint fixture with an empty rule map and ordered valid/refused requests. Reject blank text at RuleId
   construction.
   A repeated map key replaces the prior value; the caller accepting a sequence tests duplicate rejection.

   No allocation test of its own: the SDK holds no hot code (sheet 7); inbound/lint's allocation test covers the path.

6. PROFILE
   MAY IMPORT: measure, lint, validate, programs, ryoql, plan, operators, relations, table, tree, screen, execute,
      project, language, store, cache, corpus, scheduler; dev: idiomatic-sh-ryo-measure with features ["fixtures"]
      (RecordingInstruments, recording scheduler)
   TAKES INSTRUMENTS: supplies `InstrumentsOff::new()` in `Linter::new`, `query::run`,
      `query::validate` (plain calls), a clone to every service's `new`; `Linter::instrumented(.., K,
      R)` takes a caller's adapter (the `*_metered` images, the tools)
   POINTS: `SdkPoint::LinterNew` = `sdk.linter.new` (around `Linter::new`'s and `Linter::instrumented`'s composition);
      `SdkPoint::LinterLint` = `sdk.linter.lint` (rows in = requests, rows out = reports), entered by the private
      `Measured<U, K>` that `Linter` holds as `Box<dyn LintUseCase>`, around `inner.lint(requests)`, not for an empty
      round. `SdkPoint` is private (`pub(crate)`, `src/domain/wiring/types.rs`, with `From<SdkPoint> for
      ryo_measure::PointName`), so it is not on the listing
   NOT MEASURED AT A POINT: each place below is per cell, per row, per element or per token (or has no work of its own);
      measured out of process by crate
      none
   SWAPPABLE PARTS: the adapter the SDK composes -> `ryo_measure::Instruments` (`InstrumentsOff` in `new`, `K` in
      `instrumented`); the session report -> `ryo_lint::SessionReportPort` (`report::off()` in `new`, `R` in
      `instrumented`); the store -> `ryo::linter::cache::KeptRun` (`cache::off()`, `cache::memory()`,
      `cache::at(path)`); `SdkRefusal` ->
      `ryo_lint::RefusalPort` (injected into lint); the scheduler pool -> `ryo_scheduler::SchedulerPort`; the walk of a
      request's corpus -> corpus' `inventory` behind lint's `disk_corpus`; the owner-thread hop -> lint (M19), through
      `SchedulerPort`
   OWNS: P3, P4, P5, P32, P33 (written by lint's `check_session_line()` adapter the images pass, as build 139's
      `print_measurement` printed them)
   BENCH: benches/performance.rs (divan, harness = false) through the public entry functions (`Linter::instrumented`
      with `InstrumentsOff::new()`): `linter/new`, `linter/lint` over a two-file corpus, `query/run` over the same
      corpus, `query/validate` over one query text, each at N and 4N printing ns-per-element, ns-per-element-4n,
      growth-percent
   LANDING GATE: none (no per-step point)
   DO NOT: time, count or trace anything outside the injected adapter; import ryo_profile; build a real tool inside the
      crate; put a point inside a per-cell, per-row, per-element or per-token loop
   DONE WHEN: (INTEGRATOR: bead .26 runs these once benchmarks (.25) has joined; repeated in item 9)
      cargo bench -p idiomatic-sh-ryo-sdk --bench performance -- --sample-count 3   exits 0 and prints the three growth
         measures for each bench
      benchmark-collector profile crate:ryo --by-crate --observers all --out /tmp/ryo-profile   exits 0 and writes
         /tmp/ryo-profile/by-crate.json
      python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py static edges/sdk &&
         python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py outputs
         /tmp/ryo-profile --crate ryo   prints nothing
      for p in fastapi dagster hono ripgrep; do PRICE_BY_CRATE=1 MECH_PROJECT=$p python3
         /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price-root-split.py "$(git rev-parse --short=9
         HEAD)" || { echo "BREACH $p"; exit 1; }; done   prints a TOTAL line within +0.2% for each and no BREACH line
         (this
         crate, under 1% of the total, is judged inside it, REQ-NOCOPY-01)

   `Instruments` has no clock read: build 139's clock keys are
      `ryo_profile::outbound::instruments::adapters::run_counters::adapter::InstrumentsRunCountersAdapter`' readings,
      printed as the
   `CHECK_SESSION clocks` line in the measuring images only.

7. HOLD THE PERFORMANCE

   | Perf gain it carries (perf row, what it is) | Where it lives in this crate | What in the interface it depends on |
   |---|---|---|
   | 2, the kept store chosen at the edge | `cache: impl cache::KeptRun` chosen once by the caller (`cache::off()`, `cache::memory()` or `cache::at(path)`, the build identity taken once) | `Linter::new`'s `C`, `cache::{off, memory, at, memory_with, at_with}` |
   | 17, calls in rounds | `Linter::lint(Vec<LintRequest>)` is one call into `LintUseCase::lint(Vec<..>)` | `Linter::lint` |
   | 37, allocator swap (edges/cli's row) | the SDK names no allocator | none |
   | 52, teardown skipped | the publication attempt finishes before lint returns; no `Drop` of the SDK does work, so a host may `forget` the linter or `exit_process` | `Linter` |
   | 54, per-worker pool budget | `Stores::new(..)` once in `new`; lint opens each job's store with its active workers | `LintPorts` composition |
   | 6, 10 (SDK files at the tip) | the SDK hashes and admits nothing: `admit`, `call_cache.rs`, `sdk_request.rs` leave for lint and cache | none |
   | 13 (parked) | `Linter: Send + Sync`; the prepared set is lint's | `Linter` |

   Mechanisms it must not change: M19 (the owner-thread session is lint's, reached through `SchedulerPort`), M44 (lint's
   report types re-exported, no mapping), M48 (the SDK admits nothing; lint and programs admit as build 139).

   How each perf criterion of the Success table is measured:

   | Criterion | Command and workload | Who |
   |---|---|---|
   | G1 crate and total | `PRICE_COMPARE_TAG=<tag> python3 $EVIDENCE/build/one-engine/scripts/price-line-run.py <rev> <images> cg fastapi dagster hono ripgrep root`, then the `PRICE_BY_CRATE=1` loop of item 9 | Integrator |
   | G3 | `price-malloc-calls.py <tag> <project>` for each | Integrator |
   | G4, G5 | the `nm` line of item 9 | Integrator |
   | bar cells and replay cells | `gate-window.py gate<rev> b139=$R new=<images>@<rev>`, `gate-compare.py gate<rev>` (gate-outcome.md:71-78) | Integrator (gate .27) |

   The benchmarks that prove it:

   | Benchmark | What it proves for this crate | Command | Pass | Who |
   |---|---|---|---|---|
   | crate bench (divan) | `linter/new`, `linter/lint`, `query/run`, `query/validate` flat from N to 4N | `cargo bench -p idiomatic-sh-ryo-sdk --bench performance -- --sample-count 3` | exits 0, three growth measures; `performance/sdk` lock holds | Integrator |
   | lint images `vec`, `vec_ts`, `vec_rust` | the bar table through `Linter::new` | `for r in 1 2 3; do bash $EVIDENCE/build/codex/lane.sh window bash $EVIDENCE/build/tm-int/scripts/window-nine.sh gate<rev>r$r "b139=$REFERENCE_IMAGES@2a207464c,new=<images>@<rev>"; done` | every cell at build 139 or better beyond NF | Integrator (gate .27) |
   | start-up (startup-nine) and warm / one edit (window-warm) | P4, P5 cells of the table above | `window-nine.sh` runs `startup-nine.py` and `window-warm.py` inside the same window | as above | Integrator (gate .27) |
   | Ruff, Oxlint, Clippy parity | findings through `Linter::lint` unchanged | `ONE_PATH_IMAGES=<images> TIP_TREE=<tree> TIP_PYTHON_PACK=<tree>/crates/ryo/crates/languages/idiomatic-sh-ryo-python/benchmarks/linters/ruff python3 $EVIDENCE/build/one-engine/scripts/three-scores.py gate<rev>` | prints `SCORES ruff 12770 of 13167 \| oxlint 2644 of 2687 \| clippy 1015 of 1015` | Integrator |
   | 12-workload findings and the replay image | identical findings; identity receipts through the SDK replay | `bash $EVIDENCE/build/ports/landing/landing-gate.sh <rev> <tree> <images>` | `landing-gate: PASS` | Integrator |
   | price line by crate | G1, the total (the SDK is judged inside it) | the `PRICE_BY_CRATE=1` loop | TOTAL within +0.2%, no BREACH | Integrator |
   | allocation tests | none of its own (no hot code); lint's covers the path | n/a | n/a | n/a |

8. TASTEMAKER

   | Entry | What it holds |
   |---|---|
   | `crate-sdk` | idiomatic.arch/crate, package idiomatic-sh-ryo-sdk, library ryo |
   | `idiomatic.arch/sdk` spec | `reexports` regenerated from api.txt's `pub use` lines (list-matches-source compares them) |
   | `internal-package-allowlist` | on `crates/edges/idiomatic-sh-ryo-sdk/Cargo.toml`: the 18 Ryo packages of section 1 |
   | `idiomatic.arch/public-api` template | on `crates/edges/idiomatic-sh-ryo-sdk/api.txt` (library ryo) |
   | `the-sdk-picks-nothing-below` 0.1.0 | on `src/**/*.rs`: no static, `thread_local!`, `OnceLock`/`LazyLock`/`OnceCell`, `#[global_allocator]` |
   | `idiomatic-rust` `test-contracts` | the path list of sheet 5r (25 kept, 4 renamed, describe and `ReadItem` gone; tm-entries.md:562) |
   | `instruments-composed-at-edge` | holds it (no `ryo_profile` named) |
   | `no-local-timing` (`client-at-adapter`) | holds it: no `std::time::Instant`, `SystemTime`, `cpu_time`, `tracing` span, Callgrind or perf call in `src/`; it measures only through the `Instruments` its caller passes (tm-entries.md 10b) |
   | `sdk-compile-fail`, `sdk-ui-case`, `sdk-ui-stderr`, `sdk-ui-pass` | go with the trybuild cases to outbound/language |

## 4. Checklist

Verify every line before you say done.

| # | Check | This crate's pass condition and how to verify it | Who |
|---|---|---|---|
| A1 | sections in order | api.txt: USE CASES, PORTS (`cache::KeptRun`), FACTORIES (none), NO LONGER PUBLIC, in that order | Builder |
| A2 | use cases are the edge's entry functions | `Linter::new`, `Linter::instrumented`, `Linter::lint`, `query::run`, `query::validate`; the rest are re-exports of reachable types | Builder |
| A3 | ports declared by their user | `cache::KeptRun` is declared by the SDK, whose `Linter::new` needs it | Builder |
| A4 | an implementer has everything public | `KeptRun` names lint's `KeptRunPort`, language's `RootPath`, corpus' `SkippedDirectories`; fit.rs implements it for a caller's store | Builder |
| A5 | everything else private | the 73 NO LONGER PUBLIC lines absent or `pub(crate)` | Builder |
| A6 | factories called only by edges | the SDK is an edge; only `composition.rs` files name a factory | Builder |
| A7 | built API equals api.txt | `listing-diff.py ryo` and the `diff` against the regenerated api.txt (item 9) | Builder |
| B1 | no public Option | `python3 C/checks/check-plain.py C` prints nothing for edges/sdk | Builder |
| B2 | no bare primitives | same | Builder |
| B3 | one definition per concept | `python3 C/checks/check-types.py C`; every type re-exported, none copied | Builder |
| B4 | variants and fields listed | stub compile | Builder |
| B5 | no layout word | sheet.md section 9, "No layout word in a signature" | Builder |
| C1 | deps injected once | languages, pool, cache (and K, R) go in once through `new`/`instrumented` | Builder |
| C2 | no store in a method | `python3 C/checks/check-di.py C` prints nothing | Builder |
| C3 | methods take what they act on | `lint(&self, Vec<LintRequest>)` | Builder |
| C4 | generic injected types, env traits | nine marker types, generic over the kit, implement the form-B environments; `instrumented<K>` generic | Builder |
| C5 | `dyn` once per call or job | `Box<dyn LintUseCase>` once per call; handles crossed per call, job or set | Builder |
| C6 | only edges name concrete implementations | the SDK is an edge (composition.rs) | Builder |
| C7 | a test drives through fakes | `worker_pool_over_a_callers_scheduler_runs_on_it` over `SchedulerFake` | Builder |
| D1 | spec matches namespace | `sdk` spec, no nu-hex (tm-entries.md, `crate-sdk`) | Integrator |
| D2 | concept + primitive paths | `python3 C/checks/check-files.py C` prints nothing for edges/sdk | Builder |
| D3 | one trait per concept | n/a: the edge has no concept trait (wiring types only) | n/a |
| D4 | no catch-all names, length | the tree of item 1 | Builder |
| D5 | imports per directions | `python3 C/checks/check-graph.py C`; Cargo.toml lists the 18 crates | Builder |
| E1 | no open violation | V69, V88 FIXED | Integrator |
| E2 | entries exist | tm-entries.md `crate-sdk` (allowlist with tree and measure; `reexports`) | Integrator |
| E3 | old-path rules re-pointed | `test-contracts` new version (tm-entries.md section 4, row 125) | Integrator |
| E4 | new rules drafted | `the-sdk-picks-nothing-below` (tm-entries.md) | Integrator |
| F1 | live gains name an item | item 6 (rows 2, 17, 52, 54) | Builder |
| F2 | hot data in the store | the SDK holds no hot code | Builder |
| F3 | allocation and crossing tests | `linter_crosses_lint_once_per_call`; no allocation test of its own | Builder |
| F4 | perf section complete | the Success table | Builder |
| G1 | benchmarks still build | lint images, linter benches, replay image reach the SDK's names (sheet 8) | Integrator |
| G2 | stderr keys and events | `CHECK_SESSION` lines by lint's `check_session_line()` (re-exported `report::check_session_line`); `ryo::node_counters` by lint's adapter | Integrator |
| H1 | owns one thing | "the composed calls a user of Ryo makes" | Builder |
| H2 | levers change inside one crate | the SDK holds none (sheet 7) | Builder |
| I1 | no open choice; commands | `python3 C/checks/check-workorders.py C` prints nothing for edges/sdk | Builder |
| I2 | moves cover the concept | `python3 C/checks/coverage.py C` 0 failures | Builder |
| I3 | tests carried or explained | item 5; `python3 C/checks/tests-coverage.py C` prints nothing | Builder |
| I4 | commands run as written | item 9 | Builder |
| I5 | contracts compile together | stub workspace cold check 0/0 | Builder |
| J1 | quotes match | `check-quotes.py` 0 failures | Builder |
| J2 | ledger complete | `check-ledger.py` 0 failures | Builder |
| J3 | summary matches listing | spec.md section 5: `instrumented`, no `ledger`, counts | Builder |
| K1 | dataflow nodes | dataflow.dot:4-11 (the entries incl. `Linter::instrumented`) | Builder |
| K2 | `dataflow.py` passes | 0 failures | Builder |
| K3 | probe type-checks | `cargo check -p idiomatic-sh-ryo-probe`, 0/0 | Builder |
| L1 | no language concept | `leaks.py` 0 leaks (the toml language only in tests, allow-list entry 9) | Builder |
| L2 | no rule concept | same | Builder |
| L3 | relations declared by languages | the edge names no relation | Builder |
| L4 | no benchmark pack read | the oracle moved to tools/benchmark | Builder |
| M1 | semantic relations fit | no relation family in the contract | Builder |
| M2 | no parser assumption | nothing assumes a parser fills a relation | Builder |
| M3 | repository-wide answers | whole requests handed to lint; cross-file composed | Builder |
| M4 | earlier phase fits | it sits inside lint behind `Box<dyn LintUseCase>` | Builder |
| M5 | nothing semantic dropped | names folded only | Builder |
| N1 | wall P1 | crate profile `P1-wall`; bar table wall cells | Integrator |
| N2 | CPU P2 | crate profile `P2-cpu`; bar table CPU cells | Integrator |
| N3 | phase clocks P3 | `prep read_parse first second project assembly admission` under build 139's names in a measuring image's `CHECK_SESSION clocks` line | Integrator |
| N4 | start-up P4 | the start-up cells of the Success table; `HARNESS_STARTUP` keeps its three keys | Integrator |
| N5 | warm and one edit P5 | the warm and edit cells of the Success table | Integrator |
| N6 | CPU samples | `ryo` in `P6-samples` | Integrator |
| N7 | off-CPU | `sdk.linter.*` clock rows have `off_cpu_ns` | Integrator |
| N8 | call time | clock rows of the two points | Integrator |
| N9 | latency | `p50_ns p90_ns p99_ns max_ns` | Integrator |
| N10 | thread utilisation | n/a: P11 `n` for sdk (profiling.md, the crate matrix) | n/a |
| N11 | start-up by crate | `ryo` in `P12-startup-ir` of the zero-file run | Integrator |
| N12 | instructions | the `PRICE_BY_CRATE=1` loop: TOTAL +0.2% (CRATE ryo judged inside it) | Integrator |
| N13 | inclusive | `ryo` in `P14-inclusive` | Integrator |
| N14 | cache misses | `ryo` in `P15-cache-misses` | Integrator |
| N15 | branch misses | `ryo` in `P16-branch-misses` | Integrator |
| N16 | hardware counters | cycles and IPC, or `unsupported` | Integrator |
| N17 | peak RSS | `P18-peak-rss` | Integrator |
| N18 | peak heap | `P19-peak-heap`; bar table heap cells | Integrator |
| N19 | heap at peak | `ryo` in `P20-heap-at-peak` | Integrator |
| N20 | allocator calls | `ryo` in `P21-alloc-calls`; G3 | Integrator |
| N21 | allocated bytes | `ryo` in `P22-alloc-bytes` | Integrator |
| N22 | allocations independent of N | n/a: not on the per-file path (profiling.md, P23) | n/a |
| N23 | cell crossings | n/a: touches no cell (profiling.md, P24) | n/a |
| N24 | retained bytes | n/a: execute only (profiling.md, P25) | n/a |
| N25 | page faults | crate profile | Integrator |
| N26 | context switches | crate profile | Integrator |
| N27 | migrations | crate profile | Integrator |
| N28 | syscalls | `ryo` in `P29-syscalls` | Integrator |
| N29 | file bytes | `ryo` in `P30-io-bytes` | Integrator |
| N30 | kept-store size | n/a: cache only (profiling.md, P31) | n/a |
| N31 | session counters | every `CHECK_SESSION live`, `UNANSWERED`, `ADMISSION_EPOCH`, `TM_ROUND_COUNTS` key still printed (by lint's adapter the images pass) | Integrator |
| N32 | node counters | `ryo::node_counters` `run` with `runs`, `nodes` (lint's `node_counters_event()` adapter) | Integrator |
| N33 | rows in and out | `sdk.linter.lint` rows in = requests, rows out = reports | Integrator |
| N34 | outcomes | neither SDK point is an answer of its own; lint's refusals are lint's points | Builder |
| N35 | growth | bench at N and 4N, three measures | Integrator |
| N36 | micro-bench | `linter/new`, `linter/lint`, `query/run`, `query/validate` through the entry functions | Builder |
| N37 | rule compile times | n/a: P38 `n` for sdk (profiling.md, the crate matrix) | n/a |
| N38 | binary size | `ryo` in `P39-binary-bytes` | Integrator |
| N39 | compile time | `ryo` in `P40-compile-s` | Integrator |
| N40 | tool: clock | clock rows of the two points in the metered run; none with `InstrumentsOff` | Integrator |
| N41 | tool: allocations | allocations rows of the two points | Integrator |
| N42 | tool: counts | counts rows; `sdk_enters_every_point` | Integrator |
| N43 | tool: trace | trace spans | Integrator |
| N44 | tool: instructions | Callgrind at the points | Integrator |
| N45 | tool: samples | point markers | Integrator |
| N46 | tool: heap | heap rows | Integrator |
| N47 | tool: hardware | hardware rows, or `unsupported` | Integrator |
| N48 | tool: run counters | `Linter::new` composes `InstrumentsOff` (RunCounters Off); the clock keys read only in the `*_metered` images | Integrator |
| N49 | the kit in every service | an edge composes it; `instrumented<K: Instruments>` generic, never `dyn` | Builder |
| N50 | typed points | `SdkPoint` private in `src/domain/wiring/types.rs` with its `From` (an edge's point type is not listed) | Builder |
| N51 | no point per element | NOT MEASURED AT A POINT: none | Builder |
| N52 | swappable parts injected | SWAPPABLE PARTS of item 6 | Builder |
| N53 | only edges pick tools | no `ryo_profile`, `profile_tools`; `profiling.py static edges/sdk` prints nothing | Builder |
| N54 | zero cost off | `Linter::new` passes `InstrumentsOff`; G4, G5 (item 9) | Integrator |
| N55 | per-step landing-gate line | n/a: no per-step point | n/a |
| N56 | PROFILE item complete | item 6; `profiling.py static edges/sdk` prints nothing | Builder |
| N57 | IMPORTS name measure | sheet IMPORTS and MAY IMPORT name `measure` | Builder |
| N58 | no withdrawn design | no `Linter::ledger`, `LedgerLines`, `Profile` on the listing | Builder |
| N59 | crate in every measure | `profiling.py outputs /tmp/ryo-profile --crate ryo` prints no MISSING line | Integrator |

115 lines: 107 applicable, 8 n/a (D3, N10, N22, N23, N24, N30, N37, N55).

## 5. Done when

9. DONE WHEN:

### Builder checks (in your worktree, against the stubs; these finish the bead)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| B1 | the crate compiles with every warning as an error | `RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-sdk --all-targets --all-features --offline` | exits 0 with no warning |
| B2 | the public interface equals api.txt | see B2 below | prints nothing (rustdoc JSON of the crate may stand in for the text) |
| B3 | the committed api.txt equals the built listing | see B3 below | prints nothing |
| B4 | the flags F1 and F5 are gone from the public interface | see B4 below | prints 0 (F1, F5: `report::check_session_line` and `cache::{off, memory, at, memory_with, at_with}` stand in their place) |
| B5 | clippy is clean | `cargo clippy -p idiomatic-sh-ryo-sdk --all-targets --all-features --offline -- -D warnings` | exits 0 with no warning |
| B6 | every test that reaches no stub body passes | `cargo test -p idiomatic-sh-ryo-sdk --no-fail-fast` | every test that reaches no stub body passes, none ignored; each failing test panics at a stub's `todo!()` and build-notes.md lists it as STUB-GAP |
| B7 | no old crate, flag or global remains in the source | see B7 below | prints nothing |
| B8 | the PROFILE item and the listing agree | `python3 $C/checks/profiling.py static edges/sdk` | prints nothing |

```bash
# B2: the public interface equals api.txt.
cargo public-api -p idiomatic-sh-ryo-sdk --all-features -sss > /tmp/ryo.api && python3 $C/checks/listing-diff.py ryo /tmp/ryo.api
# B2: read rustdoc paths from SDK and alias owners, independently of the regenerated package api.txt.
for crate in sdk lint validate operators language relations table plan ryoql cache measure corpus execute; do
  cargo +nightly rustdoc -p "idiomatic-sh-ryo-$crate" --lib --all-features -- -Z unstable-options --output-format json --document-private-items || exit 1
done
python3 "$C/edges/sdk/check-aliases.py" "$C/edges/sdk/api.txt" "${CARGO_TARGET_DIR:-target}/doc" || exit 1
# B3: the committed api.txt equals the built listing.
cargo public-api -p idiomatic-sh-ryo-sdk --all-features -ss | diff - crates/ryo/crates/edges/idiomatic-sh-ryo-sdk/api.txt
# B4: the flags F1 and F5 are gone from the public interface.
cargo public-api -p idiomatic-sh-ryo-sdk --all-features -ss | grep -c 'print_measurement\|Cache::None\|Linter::ledger\|enum ryo::linter::Cache'
# B7: no old crate, flag or global remains in the source.
git grep -nE 'ryo_executor|ryo_core|ryo_values|ryo_execution|ryo_matching|ryo_query_language|rayon_core|thread_local|OnceLock|LazyLock|global_allocator|static mut|on_owner|impl Drop for Linter|bench-hooks' -- crates/ryo/crates/edges/idiomatic-sh-ryo-sdk/src ':!*_test.rs'
```

### Integrator checks (bead .26, when the crate joins the integration branch; not yours)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| I1 | every tests.tsv test passes against the real crates | `cargo test -p idiomatic-sh-ryo-sdk` | passes the 103 tests of tests.tsv whose destination is in this crate, by name (among them `validate_accepts_each_operator_example`, validate's 17 operator examples, and `sdk_enters_every_point`), 0 failed, 0 ignored |
| I2 | the crate depends on exactly its listed crates | `cargo tree -p idiomatic-sh-ryo-sdk -e normal --depth 1 --prefix none` | prints idiomatic-sh-ryo-sdk and then exactly the 18 Ryo crates of "Before you start" and rayon |
| I3 | Tastemaker passes on the crate | `(cd crates/ryo && ../../target/release/tm check)` | exits 0 with no finding under crates/edges/idiomatic-sh-ryo-sdk |
| I4 | the images build and the landing gate passes (12 workloads, identity receipts through the SDK replay) | see I4 below | prints "landing-gate: PASS" (the tm image is the benchmark's replay image over this SDK) |
| I5 | the images link no test-only or profile code (G4, G5) | see I5 below | exits 0 after inspecting all five binaries |
| I6 | the crate bench runs at N and 4N | `cargo bench -p idiomatic-sh-ryo-sdk --bench performance -- --sample-count 3` | exits 0 and prints the three growth measures for each bench |
| I7 | the crate appears in every per-crate measure | `benchmark-collector profile crate:ryo --by-crate --observers all --out /tmp/ryo-profile` | exits 0 and writes /tmp/ryo-profile/by-crate.json |
| I8 | no per-crate measure is missing | `python3 $C/checks/profiling.py outputs /tmp/ryo-profile --crate ryo` | prints nothing |
| I9 | instructions within +0.2% of build 139 (gate G1) | see I9 below | prints a TOTAL line within +0.2% for each and no BREACH line (the SDK, under 1% of the total, is judged inside it, REQ-NOCOPY-01) |
| I10 | allocator calls within +0.5% of build 139 (gate G3) | see I10 below | prints MALLOC lines within +0.5% and no BREACH line |

```bash
# I4: the images build and the landing gate passes (12 workloads, identity receipts through the SDK replay).
bash $EVIDENCE/build/ports/images.sh $(git rev-parse HEAD) /workspaces/idiomatic-target/sdk-landing-images && bash $EVIDENCE/build/ports/landing/landing-gate.sh $(git rev-parse HEAD) $(git rev-parse --show-toplevel) /workspaces/idiomatic-target/sdk-landing-images
# I5: the images link no test-only or profile code (G4, G5).
for binary in target/release/ryo /workspaces/idiomatic-target/sdk-landing-images/{tm,vec,vec_ts,vec_rust}; do
  symbols=$(nm --defined-only "$binary") || exit 1
  pattern='ryo_profile|idiomatic_sh_ryo_profile|profile_tools|InstrumentsOnAdapter|InstrumentsClockAdapter'
  pattern="$pattern|InstrumentsRunCountersAdapter|RecordingInstruments"
  if [[ "$binary" != target/release/ryo ]]; then pattern="$pattern|Crossings|CountingStore|dhat"; fi
  if grep -E "$pattern" <<< "$symbols"; then exit 1; fi
done
# I9: instructions within +0.2% of build 139 (gate G1).
for p in fastapi dagster hono ripgrep root; do PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 $S/price-root-split.py "$(git rev-parse --short=9 HEAD)" || { echo "BREACH $p"; exit 1; }; done
# I10: allocator calls within +0.5% of build 139 (gate G3).
for p in fastapi dagster hono ripgrep root; do python3 $S/price-malloc-calls.py "$(git rev-parse --short=9 HEAD)" $p || { echo "BREACH $p"; exit 1; }; done
```

## 6. If the work order is wrong

1. Stop on that item only.
2. Write the exact fix (file, line, replacement text) in `build-notes.md` beside this brief.
3. Carry on with the rest. The PM folds the fix into the contracts; never edit them yourself.

## 7. Do not

10. DO NOT:

| Rule |
|---|
| Define a type a crate below defines (re-export it); keep a schema mapping. |
| Hold a session, a walk, a hash or an admission; add a `Drop` that does work; name an allocator. |
| Add a `static`, `thread_local!`, `OnceLock`, `LazyLock` or a global pool. |
| Add a cargo feature, an environment read, a mode argument or a cfg switch; build the `Cache` enum. |
| Add a public item or a file not on the sheet (the `cache` and `report` factories are on api.txt); build `query describe`, `operator`, `relation` or `languages.rs`. |
| Edit anything under crates/tastemaker: Tastemaker stays pinned to build 139's Ryo (bead .1: crates/tastemaker/Cargo.toml:249-262 at git rev 2a207464c); its adapter's relations/operators/grammar calls and `tm explain`/`tm list` are removed when it moves to the new Ryo, after the gate. |
| Remove a contract; skip, ignore or record as known a failing test. |
| Edit any other crate, a workspace manifest or lock, CI or a contracts page (fixes go in build-notes.md); `rm` with a glob; touch `main`. |
| use `Option` in a public signature, a bare primitive, an allow or expect attribute, or an allow list |
