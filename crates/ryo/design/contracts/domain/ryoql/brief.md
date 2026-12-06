# Build ryoql

BEAD: ryo-fmx3.1.13.23.5.9            WORKTREE: /workspaces/ryo-build/ryoql
BRANCH: claude/ryo-tree-ryoql            PR BASE: claude/ryo-tree-operators
CRATE: crates/ryo/crates/domain/idiomatic-sh-ryo-ryoql  (library ryo_ryoql)

C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts (the evidence repository).

ryoql reads RyoQL, the language rules are written in. It turns query text into a checked program, or into a refusal a
person can read, placed in the text. It runs the front checks: syntax, names, links, declarations, parameter types.
It does not lower to a plan and does not run the checks that need an input's columns; `plan` does both.
Its callers: programs' load calls `Parse` (the lint path); validate and the SDK's `query run` call `Check`.

At this crate's migration, the [package spec and path crosswalk](spec.md) and
[BUILD §2.1](../../BUILD.md#21-domain-package-test-acceptance) supplies the
destination layout and Cargo commands for package-level contract, allocation and replay suites. Carry the
named tests, budgets and native harnesses below into the updated inventory. The
[domain test suites](../../PATTERN.md#domain-test-suites) define the support roles and fixture manifests.

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.5.9 | this build (the BEAD line above) | open |
| ryo-fmx3.1.13.23.4.171.10 | the spec this build follows (spec.md section 0) | open |
| none yet | any follow-up found while building (one per item in build-notes.md) | none |

## 1. Inputs

| File | What it gives you |
|---|---|
| C/domain/ryoql/spec.md | what the crate is: contract, requirements, behaviour |
| C/domain/ryoql/api.txt | the exact public interface your built crate must equal: 269 lines above `# NO LONGER PUBLIC` (248 USE CASES, 5 PORTS, 16 FACTORIES) |
| C/domain/ryoql/moves.tsv | every file or range to move, from where, and how it changes (276 rows) |
| C/domain/ryoql/tests.tsv | every test that must pass (66 rows) |
| C/domain/ryoql/sheet.md | the evidence: sections 5p (domain pattern), 5a (`Check`), 5b (`Parse`), 5h (review additions), 5t (Files, and the drafted rule `lint-path-never-checks`), 7 (perf gains), 8 (benchmarks), 9 (checks), Profiling, Reconciled with other crates |
| C/domain/plan/spec.md | the one lowering: what ryoql keeps and what goes to plan |
| C/BUILD.md | the shared rules, the stubs (section 3 step 3), the lint settings, the PR stack |

Your dependencies are the generated stubs (BUILD.md section 3 step 3):

1. `git -C /workspaces/idiomatic-public-benchmark show 2a207464c:crates/ryo/Cargo.lock > <scratch>/Cargo.lock`
2. `STUB_LOCK=<scratch>/Cargo.lock python3 $C/checks/stub-workspace.py C <out>`
3. Use a standalone workspace with absolute paths into `<out>`, the pinned lock, build 139 toolchain and workspace
   Rust and Clippy lint tables inherited by the package. Resolve offline. Use local test doubles for injected traits.
   Build the production library with `cargo check -p idiomatic-sh-ryo-ryoql --lib`.

## 2. Success criteria

| ID | Criterion | Pass | Command | Who |
|---|---|---|---|---|
| S1 | compiles clean | exits 0, no warning | `RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-ryoql --all-targets --all-features --offline` | Builder |
| S2 | public interface equals api.txt | prints nothing (269 listing lines) | `cargo public-api` + `checks/listing-diff.py ryo_ryoql` | Builder |
| S3 | tests.tsv checks | 61 crate-local rows by cargo test, one RyoQL dependency rule, four retired | I1, I6 | Builder and integrator |
| S4 | checklist A to N | every line PASS or n/a with its reason | section 4 | Builder, Integrator |
| S5 | workload findings identical to build 139 | all twelve workloads equal | I10 in section 5 | Integrator, at join |
| S6 | front answers unchanged | ten private CheckService refusal cases match expected text and location (tests.tsv row 33) | I5 in section 5 | Integrator, at join |
| S7 | G1 instructions, this crate | no more than +0.2% against build 139 on fastapi, dagster, hono, ripgrep, root (judged alone when at least 1% of build 139's total; else inside the total) (gate-nocopy.md REQ-NOCOPY-01, G1) | `PRICE_BY_CRATE=1 price-root-split.py`, `CRATE ryo_ryoql` line | Integrator, at join |
| S8 | G1 instructions, program total | no more than +0.2% against build 139 on the same five workloads (gate-nocopy.md REQ-NOCOPY-01, G1) | the same run, `TOTAL` line | Integrator, at join |
| S9 | G3 allocator calls | no workload more than build 139's count +0.5% (gate-nocopy.md REQ-NOCOPY-03, G3) | `price-malloc-calls.py` | Integrator, at join |
| S10 | G2 peak memory | no workload worse than build 139 beyond its noise floor (gate-nocopy.md REQ-NOCOPY-02, G2) | `window-nine.sh` cold | Integrator (gate .27) |
| S11 | G4 holds | 0 `Crossings`, `CountingStore`, `dhat` symbols (gate-nocopy.md REQ-NOCOPY-04, G4) | `nm` over tm, vec, vec_ts, vec_rust | Integrator (gate .27) |
| S12 | start-up: dagster, Django, pandas, fastapi | fresh candidate median ≤ matched fresh reference median × (1 + fresh per-cell floor) | zero-file start-up, I9 gate-compare.py | Integrator, at join |
| S13 | start-up: hono, vite | fresh candidate median ≤ matched fresh reference median × (1 + fresh per-cell floor) | the same | Integrator, at join |
| S14 | start-up: ripgrep, clap | fresh candidate median ≤ matched fresh reference median × (1 + fresh per-cell floor) | the same | Integrator, at join |
| S15 | bar-cell rule, every cell | no cell worse than build 139 beyond that cell's measured noise floor: build 139 re-measured in the same window, medians of three passes, the floor from fresh reference self-pairs, never "+0.5%" (gate-outcome.md:41-53) | the start-up window and the gate | Integrator, at join and gate |
| S16 | per-step landing gate | n/a: this crate has no per-step point | none | none |
| S17 | expected improvement | each module parsed once per load (perf row 8), part of the start-up cells: lint admits once from the start (upgrades section 3); no listing line of this crate changes for it | the start-up cells | Integrator, at join |
| S18 | crate bench | prints `ns-per-element`, `ns-per-element-4n`, `growth-percent` for `parse`, `check`, `syntax` | the bench line of step 6 | Integrator, after .25 joins |
| S19 | crate profile | by-crate.json written; no `MISSING` line | `benchmark-collector profile crate:ryo_ryoql --by-crate` + `profiling.py outputs` | Integrator, after .25 joins |

## 3. Steps

1. CREATE THE CRATE
   Cargo.toml (moves.tsv rows 1 and 29; description "RyoQL text to a checked program or a located refusal"):

   ```text
   [dependencies]       ryo_table, ryo_relations, ryo_operators, ryo_measure (package idiomatic-sh-ryo-{table,relations,operators,measure});
                        winnow =0.7.15, thiserror =2.0.20 (build 139's versions; no front file uses hashbrown)
   [dev-dependencies]   cucumber =0.23.0, tokio =1.53.1 (macros, rt), cargo_metadata =0.23.1 (tests/bdd.rs); divan =0.1.21 (bench); dhat = "=0.3.3" (allocation test)
   [[test]] bdd, harness = false        [[bench]] performance, path benches/performance.rs, harness = false
   ```

   Local tests and fit.rs mock Instruments, Catalog and OperatorCatalog. Test all three RyoQL services directly using
   private cases.
   No Cargo features. No regex-automata, regex-syntax, ryo_language, ryo_matching, ryo_values (they leave with the older
   lowering): not ryo_language (RenderContext goes with rendering), not matching (names_kind is operators' Compare), not
   values, not plan.
   The src tree (sheet 5t "Files"; every `<dir>.rs` holds `mod` lines only):

   ```text
   idiomatic-sh-ryo-ryoql/
   ├── Cargo.toml                        # the manifest of step 1: exact dependencies, no Cargo features
   ├── README.md                         # what ryoql owns: the syntax, the parse and the front checks
   ├── LICENSE                           # the crate's licence, as main's
   ├── benches/                          # benchmarks only; never built into the product
   │   └── performance.rs                # divan bench of `parse`, `check`, `syntax` at N and 4N (harness = false)
   ├── tests/                            # the crate's integration tests
   │   ├── bdd.rs                        # runs the features; declares `#[path = "check/acceptance.rs"] mod check;`
   │   ├── check/                        # the check features, run by tests/bdd.rs
   │   │   ├── acceptance.rs             # the steps of the two typecheck scenarios, restated against `Check`
   │   │   └── acceptance.feature        # the two typecheck scenarios
   │   ├── allocations.rs                # isolated borrowed constructor allocation check
   │   └── points.rs                     # `ryoql_enters_every_point` over a local instruments mock
   └── src/                              # the crate's code, laid out by concept
       ├── lib.rs                        # the three concept mod lines and the flat `pub use` of every listed item
       ├── cases.rs                      # the private case-table runner for unit tests, shared by the crate's row tables
       ├── syntax.rs                     # mod lines of the syntax concept
       ├── syntax/                       # RyoQL text to a written program: the port and its adapter
       │   ├── interface.rs              # `Syntax`, the port ParseService and CheckService need
       │   ├── service.rs                # `SyntaxService<E>`, `SyntaxEnv`, impl Syntax; `identity_of`, `identified` (private)
       │   ├── service_test.rs           # private module declarations and parser tests
       │   ├── service_test/scenarios.rs  # mod lines only
       │   ├── service_test/scenarios/test.rs  # 24 scenario rows and both runners
       │   ├── service_test/scenarios/fixtures.rs  # AST and fragment predicates
       │   ├── service_test/grammar.rs  # mod lines only
       │   ├── service_test/grammar/test.rs  # parser and token coverage
       │   ├── service_test/test.rs     # private tests of SyntaxService
       │   ├── constants.rs              # lexical constants; cfg(test) GrammarLine and GRAMMAR, for grammar-lists-every-parser
       │   ├── types.rs                  # the written program's shared types (QuerySpan, ByteOffset, QueryText, QueryView,
       │   │                             # QueryOrigin, QueryTraceSite, Attribution, CatalogContent,
       │   │                             # ParameterDeclaration, ParameterType, ...); CatalogSource; private BareWord, QuerySpelling
       │   ├── byte_offset/value.rs  # query byte position
       │   ├── query_view/value.rs  # borrowed query text
       │   ├── step_identity/value.rs  # assigned step identity
       │   ├── errors.rs                 # `SyntaxError`
       │   ├── ryo_ql_query.rs           # mod lines of the value
       │   ├── ryo_ql_query/{value.rs, value_test.rs, errors.rs}   # `RyoQlQuery`, its tests, `QueryBundleError`
       │   ├── query_module_catalog.rs   # mod lines of the value
       │   ├── query_module_catalog/{value.rs, value_test.rs}       # `QueryModuleCatalog` and its tests
       │   ├── query_module_source.rs    # mod lines of the value
       │   ├── query_module_source/{value.rs, value_test.rs}        # `QueryModuleSource` and its tests
       │   ├── query_source_id.rs        # mod lines of the value
       │   ├── query_source_id/{value.rs, value_test.rs}            # `QuerySourceId` and its tests
       │   ├── query_trace.rs            # mod lines of the value
       │   └── query_trace/{value.rs, value_test.rs}                # `QueryTrace` and its tests
       ├── parse.rs                      # mod lines of the parse concept
       ├── parse/                        # the lint path's front end
       │   ├── interface.rs              # `Parse`
       │   ├── service.rs                # `ParseService<S, I>`, impl<S: Syntax, I: Instruments> Parse
       │   ├── service_test.rs           # `parse_rules_and_modules`, `parse_through_fixture`
       │   ├── types.rs                  # RuleProgram, RuleText, UnreadFragment (+ Display), UnreadQuery, RyoqlPoint
       │   │                             # (+ From for PointName)
       │   ├── service_test/fixtures.rs    # local counting Syntax mock
       │   ├── service_test/test.rs     # private tests of ParseService
       │   ├── parsed_modules.rs         # mod lines of the value
       │   ├── parsed_modules/{value.rs, value_test.rs}             # `ParsedModules` and its tests
       │   ├── shared_program.rs         # mod lines of the value
       │   └── shared_program/{value.rs, value_test.rs}             # `SharedProgram` and its tests
       ├── check.rs                      # mod lines of the check concept
       ├── check/                        # the front checks validate and `query run` call
       │   ├── interface.rs              # `Check`
       │   ├── service.rs                # `CheckService<E>`, `CheckEnv`, impl Check (the nine front concepts below)
       │   ├── service_test.rs           # the restated refusal rows, `check_through_fixtures`
       │   ├── service_test/test.rs     # private tests of CheckService
       │   ├── types.rs                  # QueryRequest, CheckedQuery, BoundObservationInput, ObservationBindingName,
       │   │                             # ObservationColumn, ObservationName, PlanParameter, RefusedKind, RefusalMessage,
       │   │                             # RefusedQuery (+ From<CheckError>)
       │   ├── refusal_message/value.rs  # refusal text and its conversions
       │   └── errors.rs                 # `CheckError`
       │                                 # the crate-private sibling concepts below: interface.rs one `pub(crate)` trait whose
       │                                 # methods are the tip module's `pub(crate)` entry functions; service.rs its
       │                                 # `<Dir>Service` preserves the module's effect order
       ├── binding.rs, binding/{interface.rs, service.rs, service_test.rs, types.rs}                   # names and links
       ├── checking.rs, checking/{interface.rs, service.rs, service_test.rs, types.rs, constants.rs}   # the front checks
       ├── expanding.rs, expanding/{interface.rs, service.rs, service_test.rs, constants.rs}           # import expansion
       ├── linking.rs, linking/{interface.rs, service.rs, service_test.rs, errors.rs}                  # module linking
       ├── observation_inputs.rs, observation_inputs/{interface.rs, service.rs, service_test.rs, errors.rs}  # observe inputs
       ├── remapping.rs, remapping/{interface.rs, service.rs, service_test.rs, types.rs, constants.rs} # name remapping
       ├── rooting.rs, rooting/{interface.rs, service.rs, service_test.rs}                             # the root's frame
       ├── validation.rs, validation/{interface.rs, service.rs, service_test.rs, types.rs, errors.rs}  # declarations
       ├── operation_shapes.rs, operation_shapes/{interface.rs, service.rs, constants.rs, types.rs, service_test.rs}              # what an operation looks like
       ├── program_text.rs, program_text/{interface.rs, service.rs}      # the parser's first part (whole programs)
       ├── program_line.rs, program_line/{interface.rs, service.rs}      # the parser's second part (lines and steps)
       ├── conditions.rs, conditions/{interface.rs, service.rs}          # the parser's third part (conditions)
       ├── program.rs, program/types.rs                                  # the written program vocabulary, exported via syntax::types and crate root
       ├── query_syntax.rs, query_syntax/types.rs                        # the query syntax vocabulary, exported via syntax::types and crate root
       └── query_tokens.rs, query_tokens/{types.rs, constants.rs}        # the token vocabulary, exported via syntax::types and crate root
   ```

Binding borrows the source, trace, preceding steps, inherited inputs and parameters, and root declarations.
Expansion borrows the fragment and import indexes and threads mutable identity, origins, step origins and contracts
through recursive calls. Bind arguments first, assign replacement identities, then remap steps in written order.
Record each origin before descending. Expose only the nested result to the caller and append contracts in source order.

   No file over the length rule; no catch-all names.

2. MOVE THE CODE (moves.tsv, 276 rows)
   Counts: 111 rewritten (33 of them new files, source `-`), 21 signature, 5 path-only, 139 left-behind = 276.
   All sources at 2a207464c. Q = crates/ryo/crates/query_language, V = crates/ryo/crates/values/src/domain,
   K = crates/ryo/crates/sdk/src, X = crates/ryo/crates/executor/src. Move with `git mv`; remove left-behind files
      from their source.

   | Destination | Rows | Source -> destination | Kind | What changes |
   |---|---|---|---|---|
   | Cargo.toml, lib.rs, every `<dir>.rs` | 5 | new + Q/Cargo.toml, Q/src/lib.rs | rewritten (3 new) | deps as step 1; lib.rs: three concept mod lines, flat `pub use`; `pub mod domain` closes; module files hold mod lines only |
   | README.md, LICENSE, benches/, cases.rs | 4 | Q/README.md, Q/LICENSE, Q/benches/performance.rs, Q/src/cases.rs:1-141 | 3 rewritten, 1 path-only | README says what ryoql owns (syntax, parse, front checks); the bench registers fixture workloads; private cases and macros use cfg(test) |
   | syntax/ | 38 | Q/src/outbound/syntax/{interface, errors, fixtures, fixtures/contract, fixtures/fake}.rs; adapters/winnow/{adapter.rs:1-177, adapter_test, constants}.rs; V/program/{errors, service:1-104, service:105-122, service_test}.rs; V/query_tokens/types.rs:1-98, :221-230; V/query_bindings/types.rs:57-74; V/plan_parts/types.rs:6-7; K/domain/query/{types.rs, errors.rs}; K/resources/query/validate/schemas.rs:24,29-128; new value tests | 31 rewritten (7 new), 6 signature, 1 path-only | `SyntaxPort` -> `Syntax` (read, read_bundle, read_fragment, read_root); the winnow parsers become `SyntaxService<E: SyntaxEnv>` (the kit through E; the parser looks no operator up, as build 139's); `grammar()` and its contract case dropped; ProgramError -> QueryBundleError; QueryBundle -> RyoQlQuery (fields private, both standalone conversions, `with_modules`, `modules()`, Display; `AsRef<str>` goes); QueryModuleSource, QueryModuleCatalog (`try_new`, `content()`, Eq), QuerySourceId (Arc behind a private field, From<QueryView>, Display), QueryTrace (Arc behind a private field, `sites()`); `identity_of`/`identified` crate-private beside SyntaxService; the SDK's copies of ByteOffset, QuerySpan, QueryOrigin, QueryTraceSite fold into one definition; adapter_test L719 module path becomes the neutral `pack/suppress` path (checks/leaks.py) |
   | parse/ | 12 | X/lower.rs:26-53, X/check_session/query.rs:83-97, Q/src/domain/plan_lowering/types.rs:137-161, V/program/types.rs:129-132; Q/src/outbound/syntax/fixtures/fake_test.rs; new interface, private tests and mock, SharedProgram | 10 rewritten (7 new), 2 signature | the rule loop becomes `ParseService::rules` (order kept, an unread rule is `RuleProgram::Unread`; the dead fragment loop and its println go); `parse_modules` becomes `ParseService::modules` (one unreadable module fails the catalog with `UnreadFragment`, "module {id}: {error}"); RuleProgram/UnreadQuery move here; ParsedModules is an Arc map behind a private field with `fragments()` |
   | check/ | 20 | Q/src/inbound/use_cases/typecheck/{interface.rs:1-9, :25-31; errors.rs:1-57,66-72; service.rs:1-30, :87-113; use_case.rs:1-51, :61-119, :130-133, :175-178; use_case_test.rs}; Q/src/domain/assembling/service.rs:44-52; Q/src/domain/kind_check/location.rs; V/program/types.rs:199-241; V/query_bindings/types.rs:48-56; V/query_requests/types.rs; V/observations/types.rs:8-24, :54-63; K/domain/observation/types.rs:1-19; new check/types.rs and check/service_test/test.rs | 12 rewritten (2 new), 8 signature | TypecheckUseCase -> `Check` (check, check_parsed, locate, summary); TypecheckUseCaseImpl -> `CheckService<E: CheckEnv>` (syntax, relations' and operators' catalogs, kit), no Arc<dyn>; the declared parameter types resolved after validation from the written `TypeName` (assembling:44-52), the first unknown refused unwrapped as `Invalid`, `CheckedQuery.parameters` filled in the same pass; TypecheckError -> CheckError (main's variants; messages `RefusalMessage`; no Catalog variant); `refused()` -> `impl From<CheckError> for RefusedQuery`, same bytes; `located` -> `Check::locate` answering `Attribution` (root steps placed too); `Display for RefusedQuery` (values program/types.rs:231-241 less the Catalog arm) and `Display for RefusalMessage`; the 9 front refusal rows restated |
   | the eight front concepts | 34 | Q/src/domain/{binding, checking, expanding, linking, observation_inputs, remapping, rooting, validation}/* | 34 rewritten (8 new interface.rs) | preserve lexical and expansion order as specified below in its concept's service.rs behind a new `pub(crate)` trait; service tests restated |
   | operation_shapes/ | 6 | Q/src/domain/syntax/constants.rs:1-7, :8-146, :219-283; Q/src/domain/syntax/{service,types,service_test}.rs; new interface | 6 rewritten (1 new) | what an operation looks like and what a program reads; built by CheckService, handed `&E::Catalog` and `&E::Operators` in place of `relation_named`, `name`, `operator_named`; `parameter_kind_named` read by `check` after validation |
   | program_text/, program_line/, conditions/ | 6 | adapter.rs:178-449, :450-797, :798-1160; new interfaces | 6 rewritten (3 new) | the parser's three parts, each its own private concept |
   | program/, query_syntax/, query_tokens/ | 5 | V/program/types.rs:1-128, :133-198; V/query_syntax/types.rs; V/query_tokens/types.rs:99-220,231-241; V/query_tokens/constants.rs | 4 signature, 1 path-only | the written vocabulary, every item public as api.txt lists it; StepSpelling keeps Display; text() borrows its spelling and From conversions take and return String; ParameterDeclaration.kind stays the written TypeName |
   | tests/ | 5 | Q/tests/bdd.rs; typecheck/acceptance.{rs, feature} | 4 rewritten, 1 signature | the 2 typecheck scenarios restated against `Check`, local point recorder and isolated constructor allocation test, run from tests/check/ under tests/bdd.rs; the describe feature dropped |
   | outside the crate | 2 | crates/ryo/docs/ryoql.md; crates/ryo/tastemaker/rules/relation-columns-by-name/** | 2 path-only | stay where they are, as they are |

   LEFT BEHIND (139 rows):

   | What | Rows | Why |
   |---|---|---|
   | The older lowering: every file of Q/src/domain/{assembling, calling, combining, comparing, idioms, iterating, joining, lowering, planning, refusing, rendering, reshaping, resolving, rewriting, selecting, spanning, substituting, traversing} | 62 | domain/plan/spec.md: one lowering, plan's. Their moved texts are domain/plan's rows (lowering/errors.rs 8-277, typecheck service.rs 31-86, selecting/service.rs 16-23 and 260-262, assembling 170-280 and constants, planning's scope_of, comparing::constants::article) |
   | V/{plans, written_rows, lineage} | 10 | deleted with the older lowering (plans/types.rs:374 was the edge to ryo_language) |
   | Q/src/outbound/catalog/** | 13 | CatalogPort, `catalog::language()`, Relations, CatalogError, CheckError::Catalog removed: check reads relations' `Catalog` (sheet 5p) |
   | describe: Q/src/inbound/use_cases/describe/** and V/descriptions/types.rs:180-202 | 9 | the describe concept and the grammar description are dropped |
   | Module files (nu-hex domain.rs, inbound.rs, outbound.rs, use_cases.rs, adapters.rs, winnow.rs; each moved module's `<dir>.rs`; V's module files) | 24 | no hex folders in a domain crate (PATTERN.md section 3); values dissolves |
   | V/observations/types.rs line gaps 25-36, 37-53, 64-74, 76-78, 80-82, 83-92, 94-101, 102-114, 116-123, 125-127 | 10 | PlanObservation and the kept store's layout words stay with their owners; ObservationProducer is plan's (domain/plan/api.txt:49), ObservationBinding lint's (inbound/lint/api.txt:74) |
   | typecheck/types.rs (`Checked`), use_case.rs:52-60 (`computed`), :120-129 (`lower_with_observations`, `Deferred`), interface.rs:10-24 (`typecheck`, `typecheck_kinds`) | 4 | the older lowering; the report goes to plan and inbound/validate (ryoql decision 2) |
   | Q/src/cases.rs:142-166 (`lowering_builder`) | 1 | the older lowering's Builder |
   | Q/src/outbound/syntax/factory.rs, fixtures/winnow.rs | 2 | `SyntaxService::new` replaces the factory (V67, no factory in a domain crate) |
   | X/lower.rs:21-24 (`PackTexts`) | 1 | rules handed as `&[&RuleText]`, the catalog as `&QueryModuleCatalog` (sheet 5b) |
   | V/query_bindings/types.rs:1-47 (ParameterBinding, BindingTable, BindingCell, RuleBindings) | 1 | no reader in the new crates |
   | V/plan_orders/types.rs (`OrderBound`); Q/src/domain/syntax/constants.rs:147-218, :284-291 (direction, bound and side words; three rendering constants) | 2 | read only by the older lowering; `dead_code = "deny"` |

   Not here either: the rest of plan_lowering/** and kind_check/service.rs are domain/plan's rows; typecheck/keeper.rs
      and
   use_case.rs:134-174 go to domain/plan and inbound/validate.

3. MATCH THE INTERFACE (api.txt, 269 lines)
   269 listing lines above NO LONGER PUBLIC, including 248 USE CASES, 5 PORTS and 16 FACTORIES.

   | Group | Items |
   |---|---|
   | Use cases | `Parse` (modules, rules), `Check` (check, check_parsed, locate, summary), each `Send + Sync` with private service tests |
   | Values a user makes | RyoQlQuery, QueryModuleCatalog, QueryModuleSource, QuerySourceId, QueryTrace, ParsedModules, SharedProgram |
   | Types | QueryRequest, CheckedQuery, QuerySummary, NamedRelationSchema, PlanParameter, RuleText, RuleProgram, UnreadFragment, UnreadQuery, Attribution, CheckError, SyntaxError, QueryBundleError, RefusedQuery (+ Display), RefusedKind, RefusalMessage (+ Display), the observation names, and the written program with every field and variant (WrittenProgram, FragmentProgram, LetStep, Expression, Select, Condition, ... as listed) |
   | Private points | `RyoqlPoint` (13 variants, parse/types.rs) and `impl From<RyoqlPoint> for ryo_measure::instruments::types::PointName` |
   | Port | `Syntax` (read, read_bundle, read_fragment, read_root) |
   | Factories (not a contract) | `SyntaxService<E>` + `new(E::Instruments)`, `SyntaxEnv { Instruments }`; `ParseService<S, I>` + `new(S, I)`; `CheckService<E>` + `new(E::Syntax, E::Catalog, E::Operators, E::Instruments)`, `CheckEnv { Syntax, Catalog, Operators, Instruments }` |

   Every moved vocabulary item (program, query_syntax, query_tokens) is public exactly as listed, with its fields and
      variants.
   Compare the public paths, re-exports, lifetime parameters and bounds to rustdoc. Check each listed derive
   with a compile witness, including Clone + Debug for UnreadFragment and Copy + Hash for ParameterType.
   Public bundle and parse access follows spec 5.4. BareWord, QuerySpelling, GRAMMAR and lexical helpers stay private.
   Export CatalogIdentity and its identity() producer. Omit Alias, FragmentText, describe,
   the old use-case names and the winnow factory.
   The fallible catalog adapter, Relations, CatalogError, CheckError::Catalog and Checked retire with their callers.
   Keep front concepts and parser internals crate-private. Keep all test code private.

4. WIRE ITS DEPENDENCIES
   a) Constructors:

   | Constructor / factory | What it is handed | Who calls it |
   |---|---|---|
   | `SyntaxService::<E>::new(E::Instruments)` where `E: SyntaxEnv` | the adapter (`ryo_measure::instruments::interface::Instruments`) | edges/sdk and edges/cli compositions (validate's too) |
   | `ParseService::new(S, I)`, `impl<S: Syntax, I: Instruments> Parse` | a `Syntax` (SyntaxService); the adapter | the same edges, handed to programs' load |
   | `CheckService::<E>::new(E::Syntax, E::Catalog, E::Operators, E::Instruments)` where `E: CheckEnv` | a `Syntax`; relations' catalog (`ryo_relations::Catalog + Send + Sync`); operators' catalog (`ryo_operators::OperatorCatalog + Send + Sync`); the adapter | the same edges, handed to inbound/validate and the SDK's `query run` |

   All generic, no `dyn`, no `Arc<dyn>`: callers hold each interface as a type parameter. `SyntaxEnv` and `CheckEnv`
      sit in
   their concept's service.rs (form B); `ParseService<S, I>` has no bound on the struct (form A).
   b) The crate must NEVER build or reach for: a factory (it calls none); a `Syntax`, operator catalog or relation
      catalog of
   its own (`catalog::language()` is gone); another crate's service; a store, scheduler or cache; a clock, allocator
      counter
   or tracing span; a measuring kit or tool; a global, static or singleton. Each comes through `new` (PATTERN.md
      section 7;
   `checks/check-di.py`, with no way around it). Only the nine front concepts' private services are built inside
      CheckService.
   c) NO CONFIG FLAGS: no Cargo features, environment reads, mode arguments or boolean algorithm switches.
   Keep unit-test helpers under cfg(test). Inject the parser through Syntax.
   d) Measuring: the services enter 13 points through the injected adapter; nothing inside a per-token loop. Default
   compositions (the product, every gate image) pass `ryo_measure::InstrumentsOff`.

5. WRITE THE TESTS (tests.tsv, 66 rows)
   (Row numbers below count the data rows of tests.tsv from 1, after the column header.)
   0 carried, 38 restated, 24 new, 4 dropped = 66 rows. The 73 judge cases belong to plan.

   | What it proves | Tests (tests.tsv row) | Kind |
   |---|---|---|
   | The front checks unchanged | binding (1), checking (2), expanding (3), linking (4), observation_inputs (5), remapping (6), rooting (7), validation (8), each `service_test::*` in its own concept | restated |
   | The grammar reads and refuses byte for byte | `domain::syntax::service_test::succeeds` (9, 5 rows); winnow `adapter_test::{succeeds, refuses}` (10, 24 rows) | restated |
   | SyntaxService parsing | Six direct parser cases (11) and a ParseService diagnostic test with its private mock (12) | restated |
   | Today's refusals, restated against `check` | typecheck `refuses` 9 front rows (15; `type_mismatch_is_refused` is plan's `judge` row); the 2 typecheck scenarios (16, tests/check/ under tests/bdd.rs); program's 5 rows on the values (17) | restated |
   | Declared types | `fragment_parameter_types_as_written` (18); `unknown_parameter_type_refused` (19, "no parameter type `set<>`", byte-identical) | new |
   | CheckedQuery carries the parse | `checked_query_source_and_hosted` (20); `checked_query_parameters` (21); `locate_rows` (22); `check_hands_on_the_parse` (23, no double parse); `refused_query_bytes` (24) | new |
   | Parse | `parse_rules_and_modules` (25); `parse_contract` with its planted bugs (26); `unread_fragment_text` (40) | new |
   | The values | `ryo_ql_query_rows` (27), `module_catalog_rows` (28), `module_source_rows` (29), `source_id_rows` (30), `parsed_modules_rows` (31), `shared_program_rows` (32), `query_trace_rows` (39) | new |
   | Driven through fakes | `check_through_fixtures` (36); `parse_through_fixture` (37); `check_contract` (38) | new |
   | Front answers byte-identical | front_refusal_rows (33) compares ten local requests with their expected refusals | new |
   | Tastemaker | domain-dependencies (35) | new |
   | Measuring | `ryoql_enters_every_point` (41, tests/points.rs, over the local instruments mock) asserts the captured names, balanced entries and outcomes locally | new |

   Also write: a test that `check` and `check_parsed` answer equal `CheckedQuery`s for one bundle (decision 6.4).
   The local suite exercises CheckService directly for front refusals.
   In tests/allocations.rs install dhat::Alloc as global allocator. Under dhat::Profiler::builder().testing().build()
   compare HeapStats::get().total_blocks deltas for standalone construction. Keep other allocations outside the window.
   Run `cargo clippy -p idiomatic-sh-ryo-ryoql --all-targets --all-features --locked -- -D warnings`.

6. PROFILE
   TAKES INSTRUMENTS: `SyntaxService::new`, `ParseService::new`, `CheckService::new`: each `I:
      ryo_measure::instruments::interface::Instruments` (generic, never dyn), or `E::Instruments` of its environment;
      the edge hands a clone of its adapter (`ryo_measure::InstrumentsOff` in the product and gate images)
   POINTS: `ryoql.parse.modules` (`ParseModules`, in ParseService::modules); `ryoql.parse.rules` (`ParseRules`, in
      ParseService::rules); `ryoql.syntax.read` (`SyntaxRead`); `ryoql.syntax.fragment` (`SyntaxFragment`);
      `ryoql.syntax.bundle` (`SyntaxBundle`); `ryoql.syntax.root` (`SyntaxRoot`) (the four in SyntaxService);
      `ryoql.check` (`Check`); `ryoql.check.parsed` (`CheckParsed`); `ryoql.check.link` (`CheckLink`);
      `ryoql.check.inputs` (`CheckInputs`); `ryoql.check.validate` (`CheckValidate`); `ryoql.check.locate` (`Locate`)
      and `ryoql.check.summary` (`CheckSummary`) in CheckService
   NOT MEASURED AT A POINT: each place below is per token; measured out of process by crate
      Grammar productions (lines, steps, expressions): none: per-token
      Operator word lookup in the front checks (`OperatorCatalog::find`): none: per call written
   SWAPPABLE PARTS: The parser (the winnow adapter behind `Syntax`) -> `ryo_ryoql::syntax::interface::Syntax`
      (api.txt:408)
   OWNS: P38 (shared with plan, programs)
   BENCH: benches/performance.rs (divan, harness = false) through the crate's public `new` with
      ryo_measure::instruments::service::off() and fixtures prepared before timing. Time each method separately at N and 4N.
      Parse::modules takes a supplied catalog; rules takes ordered rule texts. Check::check takes valid requests;
      check_parsed borrows shared parsed modules. locate receives the CheckedQuery and comparison word; summary
      receives a successfully judged CheckedQuery. Syntax::read takes standalone text; read_bundle takes a root
      and modules; read_fragment takes a module id and text; read_root takes the bundle. Exclude setup and judging.
      Divide elapsed ns by input count for each size and print both ns-per-element
      values and 100 * (normalized_4n / normalized_n - 1) as growth-percent.
   LANDING GATE: none (no per-step point)
   MAY IMPORT: table, relations, operators, measure (the injected adapter); external dev dependencies only; every one as
   package idiomatic-sh-ryo-<name>
   DONE WHEN: B4, I11, I18, I12, I14, I13, I15, I16

7. HOLD THE PERFORMANCE

   | Perf gain it carries (perf-gains.tsv row) | Where it lives in this crate | What in the interface it depends on |
   |---|---|---|
   | 40: Rust lowering replaces the Python chain (pack preparation 8.0-8.8 -> 0.093-0.095 CPU-s); parse in process into typed programs, no text plan | syntax/service.rs and the parser concepts | `Syntax::read`, `WrittenProgram` |
   | 8: pack lowered once per request (fastapi 888 -> 586 M instructions): modules once per catalog per round, rules once per load, each module read once | parse/service.rs | `Parse::modules`, `Parse::rules`, `Syntax::read_fragment` per source, `ParsedModules` shared behind its private field; lint groups rules by the catalog's Eq through `RyoQlQuery::modules` |
   | 1: one front end (start-up 341.3 -> 317.9 ms): ordinary lint admission only lowers | lint uses RefusalPort only for a lowering refusal eligible for validation | `Check` separate from `Parse`; Tastemaker `lint-path-never-checks` |
   | 45: 21 rules and one fragment rewritten as per-candidate checks (19.93 -> 15.00 CPU-s) | the grammar and the front checks, unchanged | `Syntax`, `Check`; the 22 texts pass `check` with the same answer |
   | 13 (upgrades section 4): parse outputs shared by workers | parse/shared_program, parse/parsed_modules, syntax/query_source_id | `SharedProgram`, `ParsedModules`, `QuerySourceId` are Send + Sync (Arc behind private fields; no Rc, RefCell, Cell) |
   | (not in the TSV) bdd9c5fc54: fragments read once each per pack | parse/service.rs | `read_fragment`, `ParsedModules` an Arc map |

   Row 10 is not this crate's: it is lint's and the cache's (inbound/lint, outbound/cache).
   Upgrades sections 2–4 set the caller contracts from the start. Plan lowers each compatible load once and reads
   producers by
   ordinal. Programs makes each rule’s plan at load. Execute groups each target by compatible load, including unclaimed.
   It seeds from that load’s Programs::symbols, binds the merged plan, prepares screens with the same mutable interner,
   then freezes before spreading jobs. Workers reuse separate FileBuffers per active plan across files.
   Lint admits once per call. Ryoql supplies shared parse products and checks a root against parsed modules.
   How each perf criterion is measured (all Integrator, section 5):

   | Criterion | Command | Workload |
   |---|---|---|
   | G1 crate and total | `PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 .../price-root-split.py <tag>` | fastapi, dagster, hono, ripgrep, root; `price-root-split.py`'s "lower" bucket is split into ryo_ryoql and ryo_plan (sheet 8) |
   | G3 | `python3 .../price-malloc-calls.py <tag> $p` | the same five, the same traces |
   | Start-up cells | builds/27-gate.txt collection plus I9 gate-compare.py | zero-file Python, TypeScript, Rust, build 139 in the same window |
   | Crate bench and profile | `cargo bench`, `benchmark-collector profile`, `profiling.py` | the crate's fixture queries at N and 4N |

   The benchmarks that prove it:

   | Benchmark | What it proves for this crate | Command | Pass | Builder or Integrator |
   |---|---|---|---|---|
   | The crate's own `benches/performance.rs` (divan) | `parse`, `check`, `syntax` grow linearly; Asymptote `performance/ryoql` lock entries | `cargo bench --manifest-path crates/ryo/Cargo.toml -p idiomatic-sh-ryo-ryoql --bench performance -- --sample-count 3` | exits 0, prints ns-per-element, ns-per-element-4n, growth-percent per bench | Integrator |
   | Linter parity (Ruff 12,770 of 13,167, Oxlint 2,644 of 2,687, Clippy 1,015 of 1,015) | the parse and the front checks keep every rule's answer (row 45's 22 texts included) | `ONE_PATH_IMAGES=/workspaces/idiomatic-target/ryoql-landing-images TIP_TREE=$(git rev-parse --show-toplevel) TIP_PYTHON_PACK=$(git rev-parse --show-toplevel)/crates/ryo/crates/languages/idiomatic-sh-ryo-python/benchmarks/linters/ruff python3 /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/three-scores.py gate$(git rev-parse --short=9 HEAD)` (benchmarks/brief.md step 8) | prints `SCORES ruff 12770 of 13167 \| oxlint 2644 of 2687 \| clippy 1015 of 1015` | Integrator (runs once benchmarks joins) |
   | Per-rule compile and case times (P38, `bench-verify`) | rule compile still measured: `compile-ms`, `max-case-ms`, `total-ms` (Asymptote 1,742, 1,745, 1,744 entries) through `verify_cases` (benchmarks/sheet.md:518-520) | the benchmarks crate's `benchmark-collector bench` line (benchmarks/brief.md step 8) | each exits 0 with build 139's PASS, FAIL, DEFERRED counts | Integrator |
   | 12-workload findings check | findings identical to build 139 | `bash /workspaces/ryo-poc-evidence/next/build/ports/short-check.sh $(git rev-parse HEAD)` | every step PASS, exit 0 | Integrator (from the first layer that builds an image, BUILD.md section 3 step 4) |
   | Front refusal cases | ten CheckService errors preserve text and location | I5 in section 5 | one test passes | Integrator |
   | Zero-file startup in the joined gate | Python, TypeScript, Rust zero-file start-up cells | I9 against the matched candidate and reference self-window | each cell within the fresh reference median × (1 + floor) | Integrator |
   | Price line by crate | G1: ryo_ryoql and the total | the PRICE_BY_CRATE loop of section 5 | within +0.2%, no BREACH | Integrator |
   | Allocator calls | G3 | the price-malloc-calls loop of section 5 | within +0.5% | Integrator |
   | Allocation / crossing tests | none: no per-file, per-row or per-cell call (sheet 9) | - | - | - |

   The lint images and Tastemaker reach this crate only through the SDK; no ryoql name is reached, so they cannot break.

8. TASTEMAKER

   | Entry | What it holds |
   |---|---|
   | `crate-ryoql` | spec idiomatic.arch/crate, at crates/domain/idiomatic-sh-ryo-ryoql |
   | `domain-ryoql` | spec idiomatic.arch/domain: concepts syntax/, parse/, check/ |
   | `internal-package-allowlist` | for this Cargo.toml: table, relations, operators, measure |
   | `grammar-lists-every-parser` | (line 73): parsers = src/syntax/service.rs, src/program_text/service.rs, src/program_line/service.rs, src/conditions/service.rs; grammar = src/syntax/constants.rs |
   | `relation-columns-by-name` | line 74 includes ryoql |
   | `static-domain-interfaces` | no `dyn Syntax`, `dyn Check`, ... |
   | `env-beside-struct` | SyntaxEnv, CheckEnv in service.rs |
   | `no-cell-copies` | this crate is listed |
   | `crate-layers` | ryoql above operators, below plan |
   | `lint-path-never-checks` | lint, programs and application never name `Check`/`check`/`check_parsed` |
   | `test-only-features` | no features declared |
   | `service-takes-instruments`, `instruments-composed-at-edge`, `no-local-timing` | every service takes the kit; edges compose it; no local timing |
   | Asymptote lock entries | the entries keyed `crates/query_language/**` re-keyed to the new path (sheet 8) |

CatalogIdentity retains the catalog's Arc and compares and hashes its address. During one scope encoding, lint
indexes a HashMap by catalog.identity(), digesting ordered (name, document id, text) triples once per backing.
Frame that content digest after every rule's root id and text, including cache hits. Separate equal backings encode
identically. Addresses stay inside the temporary map.

Parse and link before resolving a requested relation. Search request.named in declaration order at that lookup.
Coalesce equal shapes. Incompatible shapes for that name return CheckError::Invalid at the whole-root QuerySpan
with message `incompatible named relation {name}`. An unused conflict cannot mask a parse, link or lookup diagnostic.
At observation binding, compare against catalog, hosted and named sources before validating columns. An exact match
returns SourceCollision through ObservationInputs.

In parse/types.rs define private OutcomeName constants ACCEPTED, REFUSED, PARSED and UNREAD with
ryo_measure::instruments::service::outcome_literal and the lowercase bytes of each name. Both check entries count accepted on Ok and refused on Err.
Parse::modules counts parsed or unread for the catalog result. Parse::rules counts parsed or unread per returned rule
at its batch point. Call Instruments::outcome on the corresponding typed point. Balance enter/leave on both branches.

## 4. Checklist

| Line | This crate's pass condition | How to verify | Who |
|---|---|---|---|
| A1 | api.txt has USE CASES, PORTS, FACTORIES, then NO LONGER PUBLIC | api.txt:23, :404, :417, :452 | Builder |
| A2 | one trait per concept, its methods each with contract cases | `Parse` (2 methods) and `Check` (4) covered in each service_test/test.rs | Builder |
| A3 | each port declared by the crate that uses it | `Syntax` here, used by ParseService and CheckService (api.txt:408-414) | Builder |
| A4 | an implementer has everything public | the private syntax test double implements `Syntax` and builds | Builder |
| A5 | everything else private, with a reason | NO LONGER PUBLIC items are `pub(crate)` or gone (step 3) | Builder |
| A6 | one factory per adapter; only edges call factories | one `new` per service (api.txt:419, :426, :433); no factory function | Builder |
| A7 | built API equals api.txt | `cargo public-api` + `listing-diff.py ryo_ryoql` prints nothing | Builder |
| B1 | no public Option | `python3 $C/checks/check-plain.py "$C"` prints nothing for ryoql | Builder |
| B2 | no bare primitives | the same script | Builder |
| B3 | one definition per concept | `python3 $C/checks/check-types.py "$C"`; the SDK's copies folded in | Builder |
| B4 | every enum lists variants, every struct fields | built listing equals api.txt | Builder |
| B5 | no layout word in a signature | no rows, columns, slots in api.txt | Builder |
| C1 | long-lived deps injected once through `new` | step 4 | Builder |
| C2 | no store in a method | `python3 $C/checks/check-di.py "$C"` | Builder |
| C3 | methods take only what they act on | `modules(&QueryModuleCatalog)`, `rules(&[&RuleText])`, `check(QueryRequest)` | Builder |
| C4 | injected types generic; one env trait where needed | SyntaxEnv, CheckEnv (form B); ParseService<S, I> (form A) | Builder |
| C5 | Static dispatch for domain collaborator traits | `tm check crates/ryo` runs static-domain-interfaces | Builder |
| C6 | only edges name concrete implementations | the crate names no adapter of another crate | Builder |
| C7 | fixtures implement each interface; a test drives the crate through fakes | `check_through_fixtures`, `parse_through_fixture` pass | Builder |
| D1 | spec matches namespace | `domain-ryoql` = idiomatic.arch/domain | Integrator (tm check) |
| D2 | files are concept dir + primitive | `python3 $C/checks/check-files.py "$C"`; your tree equals step 1 | Builder |
| D3 | behaviour is one trait in interface.rs, impl in service.rs, no I/O | each concept dir of step 1 | Builder |
| D4 | no file over the length rule; no catch-all names | `wc -l src/**/*.rs`; Tastemaker | Integrator (tm check) |
| D5 | imports only allowed; IMPORTS = MAY IMPORT | `cargo tree` line of section 5; `python3 $C/checks/check-graph.py "$C"` | Integrator |
| E1 | no open tm-entries.md section 5.15 row | V8, V21, V37, V38, V67, V68, V74, V82 FIXED | Builder |
| E2 | crate-ryoql and its spec entry at the new path | tm-entries.md:67-68 | Builder |
| E3 | rules with old paths re-pointed | grammar-lists-every-parser (73), relation-columns-by-name (74) | Integrator (tm check) |
| E4 | new rules drafted | lint-path-never-checks (tm-entries.md:616), static-domain-interfaces, env-beside-struct, test-only-features | Builder |
| F1 | every live gain names a listing item | step 7 table | Builder |
| F2 | hot data stays in the store | n/a: the crate holds no cell data | - |
| F3 | allocation and crossing tests where hot data is touched | n/a: no call per file, row or cell (sheet 9) | - |
| F4 | gate cells, bar-cell rule, G1, improvements stated | section 2 and step 7 | Builder |
| G1 | every benchmark reaching this crate still builds and measures the same | step 7; benchmarks/sheet.md section 5 (e) and 8 | Integrator |
| G2 | stderr keys and tracing events still produced | n/a: the crate prints no key and emits no event (sheet 8) | - |
| H1 | Owns is one thing | "reading RyoQL" (sheet.md:10) | Builder |
| H2 | each lever changeable inside the crate | L6 (the winnow adapter, ONE-CRATE, levers.md:51) | Builder |
| H3 | self-contained tests | private mocks, private implementation tests and a featureless manifest | Builder |
| H4 | minimal surface | compare public listing with sheet §5r and build 139 consumer lines | Builder |
| I1 | no open choice; DONE WHEN lines are commands | `python3 $C/checks/check-workorders.py "$C"` | Builder |
| I2 | moves.tsv covers every file | `coverage.py`; 276 rows accounted for in step 2 | Builder |
| I3 | tests.tsv carries every old test or says why | step 5 (66 rows) | Builder |
| I4 | every DONE WHEN command runs as written | section 5: paths, flags, values; result after each | Builder |
| I5 | contracts compile together | the stub workspace builds 0 errors 0 warnings | Builder |
| J1 | quoted signatures match the code | `check-quotes.py` | Builder |
| J2 | no trait without a fate | `check-ledger.py` | Builder |
| J3 | summary matches the listing | spec.md section 5 FACTORIES with the adapter and `ParseService<S, I>` | Builder |
| K1 | dataflow.dot shows SDK and CLI each implementing both RyoQL environments | Check, CheckEnv, CheckService(::new), Parse, ParseService(::new), Syntax, SyntaxEnv, SyntaxService(::new) | Builder |
| K2 | dataflow.py passes | `python3 $C/checks/dataflow.py` | Builder |
| K3 | composition probe type-checks | stub workspace with the probe, 0/0 | Builder |
| K4 | moved code fits the public signatures | build the stub tests/fit.rs with warnings denied | Builder |
| L1 | no language concept | `leaks.py`; adapter_test L719 path neutral | Builder |
| L2 | no linter or benchmark rule concept | `leaks.py` | Builder |
| L3 | relations and words come from a language | relations through `CheckEnv::Catalog` | Builder |
| L4 | no benchmark pack read | `leaks.py`, `check-graph.py` | Builder |
| M1 | new semantic families need no contract change | relations come from `ryo_relations::Catalog` | Builder |
| M2 | nothing assumes a parser-filled relation | the front checks read the catalog | Builder |
| M3 | repository-wide answers can reach rules | crossed per request, no per-file assumption | Builder |
| M4 | a whole-program phase could be added | no phase order in the contract | Builder |
| M5 | nothing semantic folded or dropped | the written program keeps every field (api.txt USE CASES) | Builder |
| N1 | wall time | I12 P1-wall; I9 judges wall10 against the fresh floor and reports wall1 as information | Integrator |
| N2 | CPU time | I12 P2-cpu; I9 judges cpu1 and cpu10 against their fresh floors | Integrator |
| N3 | phase clocks | n/a: OWNS P38 only; produces no phase clock | - |
| N4 | start-up keys | n/a: the crate does not own start-up (sdk, cli, images do) | - |
| N5 | warm and one edit | n/a: not owned here | - |
| N6 | CPU samples | finite P6-samples > 0 for ryo_ryoql in each exercising workload with attributable raw stacks | Integrator |
| N7 | off-CPU per point | clock rows carry `off_cpu_ns` | Integrator |
| N8 | call time per point | clock rows carry `calls cpu_ns self_cpu_ns wall_ns` | Integrator |
| N9 | latency distribution | clock rows carry `p50_ns p90_ns p99_ns max_ns` | Integrator |
| N10 | thread utilisation | n/a: runs no workers | - |
| N11 | start-up by crate | `P12-startup-ir` lists ryo_ryoql | Integrator |
| N12 | instructions, G1 +0.2%, PRICE_BY_CRATE command | the PRICE_BY_CRATE loop of section 5 | Integrator |
| N13 | inclusive instructions and calls | `P14-inclusive`; counts rows carry `calls` | Integrator |
| N14 | cache misses | `P15-cache-misses` | Integrator |
| N15 | branch mispredictions | `P16-branch-misses` | Integrator |
| N16 | hardware counters | cycles and IPC, or `unsupported` | Integrator |
| N17 | peak RSS | `P18-peak-rss` | Integrator |
| N18 | peak heap | `P19-peak-heap` | Integrator |
| N19 | heap at peak by crate | `P20-heap-at-peak` | Integrator |
| N20 | allocator calls, G3 | I13 P21-alloc-calls for ryo_ryoql; I16 dedicated allocations per point, including allocs; I8 five workload totals ≤ 1.005 × reference | Integrator |
| N21 | allocated bytes | `P22-alloc-bytes`; rows carry `alloc_bytes` | Integrator |
| N22 | allocations independent of N | n/a: not on the per-file path (sheet 9) | - |
| N23 | cell crossings | n/a: touches no cell | - |
| N24 | retained bytes | n/a: keeps nothing past the run | - |
| N25 | page faults | the crate's profile reports minor and major faults | Integrator |
| N26 | context switches | the crate's profile reports them | Integrator |
| N27 | CPU migrations | the crate's profile reports them | Integrator |
| N28 | system calls by crate | `P29-syscalls`: 0 (domain) | Integrator |
| N29 | file bytes by crate | `P30-io-bytes`: 0 (no I/O) | Integrator |
| N30 | kept-store size | n/a: keeps no records | - |
| N31 | session counters | n/a: feeds no CHECK_SESSION key | - |
| N32 | node counters | n/a: counts no node runs | - |
| N33 | rows in and out | `ryoql.parse.*` counts rows carry texts in and out (`rows_in`, `rows_out`) | Integrator |
| N34 | outcomes | P35 counts accepted/refused at each check entry and parsed/unread at each parse entry; points fixture exercises all outcomes | Integrator |
| N35 | growth at N and 4N | BENCH line of step 6; `profiling.py static` | Integrator |
| N36 | micro-bench of every use case through public `new` with `ryo_measure::instruments::service::off()` | `parse`, `check`, `syntax` benches | Integrator |
| N37 | per-rule compile and case times | `compile-ms`, `max-case-ms`, `total-ms` still run (step 7) | Integrator |
| N38 | binary size by crate | I18 P39-binary-bytes for every linked image, reconciled to its symbol sizes | Integrator |
| N39 | compile time by crate | I18 P40-compile-s for the actual ryoql Cargo unit, matched to its timing receipt | Integrator |
| N40 | tool: clock | clock row per point in the metered run; none with InstrumentsOff | Integrator |
| N41 | tool: allocations | allocations row per point | Integrator |
| N42 | tool: counts | counts row per point; `ryoql_enters_every_point` passes | Builder (test), Integrator (run) |
| N43 | tool: trace | a trace span per point | Integrator |
| N44 | tool: instructions | Callgrind trace at the points holds only them | Integrator |
| N45 | tool: samples | point markers in the perf run | Integrator |
| N46 | tool: heap | heap row per point | Integrator |
| N47 | tool: hardware | hardware row or `unsupported` | Integrator |
| N48 | run counters only through the adapter | n/a: the crate reads no run counter | - |
| N49 | every service `new` takes the adapter, generic | api.txt:419, :426, :433, :449-450; `profiling.py static domain/ryoql` | Builder |
| N50 | `RyoqlPoint` and its From on the listing; opaque PointName built through its conversion | api.txt under NO LONGER PUBLIC; convert each RyoqlPoint with Into<PointName> | Builder |
| N51 | no point in a per-token loop | NOT MEASURED AT A POINT lines of step 6 | Builder |
| N52 | swappable parts injected | `Syntax` (spec.md section 9 row 1) | Builder |
| N53 | only edges pick the tools | no `ryo_profile`, real tool, clock or span in src; `profiling.py static` | Builder |
| N54 | zero cost off | Off produces zero METER rows with identical answers; G1 and both positive controls at G4–G6 | Integrator |
| N55 | per-step points have a landing gate | n/a: no per-step point | - |
| N56 | brief has its PROFILE item | PROFILE resolves to B4 and I11–I16 plus I18; static check exits 0 and prints nothing | Builder |
| N57 | IMPORTS and MAY IMPORT name measure | sheet.md section 9 IMPORTS; step 6 MAY IMPORT | Builder |
| N58 | no withdrawn design on the listing | `profiling.py static` | Builder |
| N59 | the crate appears in every per-crate measure | I13 matrix-set exits 0 with no diagnostic; I15 verifies original meter and raw evidence | Integrator |

## 5. Done when

9. DONE WHEN:

Run integration commands in Bash from the product root with BUILD.md section 1 variables P, C, S and G.
Run B2 from the builder workspace root against the crate with its stub dependencies. For I7 and I8 use the exact joined
revision and its validated three-pass one-shard price traces from builds/26-integrate.txt. For I9 use the candidate
tag and fresh reference self-window tag from builds/27-gate.txt as GATE_TAG and NF139_TAG.

### Builder checks (in your worktree, against the stubs; these finish the bead)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| B1 | the crate compiles with every warning as an error | `RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-ryoql --all-targets --all-features --offline` | exits 0 with no warning |
| B2 | the public interface equals api.txt | see B2 below | exits 0 and prints nothing (rustdoc JSON of the crate may stand in for the text; listing-diff.py normalises paths, whitespace and notations) |
| B3 | every test that reaches no stub body passes | `cargo test -p idiomatic-sh-ryo-ryoql --no-fail-fast` | none ignored; each test that fails panics at a stub's `todo!()` (a path under the stub workspace), and build-notes.md lists it by name as STUB-GAP |
| B4 | the PROFILE item and the listing agree | `(cd "$C" && python3 checks/profiling.py static domain/ryoql)` | prints nothing |

```bash
# B2: list the built crate's public items and compare them with api.txt.
cargo public-api -p idiomatic-sh-ryo-ryoql -sss > /tmp/ryo_ryoql.api && \
  python3 $C/checks/listing-diff.py ryo_ryoql /tmp/ryo_ryoql.api
```

Check every per-library component against its raw artifact in REVIEW-CHECKLIST.md section 7 order. Measure P21/P22
with the dedicated allocations run, require allocs and alloc_bytes per entered point and apply I8 to total calls.
Use the separate heap, controlled Callgrind and perf captures for their point rows. Reject missing, duplicated,
misattributed or unsupported rows without host evidence. Match Off answers and require zero Off tool rows.

### Integrator checks (bead .26, when the crate joins the integration branch; not yours)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| I1 | 61 crate-local rows | `cargo test --manifest-path crates/ryo/Cargo.toml -p idiomatic-sh-ryo-ryoql` | exits 0 with all 61 crate-local rows passing |
| I2 | direct Ryo dependencies | `cargo tree --manifest-path crates/ryo/Cargo.toml -p idiomatic-sh-ryo-ryoql --edges normal --depth 1 \| grep -o 'idiomatic-sh-ryo-[a-z_-]*' \| sort -u` | prints exactly idiomatic-sh-ryo-{measure,operators,relations,ryoql,table}, one full package name per line |
| I3 | nothing of the older lowering or the catalog port is left | see I3 below | prints nothing |
| I4 | production imports of retired values modules | see I4 below | exits 0 with zero matches |
| I5 | front refusal text and location | see I5 below | one test passes after checking all ten local cases |
| I6 | Tastemaker passes on the crate | `tm check crates/ryo` | exits 0, zero applicable violations (including use-case-methods, its positive and refusal fixtures, and file length) |
| I7 | instructions within +0.2% of build 139 (gate G1) | see I7 below | prints a CRATE ryo_ryoql line and the total within +0.2% of build 139 for each project and no BREACH line (gate-nocopy.md G1) |
| I8 | allocator calls within +0.5% of build 139 (gate G3) | see I8 below | prints MALLOC no more than +0.5% on each and no BREACH line (gate-nocopy.md G3) |
| I9 | zero-file start-up holds build 139 | see I9 below | exits 0; all eight startup medians within the fresh reference floors |
| I10 | findings identical to build 139 on the twelve workloads | `bash $P/short-check.sh $(git rev-parse HEAD)` | prints PASS for every step and exits 0 |
| I11 | the crate bench runs at N and 4N | `cargo bench --manifest-path crates/ryo/Cargo.toml -p idiomatic-sh-ryo-ryoql --bench performance -- --sample-count 3` | exits 0 and prints ns-per-element, ns-per-element-4n and growth-percent for all ten methods against their keyed locks |
| I12 | the crate appears in every per-crate measure | `benchmark-collector profile crate:ryo_ryoql --by-crate --observers all --out /tmp/ryo_ryoql-profile` | exits 0 and writes /tmp/ryo_ryoql-profile/by-crate.json |
| I18 | linked images and Cargo unit | `benchmark-collector build-profile --out /tmp/build-profile` | exit 0, build-only P39 and P40 in by-crate.json |
| I14 | exercising and zero-file captures | see I14 below | every command exits 0, distinct raw receipts and by-crate.json per workload |
| I13 | complete joined evidence | see I13 below | exit 0, zero diagnostics for each workload |
| I16 | dedicated allocation and heap receipts | see I16 below | both commands exit 0 with identical answers and nonempty matching per-point records |
| I15 | metered workload | see I15 below | exit 0, exact point/tool rows, meter.txt and paired trace events |

```bash
# Run I18, I12, I14, I13, I15 in that order in fresh directories.
# I14: keep the workload, library, worker count and source image with every raw capture.
for pair in vec:fastapi vec:dagster vec_ts:hono vec_rust:ripgrep tm:root; do
  image=${pair%:*}
  workload=${pair#*:}
  benchmark-collector profile "image:$image" "$workload" --by-crate --observers all --out "/tmp/ryoql-$workload" || exit 1
  benchmark-collector profile "image:$image" zero-file --by-crate --observers all --out "/tmp/ryoql-zero-$workload" || exit 1
done
# Expect positive P6-samples for ryo_ryoql in each exercising run and matching P12-startup-ir in its zero-file run.
# I13: verify each source role separately for this library; keep the original raw artifacts beside each JSON file.
for workload in fastapi dagster hono ripgrep root; do
  jq -e '.kinds["P6-samples"].ryo_ryoql.value | type == "number" and isfinite and . > 0' \
    "/tmp/ryoql-$workload/by-crate.json" >/dev/null || exit 1
  python3 "$C/benchmarks/verify.py" matrix-set /tmp/build-profile /tmp/ryo_ryoql-profile \
    "/tmp/ryoql-$workload" "/tmp/ryoql-zero-$workload" ryo_ryoql || exit 1
done
# Plant one zero in an otherwise valid exercising profile. Keep its raw receipts intact.
bad=$(mktemp -d)
cp -R /tmp/ryoql-fastapi/. "$bad/" || exit 1
jq '.kinds["P6-samples"].ryo_ryoql.value = 0' "$bad/by-crate.json" > "$bad/zero.json" || exit 1
cp "$bad/zero.json" "$bad/by-crate.json" || exit 1
if python3 "$C/benchmarks/verify.py" matrix-set /tmp/build-profile /tmp/ryo_ryoql-profile \
    "$bad" /tmp/ryoql-zero-fastapi ryo_ryoql > "$bad/refusal" 2>&1; then exit 1; fi
grep -qi 'P6-samples' "$bad/refusal" || exit 1
# Expect exit 0 and empty output on all five clean joins; the plant fails specifically on P6-samples. Reject missing and misplaced records.
# I15: verify the actual metered output alongside its raw artifacts.
benchmark-collector profile image:vec_metered fastapi --by-crate --observers native --out /tmp/ryoql-metered
# Expect exit 0 and meter.txt, trace and observer receipts in that directory.
python3 "$C/benchmarks/verify.py" meter /tmp/ryoql-metered
# Expect exit 0, no diagnostics; reconcile each entered point and tool to the raw records per profiling.md section 9.2.
# I16: exercise the same query under the separate allocation and heap processes (profiling.md section 7).
for tool in allocations heap; do
  tab=$'\t'
  args=()
  if [[ $tool == heap ]]; then args=(--tool heap); fi
  (cd crates/ryo && ryo-profile-alloc "${args[@]}" query run --root languages/rust/tests/fixtures/manifests/packages \
    --text 'let f = select name, file, span from "function"; emit f subject file key(span);') \
    > "/tmp/ryoql-$tool.out" 2> "/tmp/ryoql-$tool.meter" || exit 1
  grep -E "^METER${tab}ryoql[.][^${tab}]+${tab}ryo_ryoql${tab}${tool}${tab}" \
    "/tmp/ryoql-$tool.meter" > "/tmp/ryoql-$tool.rows" || exit 1
  cut -f2,3 "/tmp/ryoql-$tool.rows" | sort > "/tmp/ryoql-$tool.points"
  test -z "$(uniq -d "/tmp/ryoql-$tool.points")" || exit 1
done
cmp /tmp/ryoql-allocations.points /tmp/ryoql-heap.points || exit 1
cmp /tmp/ryoql-allocations.out /tmp/ryoql-heap.out
# Expect identical four-row answers. Reconcile all entered points, allocs/alloc_bytes and heap fields with raw receipts.
# I3: check exact retired symbols in the product Rust source owned by this move.
rg -n '\b(lower_with_observations|LoweringError|Checked|Deferred|lowering_builder|CatalogPort)\b|\b(keeper::|winnow\()' \
  crates/ryo/crates/domain/idiomatic-sh-ryo-ryoql/src -g '*.rs' && exit 1
test "$?" -eq 1 || exit 1
# Expect zero matches and no read error.
# I4: tracked production Rust source across the rebuilt crates.
git grep -nE '\bryo_values::domain::(plans|written_rows|lineage|plan_orders)\b' -- \
  ':(glob)crates/ryo/crates/**/src/**/*.rs' ':(exclude,glob)**/*_test.rs' ':(exclude,glob)**/*_test/**' \
  ':(exclude,glob)**/fixtures.rs' ':(exclude,glob)**/fixtures/**' && exit 1
test "$?" -eq 1 || exit 1
# Expect exit 0 and no match.
# I5: run the ten expected refusal cases against CheckService.
bash -o pipefail -c 'cargo test --manifest-path crates/ryo/Cargo.toml -p idiomatic-sh-ryo-ryoql --lib front_refusal_rows |
  grep -F "test result: ok. 1 passed; 0 failed;"' || exit 1
# Expect one passing test covering all ten refusals, including their text and location.
# I7: instruction counts by crate on each gate workload, compared with build 139.
for p in fastapi dagster hono ripgrep root; do
  PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 $S/price-root-split.py "$(git rev-parse --short=9 HEAD)" || exit 1
done
# I8: allocator calls on each gate workload, compared with build 139.
for p in fastapi dagster hono ripgrep root; do
  python3 $S/price-malloc-calls.py "$(git rev-parse --short=9 HEAD)" $p || exit 1
done
# I9: check the joined receipts and their measured self-floor from the same quiet window.
python3 -IB "$G/gate-compare.py" "${GATE_TAG:?joined window tag}" "${NF139_TAG:?matched reference self-window}"
# Expect exit 0 and no missing or regressed cell, including zero-file startup on the eight named workloads.
```

## 6. If the work order is wrong

1. Stop on that item only.
2. Write the exact fix (file, line, replacement text) in `C/domain/ryoql/build-notes.md` beside this brief.
3. Carry on with the rest. The PM folds the fix into the contracts; never edit them yourself.

## 7. Do not

10. DO NOT:

| Rule |
|---|
| keep or re-add any part of the older lowering |
| add a public item that is not in api.txt; remove no contract |
| parse in a domain crate other than through `Syntax` |
| call a factory |
| import plan, language, matching or values |
| hold `Syntax` or `Catalog` as `dyn` |
| change a refusal's text |
| give `QueryRequest` a `modules` field: `check(QueryRequest)` parses the query's modules itself, `check_parsed(QueryRequest, &ParsedModules)` reads only the root (`Syntax::read_root`), as main's compile did (compile/use_case.rs:43, :55) |
| use `Option` in a public signature, a bare primitive, `#[allow]`, `#[expect]` or a skip list |
| read a clock, an environment variable or a cargo feature to change behaviour |
| time, count or trace anything outside the injected adapter; import ryo_profile; build an adapter or a tool inside the crate |
| put a point inside a per-cell, per-row, per-element or per-token loop |
| touch anything outside your crate folder, the files moves.tsv names, and build-notes.md; touch another crate, the workspace manifest or lock, `main`, CI, or the contracts |
