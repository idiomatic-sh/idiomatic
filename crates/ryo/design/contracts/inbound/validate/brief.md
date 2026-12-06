# Build inbound/validate

BEAD: ryo-fmx3.1.13.23.5.22            WORKTREE: /workspaces/ryo-build/validate
BRANCH: claude/ryo-tree-validate            PR BASE: claude/ryo-tree-languages
CRATE: crates/ryo/crates/inbound/idiomatic-sh-ryo-validate  (library ryo_validate)

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.5.22 | this build (the BEAD line above) | open |
| ryo-fmx3.1.13.23.4.171.24 | the spec this build follows (spec.md section 0) | open |
| none yet | any follow-up found while building (one per item in build-notes.md) | none |

## 1. Inputs

The crate takes one RyoQL query and says whether it is valid against Ryo's relations, the host's relations and the
linked languages' kinds; when it is, it reports what the query uses (relations, operators, plan steps). It lowers,
checks and judges nothing itself: it composes ryoql's check and plan's judgement. Its callers are the SDK's
`query::validate`, the command line's `query validate`, and the SDK's wording of a refused lint rule (through lint's
`RefusalPort`). Today it is 119 lines in core (`inbound/use_cases/validate/`) handing everything to the query language's
`typecheck_kinds`.

Paths used below:

| Name | Path |
|---|---|
| C | /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts |
| $EVIDENCE | /workspaces/ryo-poc-evidence/next |

| File | What it gives you |
|---|---|
| spec.md | what the crate is: contract, requirements, behaviour, decisions |
| api.txt | the exact public interface (38 public lines above NO LONGER PUBLIC: 10 USE CASES, 6 PORTS, 22 FACTORIES) |
| moves.tsv | every file or range to move, from where, and how it changes (37 rows) |
| tests.tsv | every test that must pass (15 rows) |
| sheet.md | the evidence: 5b types, 5c what the implementation does (kinds, check, judge, map each answer), 5d how it is built, 5t Files, 6 proof, 9 checks, Profiling |
| tests/fit.rs | the compile probes: the moved body, the located diagnostic, the fakes and adapters over the listed ports |
| ../../BUILD.md | the shared rules, the stubs (section 3 step 3), the lint settings, the PR stack |

Your dependencies are the generated stubs (BUILD.md section 3 step 3):

1. `git -C /workspaces/idiomatic-public-benchmark show 2a207464c:crates/ryo/Cargo.lock > <scratch>/Cargo.lock`
2. `STUB_LOCK=<scratch>/Cargo.lock python3 C/checks/stub-workspace.py C <out>`
3. Make the crate its own workspace root, each Ryo dependency an absolute path into `<out>`, build 139's lock beside it,
   offline. Both manifests use local mocks in the test targets.

| Dependency kind | Crates |
|---|---|
| Ryo crates imported (7) | table, relations, operators, ryoql, plan, language, measure |
| Outside crates | thiserror (build 139's version) |
| Isolated dev-dependencies | divan |
| Integration dev-dependencies | divan |

Decisions in force (spec.md section 10; DECISIONS.md 18.1 to 18.9):

| # | Decision |
|---|---|
| 1 | validate takes the language port for kinds and linked declarations |
| 2 | `Uncompilable` is built again from `PlanError::Unplanned`/`MissingEmit` with the whole text as its place, plus a new oracle row; the variant stays in validate, the SDK and the command line |
| 3 | a refused lint rule is worded through lint's `RefusalPort`, asked only for a rule lowering refused; the SDK edge implements it over validate (lint does not import validate); `ryo query validate` always runs the full typed check (owner D3) |
| 4 | a written `join` stays a reportable operator name; the report keeps the written operator words (`OperatorCatalog::word`), not the bytes |
| 5 | the SDK re-exports this crate’s types and located Display; the CLI renders inner diagnostic text |
| 6 | the oracle's 29 refusals and 2 accepted rows are proved equal in meaning (kind, message, span, origin; the reports by word) by the generator, not in bytes |
| 7 | a request with observations goes to `judge` with the linked vocabularies; `judge` runs no kind check for it |
| 8 | `PlanError::UnplannedPack` maps as `Unplanned`, to `Uncompilable` |
| 9 | the kinds are asked first, on every call, as build 139 |

## 2. Success criteria

| ID | Criterion | Pass | Command | Who |
|---|---|---|---|---|
| S1 | compiles clean (`cargo check --all-targets --all-features`, `-Dwarnings`) | exit 0, 0 warnings | `RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-validate --all-targets --all-features --offline` | Builder (stubs), Integrator (.26) |
| S2 | public interface equals api.txt | prints nothing (38 public lines) | `cargo public-api` and `listing-diff.py ryo_validate` (section 5) | Builder |
| S3 | every tests.tsv test passes | 11 validate-owned tests by name, 0 ignored | `cargo test -p idiomatic-sh-ryo-validate` | Builder (stub-free) |
| S4 | checklist A to N | every line PASS or `n/a` with its reason | section 4 | Builder, Integrator |
| S5 | verdicts preserve the supplied diagnostic | expected reason, origin and span on ValidateError | `cargo test -p idiomatic-sh-ryo-validate refuses` | Builder |
| S6 | G1 instructions, this crate | +0.2% or less on each of fastapi, dagster, hono, ripgrep, root that reaches it (gate-nocopy.md:13; below 1% of a bench's total it is judged inside the total) | `PRICE_BY_CRATE=1 price-root-split.py`, CRATE ryo_validate against build 139's core validate functions (crate map from moves.tsv) | Integrator (.26) |
| S7 | G1 program total | +0.2% or less (gate-nocopy.md:13) | TOTAL line of the same run | Integrator (.26) |
| S8 | G3 allocator calls | no workload more than build 139 +0.5% (gate-nocopy.md:15) | `price-malloc-calls.py` | Integrator (.26) |
| S9 | bar-table cells | no cell worse: stored bytes <= median(b139) + NF bytes; other cells <= median(b139) x (1 + NF), b139 re-measured in the same window, medians of three passes, NF the noise floor measured on build 139 (gate-outcome.md:40-55); none of its own | `gate-window.py`, `gate-compare.py` | Integrator (gate .27) |
| S10 | Asymptote ratchet | `performance query/validate cpu-ms best 0.022` holds (crates/ryo/.asymptote/operations/bf77391c...lock:7) | the command line's bench | Integrator (.26) |
| S11 | per-step seams | n/a: no per-step point | n/a | n/a |
| S12 | expected improvements | n/a: none of its own (perf-gains.tsv names no row for validate; gate-outcome.md assigns none) | n/a | n/a |

## 3. Steps

1. CREATE THE CRATE

   Cargo.toml (package `idiomatic-sh-ryo-validate`, library `ryo_validate`):
   - `[dependencies]`: `idiomatic-sh-ryo-{table,relations,operators,ryoql,plan,language,measure}`, `thiserror`.
   - Declare no Cargo features.
   - `[dev-dependencies]`: divan in both manifests.
   - `[[bench]] name = "performance"`, `harness = false`.

   Source tree (sheet 5t Files):

   ```text
   idiomatic-sh-ryo-validate/
   ├── Cargo.toml                          # the manifest of item 1
   ├── src                                # the library's source
   │   ├── lib.rs                          # module declarations and public re-exports
   │   ├── cases.rs                        # the private validate case runner (#[cfg(test)])
   │   ├── inbound.rs                      # mod lines only
   │   ├── inbound                        # the use case the crate offers
   │   │   ├── use_cases.rs                # pub mod validate;
   │   │   └── use_cases                  # one folder per use case
   │   │       ├── validate.rs             # mod lines; #[cfg(test)] mod use_case_test;
   │   │       └── validate/              # the validate use case
   │   │           ├── interface.rs        # ValidateUseCase
   │   │           ├── use_case.rs         # ValidateUseCaseImpl, ValidatePorts
   │   │           ├── constants.rs        # four typed verdict outcomes
   │   │           ├── types.rs            # ValidateRequest, ValidateReport, ValidatePoint
   │   │           ├── errors.rs           # ValidateError
   │   │           └── use_case_test.rs    # the restated verdict tests over the fakes
   │   ├── outbound.rs                     # pub mod check; pub mod judge;
   │   └── outbound                       # the ports the crate needs, each with its adapter
   │       ├── check.rs                    # mod lines only
   │       ├── check                      # the check port and its RyoQL adapter
   │       │   ├── interface.rs            # CheckPort
   │       │   ├── factory.rs              # ryoql(C, I)
   │       │   ├── adapters.rs             # mod lines only
   │       │   └── adapters               # one folder per adapter
   │       │       ├── ryoql.rs            # mod lines only
   │       │       └── ryoql              # the adapter over RyoQL's check
   │       │           ├── adapter.rs      # CheckRyoqlAdapter, passes Check::check and Check::locate through
   │       │           └── adapter_test.rs # direct adapter forwarding tests
   │       ├── judge.rs                    # mod lines only
   │       └── judge                      # the judge port and its plan adapter
   │           ├── interface.rs            # JudgePort
   │           ├── factory.rs              # plan(L, I)
   │           ├── adapters.rs             # mod lines only
   │           └── adapters               # one folder per adapter
   │               ├── plan.rs             # mod lines only
   │               └── plan               # the adapter over the plan's lower
   │                   ├── adapter.rs      # JudgePlanAdapter, passes Lower::judge through
   │                   └── adapter_test.rs # direct adapter forwarding tests
   ├── tests                              # integration tests
   │   └── points.rs                       # validate_enters_every_point
   └── benches                            # the PROFILE bench
       ├── performance.rs                  # the divan main
       └── performance                    # one folder per measured method
           └── validate                   # the validate use case's bench
               └── bench.rs                # validate/validate over bench-local scripted ports, at N and 4N calls
   ```

2. MOVE THE CODE (moves.tsv, 37 rows)

   Counts by kind: rewritten 30, path-only 3, signature 3, restored-main 3, left-behind 3, new 2 = 44.

   | Destination concept | Source -> destination | Kind | What changes |
   |---|---|---|---|
   | crate root (4) | new -> Cargo.toml, src/lib.rs, src/inbound.rs, src/outbound.rs | rewritten | as item 1 |
   | crate root (1) | new -> src/cases.rs | new | private runner for validate’s own table cases |
   | inbound/use_cases (1) | 2a207464c core/src/inbound/use_cases.rs:8 -> use_cases.rs | rewritten | only `pub mod validate;` |
   | use_cases/validate: module and trait (2) | 2a207464c core .../validate.rs, validate/interface.rs -> same | path-only | module file adds `#[cfg(test)] mod use_case_test;`; trait text byte-identical, only `use` lines re-pointed |
   | use_cases/validate: types, errors (3) | 2a207464c core .../validate/types.rs, values domain/descriptions/types.rs:205-214 -> types.rs; core .../validate/errors.rs -> errors.rs | signature | `ValidateRequest` adds named schemas, types from their owners (`text: RyoQlQuery`, `observations: BoundObservationInput`, `hosted: HostedRelation`); `ValidateReport` moves here, `steps: ryo_operators::StepCount`; three variants kept, `UnknownKind { reason, origin, span }` |
   | use_cases/validate: the body (2) | 2a207464c core .../validate/use_case.rs; sdk resources/query/validate/schemas.rs:152-162 (`fn invalid`) -> use_case.rs | rewritten | `ValidateUseCaseImpl::new(ValidatePorts { check, judge, language, instruments })`; body is sheet 5c: the kinds first, forward ordered declarations to Check, check -> judge -> summary on success; map each `PlanError`; `Uncompilable` built from `PlanError::Unplanned`/`MissingEmit`/`UnplannedPack` with the span 0..whole root text; Admission keeps its failing step span and origin |
   | use_cases/validate: tests (3) | f4ae3bd802 core .../validate/use_case_test.rs, acceptance.rs, acceptance.feature -> use_case_test.rs | restored-main | restated over fakes of `CheckPort`, `JudgePort` and local ScriptedLanguage; the 2 scenario outlines (5 rows) become rows of `succeeds` and `refuses` |
   | outbound/check (7) | new -> check.rs, check/{interface,factory,adapters}.rs, adapters/ryoql.rs, adapters/ryoql/{adapter,adapter_test}.rs | rewritten | `CheckPort { check, locate, summary }`; private `CheckRyoqlAdapter` passing `ryo_ryoql::Check::{check, locate, summary}` through; local forwarding tests |
   | outbound/judge (7) | new -> judge.rs, judge/{interface,factory,adapters}.rs, adapters/plan.rs, adapters/plan/{adapter,adapter_test}.rs | rewritten | `JudgePort::judge`; private `JudgePlanAdapter` passing `ryo_plan::Lower::judge` through (generic: `Lower` is not object safe); local forwarding tests |
   | private outcomes and point tests (2) | new -> validate/constants.rs, tests/points.rs | new | typed verdict keys and local point assertions |
   | benches (2) | new -> benches/performance.rs, benches/performance/validate/bench.rs | new | `validate/validate` through `new` with a bench-local no-op Instruments mock and bench-local scripted ports (they answer by script, so one accepted query, three judged steps and one summary per call), at N and 4N calls |

   LEFT BEHIND (3 rows):

   | Source | Why |
   |---|---|
   | 2a207464c sdk resources/query/validate/schemas.rs:1-23,25-28,47-51,68-72,90-94,129-151,163-318 | the SDK's 318-line mapping goes: the SDK re-exports this crate's types (decision 5; edges/sdk work order); only `fn invalid` comes here |
   | f4ae3bd802 execution outbound/query_language/interface.rs | main's `QueryLanguagePort`, deleted at fd6122c42a, not restored |
   | f4ae3bd802 execution inbound/use_cases/metadata/interface.rs | main's `MetadataUseCase::kind_refusal`, replaced by plan's `judge` |

   Also not carried (other crates' rows): query_language typecheck/use_case.rs:135-174, keeper.rs, service.rs `refused`
   (to ryoql and plan); values `StepCount` (to domain/operators).

3. MATCH THE INTERFACE (api.txt, 38 lines)

   | Group | Count | What |
   |---|---|---|
   | USE CASES | 10 | `ValidateUseCase::validate(ValidateRequest) -> Result<ValidateReport, ValidateError>`; `ValidateRequest { observations, text, hosted, named }` deriving `Clone, Debug, PartialEq, Eq`; `ValidateReport { relations, operators, steps }` deriving `Clone, Debug, PartialEq, Eq`; `ValidateError { Refused { error }, Uncompilable { error }, UnknownKind { reason, origin, span } }` deriving `Clone, Debug, PartialEq, Eq`, with Error and the located Display of spec 5.4 |
   | PORTS | 6 | `CheckPort { check(QueryRequest) -> Result<CheckedQuery, CheckError>, locate(&CheckedQuery, QueryView) -> Attribution, summary(&CheckedQuery) -> QuerySummary }`, `JudgePort::judge(&CheckedQuery, &KindVocabularies) -> Result<JudgedQuery, PlanError>` |
   | FACTORIES | 22 | ValidateEnv and its ports implementation, service, Debug impls and metered factories |

   Must NOT be public (NO LONGER PUBLIC, 23 lines): the internal ValidatePoint and its conversion,
   the adapters `CheckRyoqlAdapter`, `JudgePlanAdapter` (`pub(crate)`),
   the old `ValidateUseCaseImpl`/`ValidatePorts` without the kit, both old `new` signatures, values' `ValidateReport`
   and `StepCount`, `typecheck_kinds`, `refused`, `QueryLanguagePort`, `kind_refusal`. Derive-generated impls are not
   compared (A7).

4. WIRE ITS DEPENDENCIES

   a) Constructors and factories

   | Constructor / factory | What it is handed | Who calls it |
   |---|---|---|
   | `ValidateUseCaseImpl::new(E)` | E: ValidateEnv selects Check, Judge, Language and Instruments | edges/sdk (`query::validate`, the lint `RefusalPort`), edges/cli (`query validate` and its bench) |
   | `check::factory::ryoql<C: Check + 'static, I: Instruments>(C, I) -> impl CheckPort` | check service and kit | the edges |
   | `judge::factory::plan<L: Lower + 'static, I: Instruments>(L, I) -> impl JudgePort` | lower service and kit | the edges |

   ValidateEnv selects all four collaborators statically (form B).

   Construct validate’s two public adapter factories with local Check and Lower mocks and a local recording kit.
   Script check, locate, summary and judge results. Record their inputs and compare returned fields, spans and origins.
   Supply two different schemas for one name. Capture the request at the local Check mock and compare both schemas
   in order. Reverse the input and require the forwarded order to reverse.

   Define the private check, judge and language mocks together in use_case_test.rs.
   The test in `tests/points.rs` owns TestInstruments; clones log enter, outcome and leave to the same ordered vector.
   The bench owns its scripted ports. Every test and bench keeps its helpers private.
   Give all three fakes the same ordered call log. Script zero vocabularies independently of explicit named schemas.
   Make the two adapter module paths and constructors pub(crate) so the sibling factories can construct them.
   ValidatePorts Debug uses debug_struct("ValidatePorts").finish_non_exhaustive() without collaborator bounds.

   b) Never built or reached for by validate itself: ryoql's or plan's service (handed in behind the ports), a language
   registry, a store, a scheduler, a clock, a global or static, an `Instruments` adapter. No state kept between calls.

   c) No config flags: no Cargo features, no environment read, no mode or boolean argument,
   no cfg switch. Swappable parts it takes instead: the check (`CheckPort`), the judge
   (`JudgePort`), the language port.

   d) Measuring

5. WRITE THE TESTS (tests.tsv, 15 rows)

   The 15 rows cover 11 validate tests, two scenario outlines used by those tests, a bench and the listing check.

   | What it proves | File | Tests |
   |---|---|---|
   | the verdicts (main's 3 tests, 24 rows, plus the 2 outlines' 5 rows) | validate/use_case_test.rs | succeeds, refuses, fails, Scenario Outline: validate succeeds (rows of succeeds), Scenario Outline: validate refuses (rows of refuses) |
   | empty vocabularies (promise 6) | validate/use_case_test.rs | no_language_linked_asks_no_kind |
   | private verdict cases | validate/use_case_test.rs | validate_reports_each_verdict |
   | AB/BA on one service per ordering: front refusal calls kinds, connections, check only; success adds judge and summary; UnknownKind adds judge and locate | validate/use_case_test.rs | each_collaborator_is_crossed_once_per_request |
   | adapter forwarding and conditional calls | each adapter_test.rs and validate/use_case_test.rs | check_adapter_forwards_request_and_attribution, front_refusal_skips_judge, judge_adapter_forwards_verdict, judge_refusal_skips_summary |
   | points (N42) | tests/points.rs | validate_enters_every_point (over the local `TestInstruments::default()`) |
   | bench (N36) | benches/performance/validate/bench.rs | validate/validate over bench-local scripted ports |
   | listing: one entry, no state | checks (every gate) | listing-diff.py |

   Planted bugs these catch: a check refusal mapped to the wrong variant; a judge refusal swallowed; the unknown kind's
   origin dropped; `reads`/`operators` from the wrong program; `steps` not `JudgedQuery.steps`; `PlanError::Refused`
   mapped to anything but `Refused`; a wrong effective span or lost admission origin. No allocation test: this
   crate
   passes no table value (sheet 9).

6. PROFILE
   MAY IMPORT: table, relations, operators, ryoql, plan, language, instrumentation; dev: divan
   TAKES INSTRUMENTS: both adapter factories and `ValidateUseCaseImpl::new`, `I:
   instrumentation::Instruments` (generic, never
      dyn); the edge hands a clone of its adapter (`instrumentation::Off` in the product and every judged image)
   POINTS: `validate.validate` (`Validate`); `validate.validate.kinds` (`Kinds`); `validate.validate.check` (`Check`);
      `validate.validate.judge` (`Judge`); `validate.validate.locate` (`Locate`); `validate.validate.summary`
      (`Summary`)
      OUTCOMES (`instruments.outcome(point, typed outcome)`, constants from validate/constants.rs, used in types.rs):
      at `validate.validate`: `valid`,
         `refused`, `uncompilable`, `unknown_kind`
   NOT MEASURED AT A POINT: each place below is per cell, per row, per element or per token (or has no work of its own);
      measured out of process by crate
      tokens and grammar inside the check: none: per-token
      Walk each linked connection in registration order.
      Copy each named declaration into the request.
      Copy each column name and kind into its declaration.
   SWAPPABLE PARTS: the check adapter over ryoql -> `ryo_validate::CheckPort` (injected); the judge adapter over plan ->
      `ryo_validate::JudgePort` (injected); the language port -> `ryo_language::LanguagePort` (injected)
   OWNS: none
   BENCH: benches/performance.rs (divan, harness = false) through the public `new`
      with a local no-op kit and scripted ports at N and 4N calls for `validate/validate`
      printing ns-per-element, ns-per-element-4n, growth-percent
   LANDING GATE: none (no per-step point)
   DO NOT: time, count or trace anything outside the injected adapter; import ryo_profile; build an adapter or a tool
      inside the crate; put a point inside a per-cell, per-row, per-element or per-token loop
   DONE WHEN: B6, I6, I7, I8, I9, I10, I11, I12

7. HOLD THE PERFORMANCE

   | Perf gain it carries (perf row, what it is) | Where it lives in this crate | What in the interface it depends on |
   |---|---|---|
   | none (perf-gains.tsv names no row for validate) | rows 1, 8, 40 live in plan and programs; validate calls `judge` after check success for one query and blocks nothing | `JudgePort::judge` |
   | 52, teardown skipped (edges) | `ValidateUseCaseImpl` owns no store, cache or pool, only the three ports | `ValidatePorts` |

   Mechanisms it must not change: one path (check with ryoql, judge with plan; validate has no rule of its own); the
   step count is typed with observations and runnable otherwise; the languages are asked for their kinds once per call.

   How each perf criterion of the Success table is measured:

   | Criterion | Command and workload | Who |
   |---|---|---|
   | G1 crate and total | `PRICE_COMPARE_TAG=<tag> python3 $EVIDENCE/build/one-engine/scripts/price-line-run.py <rev> <images> cg fastapi dagster hono ripgrep root`, then the `PRICE_BY_CRATE=1` loop of item 9 | Integrator |
   | G3 | `python3 $EVIDENCE/build/one-engine/scripts/price-malloc-calls.py <tag> <project>` for each of the five | Integrator |
   | Asymptote ratchet | the command line's `performance` bench `query/validate` (crates/ryo/cli/benches/performance/query/validate/bench.rs:6 at build 139), compared by Asymptote's lock | Integrator |
   | bar cells | `gate-window.py` and `gate-compare.py` (gate-outcome.md:71-78) | Integrator (gate .27) |

   For performance/validate run the same scripted success at N and 4N calls, with identical input, workers and
   collector. Record tN/N, t4N/(4N) and 100*((t4N/(4N))/(tN/N)-1). The integrator invokes
   `cargo run --manifest-path tools/Cargo.toml -p idiomatic-sh-benchmark --bin benchmark-collector --
   bench crate:ryo_validate`
   through the benchmarks operation template. Check both rates and growth against the crate operation lock.

   The benchmarks that prove it:

   | Benchmark | What it proves for this crate | Command | Pass | Who |
   |---|---|---|---|---|
   | crate bench (divan) | `validate/validate` cost per query, flat from N to 4N | `cargo bench -p idiomatic-sh-ryo-validate --bench performance -- --sample-count 3` | exits 0, three growth measures; integrator records and checks performance/validate in crates/ryo/.asymptote/operations using benchmarks’ operation template and benchmark-collector bench crate:ryo_validate; compare both absolute per-call measures and growth against the reference on matched inputs | Integrator |
   | command-line bench `query/validate` and its ratchet | the end-to-end `query validate` call | Asymptote over the command line's `performance` bench | `cpu-ms` no worse than `best = 0.022` | Integrator |
   | price line by crate | G1 for `ryo_validate` | the `PRICE_BY_CRATE=1` loop of item 9 | total <= +0.2%; apply crate bound only at >=1% reference share | Integrator |
   | allocation tests | none: validate touches no table and is not on the per-file path | n/a | n/a | n/a |

8. TASTEMAKER

   | Entry | What it holds |
   |---|---|
   | `crate-validate` | idiomatic.arch/crate, include `crates/inbound/idiomatic-sh-ryo-validate` |
   | `nu-hex-validate` | idiomatic.arch/nu-hex 0.4.0, no plugins |
   | `internal-package-allowlist` | on `crates/inbound/idiomatic-sh-ryo-validate/Cargo.toml`: table, relations, operators, ryoql, plan, language, measure |
   | `service-takes-instruments`, `instruments-composed-at-edge`, `no-local-timing` | tm-entries.md section 10c |
   | `test-only-features` | validate declares zero Cargo features |

## 4. Checklist

Verify every line before you say done.

| # | Check | This crate's pass condition and how to verify it | Who |
|---|---|---|---|
| A1 | three public sections, then NO LONGER PUBLIC | api.txt sections USE CASES, PORTS, FACTORIES and NO LONGER PUBLIC in that order | Builder |
| A2 | one trait per use case, named like its dir | `ValidateUseCase` (validate/), one method `validate` | Builder |
| A3 | each port declared by its user | `CheckPort`, `JudgePort` in validate, their one user | Builder |
| A4 | an implementer has everything public | stub compile builds the adapters and fakes | Builder |
| A5 | everything else private | the 15 NO LONGER PUBLIC lines; adapters `pub(crate)` | Builder |
| A6 | one factory per adapter, only edges call them | `ryoql(C, I)`, `plan(L, I)` | Builder |
| A7 | built API equals api.txt | `listing-diff.py ryo_validate` prints nothing (item 9) | Builder |
| B1 | no public Option | `python3 C/checks/check-plain.py C` prints nothing for inbound/validate (`origin: Attribution`, not `Option<QueryOrigin>`) | Builder |
| B2 | no bare primitives | same script (`reason: RefusalMessage`, `steps: StepCount`) | Builder |
| B3 | one definition per concept | `python3 C/checks/check-types.py C`; `ValidateReport` defined here only | Builder |
| B4 | enums list variants, structs fields | stub compile | Builder |
| B5 | no layout word | no table, column, row or cell type in a signature | Builder |
| C1 | deps injected once through `new` | three ports and the kit in `ValidatePorts` | Builder |
| C2 | no store in a method | `python3 C/checks/check-di.py C` prints nothing | Builder |
| C3 | methods take only what they act on | `validate(request)` | Builder |
| C4 | generic injected types; env trait when over three | ValidateEnv has four associated types | Builder |
| C5 | `dyn` only once per call | the environment statically dispatches both language calls and all check-port calls | Builder |
| C6 | only edges name concrete implementations | validate names traits only | Builder |
| C7 | fakes for each port; a test through fakes | use_case_test.rs over the check and judge fakes | Builder |
| D1 | spec matches namespace | `nu-hex` 0.4.0 (tm-entries.md:223) | Integrator |
| D2 | concept + primitive paths | `python3 C/checks/check-files.py C` prints nothing for inbound/validate | Builder |
| D3 | one trait per concept, no I/O in domain | the use case and two ports with adapters; no domain concept | Builder |
| D4 | file length; no catch-all names | every file well under the rule; no common/utils | Builder |
| D5 | imports per directions; IMPORTS = MAY IMPORT | `python3 C/checks/check-graph.py C`; Cargo.toml lists the seven Ryo crates | Builder |
| E1 | no open tm-entries.md section 5.15 row | V25, V51 FIXED | Integrator |
| E2 | entries exist | tm-entries.md:222-224 (allowlist with measure) | Integrator |
| E3 | old-path rules re-pointed | none hard-codes core's validate path | Integrator |
| E4 | new rules drafted | section 10 rules in tm-entries.md | Integrator |
| F1 | live gains name a listing item | none names validate (sheet 7) | Builder |
| F2 | hot data stays in the store | n/a: no cell crosses validate | n/a |
| F3 | allocation and crossing tests | `each_collaborator_is_crossed_once_per_request`; no allocation test (no table data) | Builder |
| F4 | perf section complete | the Success table: G1, G3, bar rule, ratchet, "none of its own" | Builder |
| G1 | validate benchmark builds | run the validate-owned bench in item 7 | Integrator |
| G2 | stderr keys and events produced | n/a: no stderr key or tracing event is validate's | n/a |
| H1 | owns one thing | "the verdict on one RyoQL query" | Builder |
| H2 | each lever changes inside this crate | no lever of its own (L5, L6 are plan's and ryoql's) | Builder |
| H3 | self-contained tests | The public API contains only product items; private mocks live in each test or bench target. Inspect both manifests and run B1. | Builder |
| H4 | minimal public surface | Compare the B2 listing with SDK and CLI calls. ValidatePoint and its conversion stay internal. | Builder |
| I1 | no open choice; commands | `python3 C/checks/check-workorders.py C` prints nothing for inbound/validate | Builder |
| I2 | moves cover the concept | `python3 C/checks/coverage.py C` 0 failures | Builder |
| I3 | tests carried or explained | item 5; oracle to benchmarks, examples to the SDK | Builder |
| I4 | DONE WHEN commands run as written | each line of item 9 has arguments and result | Builder |
| I5 | contracts compile together | stub workspace cold check 0 errors 0 warnings | Builder |
| J1 | quotes match | `python3 C/checks/check-quotes.py C` 0 failures | Builder |
| J2 | ledger complete | `python3 C/checks/check-ledger.py C` 0 failures | Builder |
| J3 | summary matches listing | spec.md section 5: `ValidateUseCaseImpl<E>`, `ValidatePorts` with `instruments`, 7 crates | Builder |
| K1 | dataflow nodes match | validate cluster, ports and adapter edges in dataflow.dot against api.txt | Builder |
| K2 | `dataflow.py` passes | `python3 C/checks/dataflow.py C` 0 failures | Builder |
| K3 | probe type-checks | `cargo check -p idiomatic-sh-ryo-probe` in the stub workspace | Builder |
| K4 | moved body, error mapping and factories type-check | compile tests/fit.rs with warnings denied (B1) | Builder |
| L1 | no language concept | `python3 C/checks/leaks.py C` 0 leaks | Builder |
| L2 | no linter or rule concept | same | Builder |
| L3 | relations declared by languages | checks catalog, named, hosted and observation declarations | Builder |
| L4 | no benchmark pack read | the oracle lives in tools/benchmark; leaks.py, check-graph.py | Builder |
| M1 | new semantic relations fit | relations come through the catalog and `KindVocabularies`; no signature changes | Builder |
| M2 | no relation assumed parser-filled | validate reads declarations only | Builder |
| M3 | repository-wide answers reach rules | validate judges text only; nothing per file | Builder |
| M4 | a whole-program phase fits | nothing in validate's contract is per file | Builder |
| M5 | nothing semantic dropped | the report keeps relations, operators, steps | Builder |
| N1 | wall P1 | I8 uses actual CLI validate P1-wall in seconds | Integrator |
| N2 | CPU P2 | I8 uses actual CLI validate P2-cpu in CPU-seconds | Integrator |
| N3 | phase clocks | n/a: produces no phase clock (profiling.md §8.3) | n/a |
| N4 | start-up | n/a: start-up is sdk, cli, images (profiling.md §8.3) | n/a |
| N5 | warm and one edit | n/a (profiling.md §8.3) | n/a |
| N6 | CPU samples | `ryo_validate` in `P6-samples` >0 in both the crate bench and actual validate workload | Integrator |
| N7 | off-CPU | every point's clock row has `off_cpu_ns` | Integrator |
| N8 | call time | clock row per point: `calls cpu_ns self_cpu_ns wall_ns` | Integrator |
| N9 | latency | `p50_ns p90_ns p99_ns max_ns` per point | Integrator |
| N10 | thread utilisation | n/a: no workers (profiling.md §8.3) | n/a |
| N11 | start-up by crate | n/a: not on the zero-file start-up path (profiling.md §8.3) | n/a |
| N12 | instructions P13 | the `PRICE_BY_CRATE=1` loop: total <= +0.2%; same bound for crate only at >=1% reference share | Integrator |
| N13 | inclusive P14 | `ryo_validate` in `P14-inclusive`; counts rows carry `calls` | Integrator |
| N14 | cache misses | `ryo_validate` in `P15-cache-misses` | Integrator |
| N15 | branch misses | `ryo_validate` in `P16-branch-misses` | Integrator |
| N16 | hardware counters | cycles and IPC, or `unsupported` | Integrator |
| N17 | peak RSS | `P18-peak-rss` | Integrator |
| N18 | peak heap | `P19-peak-heap` | Integrator |
| N19 | heap at peak | `ryo_validate` in `P20-heap-at-peak` | Integrator |
| N20 | allocator calls | `ryo_validate` in crate bench P21-alloc-calls, allocs at each point in I11; I10 G3 +0.5% | Integrator |
| N21 | allocated bytes | `ryo_validate` in `P22-alloc-bytes` | Integrator |
| N22 | allocations independent of N | n/a: once per query, not per file (profiling.md §8.3) | n/a |
| N23 | cell crossings | n/a: touches no cell (profiling.md §8.3) | n/a |
| N24 | retained bytes | n/a: execute's and the store's (profiling.md §8.3) | n/a |
| N25 | page faults | crate profile reports minor and major faults | Integrator |
| N26 | context switches | crate profile reports switches | Integrator |
| N27 | migrations | crate profile reports migrations | Integrator |
| N28 | syscalls | `ryo_validate` in `P29-syscalls` | Integrator |
| N29 | file bytes | `ryo_validate` in `P30-io-bytes`, 0 (no I/O) | Integrator |
| N30 | kept-store size | n/a: the cache's (profiling.md §8.3) | n/a |
| N31 | session counters | n/a: feeds no session counter (profiling.md §8.3) | n/a |
| N32 | node counters | n/a: counts no node runs (profiling.md §8.3) | n/a |
| N33 | rows in and out | counts rows carry `rows_in`, `rows_out` zero; P34 n, steps measure plan size | Integrator |
| N34 | outcomes | `valid`, `refused`, `uncompilable`, `unknown_kind` at `validate.validate`, constants in constants.rs, selected in types.rs | Builder + Integrator |
| N35 | growth | bench at N and 4N with the three measures | Integrator |
| N36 | micro-bench | `[[bench]] performance` through `new` with a bench-local no-op Instruments mock | Builder |
| N37 | rule compile times | n/a: compiles no rules (profiling.md §8.3) | n/a |
| N38 | binary size | `ryo_validate` in build P39-binary-bytes for every linked image | Integrator |
| N39 | compile time | `ryo_validate` in build P40-compile-s for its compile unit | Integrator |
| N40 | tool: clock | clock row per point in the metered run; none with `InstrumentsOff` | Integrator |
| N41 | tool: allocations | allocations row per point | Integrator |
| N42 | tool: counts | counts row per point; `validate_enters_every_point` | Integrator |
| N43 | tool: trace | trace span per point | Integrator |
| N44 | tool: instructions | Callgrind at the points holds only them | Integrator |
| N45 | tool: samples | point markers in a perf run | Integrator |
| N46 | tool: heap | heap row per point | Integrator |
| N47 | tool: hardware | hardware row per point, or `unsupported` | Integrator |
| N48 | tool: run counters | n/a: validate feeds no build-139 run counter; the product passes `InstrumentsOff` | n/a |
| N49 | the kit in every service | `ValidateUseCaseImpl::new` takes `I`; `ryoql(C, I)`, `plan(L, I)` take the kit and measure their methods | Builder |
| N50 | typed points | `ValidatePoint` in validate/types.rs with `From<ValidatePoint> for PointName` | Builder |
| N51 | no point in a per-element loop | NOT MEASURED AT A POINT of item 6 | Builder |
| N52 | swappable parts injected | SWAPPABLE PARTS of item 6 (spec.md section 9) | Builder |
| N53 | only edges pick tools | `profiling.py static inbound/validate` prints nothing | Builder |
| N54 | zero cost off | product and gate images pass `InstrumentsOff`; I9 and I12 require G1, G4–G6 | Integrator |
| N55 | per-step landing-gate line | n/a: no per-step point | n/a |
| N56 | PROFILE item complete | item 6; `profiling.py static inbound/validate` prints nothing | Builder |
| N57 | IMPORTS name instrumentation | sheet IMPORTS and MAY IMPORT name `instrumentation` | Builder |
| N58 | no withdrawn profiling design | none on the listing | Builder |
| N59 | crate in every per-crate measure | I7/I8/I11 verify raw receipts, full keys, units, targets, positive samples, zero I/O and every point | Integrator |

118 lines. Each row identifies its evidence or the reason it is outside validate’s scope.

## 5. Done when

Run shell blocks in Bash. Set C to the contracts directory in item 1 and S to
/workspaces/ryo-poc-evidence/next/build/one-engine/scripts. Use the integration checkout root for B5, tools manifests
and Tastemaker. Run package commands from the rebuilt crates/ryo workspace or the builder’s isolated workspace.
For pricing, set TAG to the paired three-pass trace tag from gate-nocopy.md section 8.1.

9. DONE WHEN:

Run the public API diff on validate. B1 also compiles its private tests.

Put a compile_fail,E0603 doctest on ValidateRequest that imports the private ValidatePoint.
Put one compile_fail,E0603 doctest on each public factory. Each imports its private adapter by the full module
path in api.txt. These verify the visibility of all three paths against the real crate.

### Builder checks on the actual crate PR head

Apply the [crate PR landing gate](../../BUILD.md#22-landing-a-crate-pr). Compile and test the real package and its
affected migrated consumers before stacking dependent work. Keep generated-interface fit probes separate.

| ID | Proves | Command | Passes when |
|---|---|---|---|
| B1 | the crate compiles with every warning as an error | `RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-validate --all-targets --all-features --offline` | exits 0 with no warning |
| B2 | the public interface equals api.txt | see B2 below | prints nothing and exits 0 |
| B3 | clippy is clean | `cargo clippy -p idiomatic-sh-ryo-validate --all-targets --all-features --offline -- -D warnings` | exits 0 with no warning |
| B4 | adapter visibility and test compilation | see B4 below | exit 0, all three private-path doctests pass, every private test target compiles; I1 runs the joined bodies |
| B5 | source contains none of the three retired names below (flags and globals: manifest, DI and source review) | see B5 below | prints nothing |
| B6 | the PROFILE item and the listing agree | `python3 $C/checks/profiling.py static inbound/validate` | prints nothing |

```bash
# B2: the public interface equals api.txt.
cargo public-api -p idiomatic-sh-ryo-validate -sss > /tmp/ryo_validate.api && python3 $C/checks/listing-diff.py ryo_validate /tmp/ryo_validate.api
# B4: compile private tests and require the three private-path doctests.
cargo test -p idiomatic-sh-ryo-validate --tests --no-run &&
cargo test -p idiomatic-sh-ryo-validate --doc
# B5: source contains none of the three retired names below (flags and globals: manifest, DI and source review).
if git grep -n 'typecheck_kinds\|QueryLanguagePort\|ryo_core' -- crates/ryo/crates/inbound/idiomatic-sh-ryo-validate; then exit 1; else test "$?" = 1; fi
```

### Integrator checks (bead .26, when the crate joins the integration branch; not yours)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| I1 | every tests.tsv test passes against the real crates | `cargo test -p idiomatic-sh-ryo-validate` | passes the 11 tests by name (validate_reports_each_verdict, succeeds, refuses, fails, no_language_linked_asks_no_kind, each_collaborator_is_crossed_once_per_request, check_adapter_forwards_request_and_attribution, front_refusal_skips_judge, judge_adapter_forwards_verdict, judge_refusal_skips_summary, validate_enters_every_point), 0 ignored |
| I2 | front refusal stops before judge | `cargo test -p idiomatic-sh-ryo-validate front_refusal_skips_judge` | one test passes, zero failures |
| I3 | judge refusal stops before summary | `cargo test -p idiomatic-sh-ryo-validate judge_refusal_skips_summary` | one test passes, zero failures |
| I4 | the crate depends on exactly its listed crates | `cargo tree -p idiomatic-sh-ryo-validate -e normal --depth 1 --prefix none` | lists idiomatic-sh-ryo-validate itself, then exactly table, relations, operators, ryoql, plan, language, measure and thiserror, nothing else |
| I5 | Tastemaker passes on the crate | `(cd crates/ryo && ../../target/release/tm check)` | exits 0 with no finding under crates/inbound/idiomatic-sh-ryo-validate |
| I6 | the crate bench runs at N and 4N | see I6 below | exits 0 and prints the three growth measures for each bench; integrator checks the performance/validate operation lock as in item 7 |
| I7 | the crate appears in every per-crate measure | see I7 below | exits 0, four by-crate.json files with raw captures in the named directories |
| I8 | validate measurements and original receipts | see I8 below | exits 0, no diagnostics; positive attributed samples and exactly zero read and written bytes |
| I9 | instructions within +0.2% of build 139 (gate G1) | see I9 below | total <= +0.2% on all five workloads; crate <= +0.2% when its reference share is >=1%, otherwise total alone |
| I10 | allocator calls within +0.5% of build 139 (gate G3) | see I10 below | exits 0, five measured MALLOC rows within +0.5%, zero breaches |
| I11 | every conditional validate point under real tools | see I11 below | exits 0, all four verdicts, six points, all required tool rows and raw captures |
| I12 | G2 and G4–G6 joined gates | see I12 below | exits 0, four unique receipts with status 0 for the priced revision |

```bash
# I6: use the matched bench manifests identified by the integrator.
for manifest in "${REFERENCE_MANIFEST:?}" "${CANDIDATE_MANIFEST:?}"; do
  cargo bench --manifest-path "$manifest" -p idiomatic-sh-ryo-validate --bench performance \
    -- --sample-count 3 || exit 1
done
# I7: collect each role after the benchmark tools and images join.
benchmark-collector build-profile --out /tmp/validate-build &&
benchmark-collector profile crate:ryo_validate --by-crate --observers all --out /tmp/validate-bench &&
benchmark-collector profile image:ryo query-validate --by-crate --observers all --out /tmp/validate-work &&
benchmark-collector profile image:vec zero-file --by-crate --observers all --out /tmp/validate-zero
# I8: validate the original receipts, rejecting missing components and zero samples.
python3 "$C/benchmarks/verify.py" matrix-set /tmp/validate-build /tmp/validate-bench /tmp/validate-work \
  /tmp/validate-zero ryo_validate &&
jq -e '.target == "image:ryo" and .workload == "query-validate" and
       (.kinds["P6-samples"].ryo_validate.value > 0) and
       (.kinds["P30-io-bytes"].ryo_validate.components == {"read":0,"written":0})' \
  /tmp/validate-work/by-crate.json >/dev/null &&
jq -e '.kinds["P6-samples"].ryo_validate.value > 0' /tmp/validate-bench/by-crate.json >/dev/null
# I9: require a successful measured price for all five workloads.
bash -s -- "$S" "$TAG" <<'PRICE'
  S=$1
  TAG=$2
  bad=0
  for p in fastapi dagster hono ripgrep root; do
    log=$(mktemp) || exit 1
    PRICE_BY_CRATE=1 MECH_PROJECT="$p" python3 "$S/price-root-split.py" "$TAG" >"$log" || bad=1
    cat "$log"
    grep -Eq "^TOTAL b139=[1-9][0-9]* new=[1-9][0-9]* delta=" "$log" || bad=1
    if grep -Eq 'BREACH| OVER|CRATES FAIL' "$log"; then bad=1; fi
  done
  exit "$bad"
PRICE
# I10: require a successful measured price for all five workloads.
bash -s -- "$S" "$TAG" <<'PRICE'
  S=$1
  TAG=$2
  bad=0
  for p in fastapi dagster hono ripgrep root; do
    log=$(mktemp) || exit 1
    python3 "$S/price-malloc-calls.py" "$TAG" "$p" >"$log" || bad=1
    cat "$log"
    grep -Eq "^MALLOC $p b139=[1-9][0-9]* new=[1-9][0-9]* delta=" "$log" || bad=1
    if grep -Eq 'BREACH| OVER|CRATES FAIL' "$log"; then bad=1; fi
  done
  exit "$bad"
PRICE
# I11: capture original CLI and profiler outputs for four query verdicts.
python3 "$C/inbound/validate/point-evidence.py" /tmp/validate-points \
  "$RYO_BIN" "$PROFILER_BIN" "$ALLOC_PROFILER_BIN"
# I12: check exact release and parity receipts after the joined gate.
awk -F '\t' -v rev="$(git rev-parse HEAD)" '$1 ~ /^G[2456]$/ {
  if ($2 != "0" || $3 != rev || seen[$1]++) bad=1
} END {exit (bad || length(seen) != 4)}' "$OUTDIR/nocopy.tsv"
```

I11 runs from the joined checkout on CPU 4. Bind RYO_BIN, PROFILER_BIN and ALLOC_PROFILER_BIN to the release
ryo, ryo-profile and ryo-profile-alloc executables. Use a fresh capture directory. All six arms run the same 512 prefix
statements per query. The command drives
success, syntax refusal, plan failure and unknown kind once each. Expect Validate/Kinds/Check four times, Judge three
times and Locate/Summary once each. At Validate require one of each named outcome. Capture the five-tool combined kit,
finalized trace, isolated allocation and heap processes, controlled Callgrind regions and perf with its child-owned FIFO.
For each entered point and emitting tool require a unique row, positive calls, zero validate row counts, clock
CPU/self CPU/wall/off-CPU and p50/p90/p99/max, allocations and bytes, live blocks and bytes, matched trace B/E,
positive collected Ir, matched enable/disable and positive raw samples. Require hardware counters or the raw host
refusal.
Compare emitted tuples, counters and artifacts to profiling.md section 9.2; any missing evidence fails I11.

Run I6 on both reference and candidate manifests with identical scripted inputs, one worker and fixed N/4N.
Compare both absolute rates and growth against the three performance/validate lock entries. Run I7 into fresh
directories. Use the real query/validate benchmark text from build 139, validated through the CLI on each repetition.
For each image linking validate, match its positive P39 size to the linked artifact. Match positive P40 time to the
actual compile unit. Check raw receipts for every applicable component in profiling.md sections 8.2–8.3, including
per-method inclusive instructions and calls, allocation counts/bytes and syscall-kind counts. A missing, duplicate,
misattributed or zero-sample receipt fails acceptance even if the matrix command exits zero.

For I2/I3, verify the named tests actually run. For I5 inspect the concrete call sites not reached by factory-calls;
require SDK and CLI compositions and test and tool mains only. Require the use-case-methods and factory-calls rules
at their actual placements to pass. The joined gate also requires all BUILD.md section 2 G4–G6 symbol, feature,
dependency, install and profiler controls. Use the G4–G6 command blocks in benchmarks/brief.md, with the exact
joined checkout and positive controls, before accepting the off composition.

Use the candidate gate output directory as OUTDIR. I12 requires one matching passing receipt per gate for HEAD.

## 6. If the work order is wrong

1. Stop on that item only.
2. Write the exact fix (file, line, replacement text) in `build-notes.md` beside this brief.
3. Carry on with the rest. The PM folds the fix into the contracts; never edit them yourself.

## 7. Do not

10. DO NOT:

| Rule |
|---|
| add a public item or a file not on the sheet; remove no contract |
| lower, check or judge anything in this crate; keep state between calls |
| change the `ValidateUseCase` trait |
| import an application crate, another inbound crate, the store or table data; use ShapeColumn and ColumnName for schema vocabulary |
| use `Option` in a public signature, a bare primitive, an allow or expect attribute, or an allow list |
| add a Cargo feature, an environment read, a mode argument or a cfg switch |
| skip, ignore or record as known a failing test |
| edit any other crate, a workspace manifest or lock, Tastemaker code, CI, `main` or a contracts page (fixes go in build-notes.md) |
| `rm` with a glob |
