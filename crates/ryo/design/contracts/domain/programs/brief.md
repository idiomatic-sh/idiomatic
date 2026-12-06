# Build domain/programs

BEAD: ryo-fmx3.1.13.23.5.11            WORKTREE: /workspaces/ryo-build/programs
BRANCH: claude/ryo-tree-programs            PR BASE: claude/ryo-tree-languages
CRATE: crates/ryo/crates/domain/idiomatic-sh-ryo-programs  (library ryo_programs)

At this crate's migration, the [package spec and path crosswalk](spec.md) and
[BUILD §2.1](../../BUILD.md#21-domain-package-test-acceptance) supplies the
destination layout and Cargo commands for package-level contract, allocation and replay suites. Carry the
named tests, budgets and native harnesses below into the updated inventory. The
[domain test suites](../../PATTERN.md#domain-test-suites) define the support roles and fixture manifests.

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.5.11 | this build (the BEAD line above) | open |
| ryo-fmx3.1.13.23.4.171.12 | the spec this build follows (spec.md section 0) | open |
| none yet | any follow-up found while building (one per item in build-notes.md) | none |

## 1. Inputs

Load prepares the rules of one compatible group, including each rule's own plan, admission and coverage.
Before workers start, execute binds the actual inputs of each load and language and shares the merged plan.
File workers borrow it; the closed runner reads the rule's own plan and the matching coverage description.

Paths used below: C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts; B133 =
f0219b3b3:crates/ryo/crates/engine/src, X = 2a207464c:crates/ryo/crates/executor/src, M =
f4ae3bd802:crates/ryo/crates/execution.

| File | What it gives you |
|---|---|
| spec.md | what the crate is: contract, requirements, behaviour, decisions |
| api.txt | the exact public interface (151 lines above `# NO LONGER PUBLIC`: 132 USE CASES, 0 PORTS, 19 FACTORIES) |
| moves.tsv | every file or range to move, from where, and how it changes (67 rows) |
| tests.tsv | every test that must pass (46 rows) |
| sheet.md | the evidence: 5a the call, 5b what a caller hands in, 5c what a load answers, 5d the prepared set, 5h domain pattern, 5t Files, 5r the design (M8 to M11 as the listing has them), 7 perf gains, 8 benchmarks, 9 checks, 10 decisions, Profiling |
| C/mechanisms.md | M8, M9, M10, M11, M48 |
| C/BUILD.md | the shared rules, the stubs (section 3 step 3), the lint settings, the PR stack |
| C/upgrades.md | The speed upgrades this crate carries are in `upgrades.md` sections 2, 3 and 4; they are part of this build, not later. |

Your dependencies are the generated stubs (BUILD.md section 3 step 3):

1. `git -C /workspaces/idiomatic-public-benchmark show "2a207464c:crates/ryo/Cargo.lock" > <scratch>/Cargo.lock`
2. `STUB_LOCK=<scratch>/Cargo.lock python3 C/checks/stub-workspace.py C <out>`
3. Copy build 139's workspace Rust and Clippy lint tables and rust-toolchain.toml to the harness. Set
   `[lints] workspace = true` in the crate manifest, point Ryo dependencies into the generated workspace and use the
   locked dependencies offline.

| Dependency kind | Crates |
|---|---|
| Ryo crates imported (7) | idiomatic-sh-ryo-table, -symbols, -relations, -operators, -ryoql, -plan, -measure (the injected adapter) |
| Outside crates | none |
| Dev | divan =0.1.21 |
| Never | language (languages enter as `LinkedLanguage` data), executor |

Decisions in force (spec.md section 10; DECISIONS.md 8.1 to 8.16):

| # | Decision |
|---|---|
| 1 | One lint envelope for missing admissions; domain load once per compatible group in order. Retain per-rule/referenced-schema admissions across calls. |
| 2 | Owner binds all selected bindings once per compatible load and language before workers start; share the frozen result. |
| 3 | Prepare split rules at load; merge once per compatible load and language, shared for file-local evaluation. |
| 4 | Parse and lower each source once; read producer outputs by load ordinal in the same lowering. |
| 5 | The link composer builds LinkedLanguage from linked names, vocabulary, supplies and declared shapes; bind uses the actual language. |
| 6 | Qualify the ordinal by load. Reuse admissions by rule and referenced schema; distinguish actual host tables and selected layout at bind. |
| 7 | Keep the per-catalog lowering and split plans. The merged graph can reuse equal remapped steps. A single lowering graph across catalogs remains open. |
| 8 | Superseded, not carried: `Load` and the run dictionary do their jobs; the seam's words and its two Tastemaker lines stay behind |
| 9 | Restate both hash-7 cases at the outbound language names service using logged places in an arena. |
| 10 | Bind passes the owner dictionary to Prepare in the logical callback. No borrower retains or transfers the loan. |
| 11 | Keep parse, lowering, admission, own-plan and binding failures on their inputs. Map partial faults by dense attempted-binding order; global faults reach all attempts. |
| 12 | Prepare each rule’s split plan at load. Err or Ok-with-refused prevents both file and closed execution of that rule. |
| 13 | Load computes flags and both eligible coverage descriptions from plan shapes, ordinary step scopes, eligible slice steps and referenced host declarations. |
| 14 | Intern ordinary empty, links and terms from Terms; reserve only absent and publish absent_word. Execute reserves language unknowns and interns kind words. |
| 15 | Share section 4 records on the owner. Remaining records are private to a worker, bound on first ask and kept across files. |
| 16 | D8. Tests exercise this crate’s implementations and mock imported traits locally. The crate exports no test code. |

## 2. Success criteria

| ID | Criterion | Pass | Command | Who |
|---|---|---|---|---|
| S1 | compiles clean | exits 0, no warning | `RUSTFLAGS=-Dwarnings cargo check --manifest-path crates/ryo/Cargo.toml -p idiomatic-sh-ryo-programs --all-targets --all-features --offline` | Builder |
| S2 | normalized declarations match api.txt and downstream paths compile | 151 lines match and the external target builds | `cargo public-api` and the all-feature rustdoc comparison (B2) | Builder |
| S3 | no shared mutable state | prints nothing | `git grep 'OnceLock\|Mutex\|RefCell\|Rc<'` over src | Builder |
| S4 | every tests.tsv test passes | the 46 rows pass by name, none ignored; both compile_fail doctests fail to compile | `cargo test --manifest-path crates/ryo/Cargo.toml --all-features -p idiomatic-sh-ryo-programs` | Builder (stub run), Integrator (full run) |
| S5 | checklist A to N | every line PASS or `n/a` with its reason | section 4 | Builder, Integrator |
| S6 | findings identical to build 139 | "landing-gate: PASS"; 12 of 12 workloads equal | `landing-gate.sh` (findings step); `short-check.sh` | Integrator |
| S7 | G1 instructions, this crate | +0.2% or less against build 139 where at least 1% of build 139's total, on fastapi, dagster, hono, ripgrep, root (gate-nocopy.md:13, :70-73) | `PRICE_BY_CRATE=1 price-root-split.py`, `CRATE ryo_programs` | Integrator |
| S8 | G1 program total | +0.2% or less on the same five (gate-nocopy.md:13, :77-78) | the same run, `TOTAL` | Integrator |
| S9 | G3 allocator calls | no workload more than build 139 +0.5% (gate-nocopy.md:15, :88-96) | `price-malloc-calls.py` | Integrator |
| S10 | G2 peak | no workload worse than build 139 beyond its noise floor (gate-nocopy.md:14) | window (landing-gate) | Integrator |
| S11 | G4 holds | 0 test-only symbols in tm, vec, vec_ts, vec_rust (gate-nocopy.md:16) | `nm` | Integrator (gate .27) |
| S12 | start-up cells | Per workload, fresh reference median × (1 + measured cell floor) | I8 | Integrator |
| S13 | ten-worker wall cells | Per workload, fresh reference median × (1 + measured cell floor) | I8 | Integrator |
| S14 | one-edit cells | Per workload, fresh reference median × (1 + measured cell floor) | I8 | Integrator |
| S15 | bar-cell rule, every cell | no cell worse than build 139 beyond that cell's measured noise floor: build 139 re-measured in the same window, medians of three passes, NF from fresh self-window (never "+0.5%"); an expected improvement that does not show is OWED (gate-outcome.md:41-53) | `gate-window.py`, `gate-compare.py` | Integrator (join and gate) |
| S16 | per-step landing gate | n/a: this crate has no per-step point | n/a | n/a |
| S17 | expected improvement | upgrades 2–4 gates in item 7, including one-versus-ten worker preparation counts | gate-outcome.md section 8.4 | Integrator |
| S18 | crate bench | prints the three growth measures for `load/rules`, `bind/rules` | `cargo bench --manifest-path crates/ryo/Cargo.toml -p idiomatic-sh-ryo-programs --bench performance` | Integrator (after .25 joins) |
| S19 | crate profile | joined build/bench/work/zero and raw point receipts pass | I11–I12 | Integrator (after .25 joins) |

## 3. Steps

1. CREATE THE CRATE

   `Cargo.toml` (moves.tsv row 1): `[dependencies]` ryo_table, ryo_symbols, ryo_relations, ryo_operators, ryo_ryoql,
   ryo_plan, ryo_measure (packages idiomatic-sh-ryo-{table,symbols,relations,operators,ryoql,plan,measure}), no outside
   crate; `[dev-dependencies]` divan =0.1.21; `[[bench]]`
   performance, path benches/performance.rs, harness = false. The manifest declares no Cargo features.
   Use test-local collaborators. The src tree (sheet
   5t Files; every `<dir>.rs` holds `mod` lines only):

   ```text
   idiomatic-sh-ryo-programs/
   ├── Cargo.toml                          # the manifest: the seven Ryo crates of item 1, no outside crate, the bench
   ├── benches/                            # benchmarks only; never built into the product
   │   └── performance.rs                  # divan: load/rules, bind/rules at N = 64 and 4N = 256
   ├── tests/                              # integration tests that need the crate's public face only
   │   └── points.rs                       # programs_enters_every_point over fixture Parse and Lower
   └── src/                                # the crate's code, one folder per concept
       ├── lib.rs                          # `pub mod load; pub mod bind;` and the flat pub use of the listed items
       ├── load.rs                         # mod lines of the load concept
       ├── load/                           # once per compatible group
       │   ├── interface.rs                # pub trait Load: Send + Sync { load } (infallible)
       │   ├── service.rs                  # LoadService<E>, LoadEnv { Parse, Lower, Prepare, Terms, Instruments }
       │   ├── service_test.rs             # the load rows of tests.tsv (the restated scenarios are rows here)
       │   ├── types.rs                    # request, language, refusal, admission types; ProgramBase, ProgramsPoint
       │   ├── programs.rs                 # mod lines of the programs value
       │   └── programs/                   # the load's value
       │       ├── value.rs                # Programs (private fields, the reads, Clone shares, compile_fail doctest)
       │       └── value_test.rs           # Send + Sync; Clone shares; nothing changes after load
       ├── bind.rs                         # mod lines of the bind concept
       └── bind/                           # once per compatible load/language on the owner
           ├── interface.rs                # pub trait Bind: Send + Sync { bind }
           ├── service.rs                  # BindService<E>, BindEnv { Lower, Prepare: Send, Catalog, Instruments }, impl Bind
           ├── service_test.rs             # the bind rows of tests.tsv
           ├── types.rs                    # BindRequest, BindLanguage, RuleReads, FilledRead, InputSource, TreeNeed, BoundCrossing, BoundKey, BoundEmit
           ├── bound_programs.rs           # mod lines of the bound_programs value
           └── bound_programs/             # the shared bound rules
               ├── value.rs                # BoundPrograms (private fields, compile_fail doctest)
               └── value_test.rs           # two binds give equal reads
   ```

   No errors.rs, constants.rs, collections/ or acceptance files.
   Keep OnceLock, Mutex, Rc and RefCell out of production paths.
   Test-local recorders share their event logs.

2. MOVE THE CODE (moves.tsv, 67 rows)

   Counts: 32 rewritten (13 of them new files, source `-`), 12 restored-133, 5 restored-main, 18 left behind = 67.

   | Destination | Rows | Source -> destination | Kind | What changes |
   |---|---|---|---|---|
   | Cargo.toml, lib.rs, module files | 6 | new (Cargo.toml, lib.rs, load.rs, load/programs.rs, bind.rs, bind/bound_programs.rs) | 6 new | dependencies as item 1; lib.rs `pub mod load; pub mod bind;` and the flat pub use |
   | load/interface.rs, types.rs, service.rs | 5 | B133 inbound/use_cases/load/{interface, types, use_case, service}.rs; B133 domain/lowering/types.rs 150-174 | 5 restored-133 | LoadUseCase -> `Load` (infallible, no LoadError); LoadSource::Pack goes ("we aren't shipping rule packs"); `LoadedRules { programs, refused }` minus matched; LoadUseCaseImpl -> `LoadService<E: LoadEnv>` (Parse, Lower, Prepare, Terms, Instruments); `RefusedRule`; LoadRefusal -> `RuleRefusal { Plan(PlanError), Operator(OperatorFault), UnknownRelation { name }, ProjectFacts { name }, NoEngineSchema, Module(UnreadFragment) }`, `Clone` |
   | load/programs/value.rs | 1 | B133 domain/programs/types.rs | restored-133 | `Programs`: private fields, its reads (`cut`, `emit`, `symbols`, `absent_word`, `plan`, `bases`, `hosted`, `admission`, `coverage`), Clone shares, Debug, public value constructor, its compile_fail doctest |
   | load/service_test.rs (restored-133) | 6 | B133 load/{acceptance.feature, acceptance.rs, use_case_test.rs, use_case_test/{orders, unrun, words}/test.rs} | restored-133 | 4 of 12 scenarios restated as test rows over LoadService; the pack and statistics rows dropped |
   | load/ (build 139) | 11 | See moves.tsv, including named.rs 1–9,30–39 and completeness.rs 16–62 | rewritten | Load plans, flags, coverage, refusals and dictionary. |
   | load/service_test.rs (from build 139 and main) | 6 | X/check_session/kinds_test.rs; M compile_rules use_case_test.rs 99-135, rule_compilation service_test.rs 40-174, compile_rules and prepare acceptance.feature, tests/boundary_contract/compiled_rules/test.rs | 1 rewritten, 5 restored-main | the 5 kind tests driven through load (a fake language, checks/leaks.py); main's rows restated ("A repeated rule id is refused" -> inbound/lint) |
   | load/programs/value_test.rs | 1 | new | new | Send + Sync; Clone shares; two loads give equal reads; nothing changes after load |
   | bind/ | 11 | See moves.tsv, including named.rs 40–57 and 89d13a19ee worker.rs 49–56 | rewritten and new | Bind the selected bindings before workers start. |
   | tests/points.rs | 1 | new | new | `programs_enters_every_point` over test-local fixture Parse and Lower and a local Instruments recorder |
   | benches/performance.rs | 1 | new | new | the bench of item 6 (BENCH): `BenchEnv` over the real Parse, Lower, Prepare, Catalog and Terms, `load/rules`, `bind/rules` at N = 64 and 4N = 256 |

   Total: 49 moved and 18 left behind.

   | Left behind | Rows | Why |
   |---|---|---|
   | B133 load/errors.rs (LoadError) | 1 | load is infallible: every failure is one rule's (refused) or one rule's on one language |
   | B133 load/fixtures.rs | 1 | pack-specific fixtures stay behind; each service has private tests using local collaborators |
   | B133 load/use_case_test/{orders, unrun, words}.rs | 3 | module files |
   | X/check_session/refusal.rs 73 (`Planned`) | 1 | becomes `LoadedRules.refused` |
   | X/finish/plan_load.rs 19-95 (IndexedSteps, StepInputs, from_typed) | 1 | replaced by plan's `logical` and operators' `prepare` inside load (per rule) and bind (per load/language) |
   | 2a207464c execution_domain/src/domain/{rule_intent, rules, spelling}/** | 11 | no caller outside execution_domain at build 139 |

   Not here: lower.rs is ryoql's and plan's; batch.rs 149-204 is plan's (the cut); shared.rs 42-63 is plan's
   (`Lower::logical`), called from bind/service.rs; requirements and reader_declaration (check_session.rs 70-71, 86,
   134-143) are application/screen's; contribution.rs 1-320 (the projection and `Registry::identify`) is
   application/execute's (ledger L62); named.rs 10-29 (`Catalog::from_readers`) is inbound/lint's (ledger L73); the file
   half of Bound and the call of bind during owner preparation before spread are application/execute's.

3. MATCH THE INTERFACE (api.txt, 151 lines)

   151 non-comment lines before `# NO LONGER PUBLIC`: 132 USE CASES, 0 PORTS, 19 FACTORIES (141 `pub` and 10 `impl`).

   | Group | Items |
   |---|---|
   | Use cases | `Load` (load), `Bind` (bind), each `Send + Sync` |
   | Load's types | LoadEntry, AdmittedRule, LoadRequest, PackSource, RuleSource, Parameter, LinkedLanguage, RelationSupply, Supply, LoadedRules, RefusedRule, RuleRefusal, Admission, ProgramBase, RuleCoverage, HostFiles, HostSlicing, InventoryNeed, LayoutUse, `Programs` and its reads (`cut`, `emit`, `symbols`, `absent_word`, `plan`, `bases`, `hosted`, `admission`, `coverage`) |
   | Bind's types | BindEntry, BoundRule, BindRequest, BindLanguage, BoundPrograms and its reads (`plan`, `cut`, `node`, `emit`, `reads`, `input`, `crossings`, `bindings`), RuleReads, FilledRead, InputSource, TreeNeed, BoundCrossing, BoundKey, BoundEmit |
   | Points | `ProgramsPoint` (6 variants, load/types.rs) and `impl From<ProgramsPoint> for ryo_measure::instruments::types::PointName` |
   | Ports | none |
   | Factories (not a contract) | `LoadService<E>` + `new(E::Parse, E::Lower, E::Prepare, E::Terms, E::Instruments)`, `LoadEnv`; `BindService<E>` + `new(E::Lower, E::Prepare, E::Catalog, E::Instruments)`, `BindEnv` |
   | Must not be public (NO LONGER PUBLIC gives each reason) | LoadError, build 139's `check_session::{Program, Schedule, bind, Bound}`, `from_typed`, `prepare_rules`, `prepared_rule` |

Private service tests exercise LoadService and BindService directly with local mocks.
Load's mixed case retains the accepted rule's own plan and returns the bad rule's ordinal and refusal.
Bind's mixed case checks the successful binding's emit and reads, and reads the failure at the refused binding.
Load implementers call Programs::new with the frozen dictionary, its reserved absent ID, the owned lowered
catalogs and LoadEntry records keyed by original ordinal. The accepted AdmittedRule owns its graph, bases,
hosts, flags and coverage for each eligible slice. Read cut and emit from its catalog plan by ordinal.
Retain refused ordinals and reasons. LoadedRules.refused lists them in request order.
Bind implementers call BoundPrograms::new with the merged graph, StepNodes, inputs indexed by relation input
and BindEntry records in attempt order. Index each entry by actual binding number. Publish successful
bindings by original ordinal in that order. BoundRule carries its effective cut, emit, reads and crossings.
Both constructors move their inputs. Tests and probes use local mocks for imported traits.
Use the seven Ryo production dependencies from IMPORTS. The only dev addition is divan.

   How the services run (sheet 5r):

   Lint sends one envelope of missing admissions in first-occurrence order. Domain Load receives one compatible group
   per invocation. Its rules and referenced host declarations identify the group. Reuse admissions only for matching
   rules and referenced schemas. Lint retains Programs, admissions and the associated screen requirements across calls.
   Parse each catalog and rule text once. Group two or more independent rules of a catalog even when it has observers.
   Merge LinkedLanguage.declares by name, checking shape compatibility, and lend the resulting
   ryo_plan::DeclaredShape values to LowerRequest.declared. Retain each original ordinal through parse and regrouping.
   Keep each observer's context separate and refer to producer outputs by original ordinal within the same lowering.
   Lint diagnoses missing producer names before ordinal translation. Pass the full pack slice as LowerRequest.packs in
   one
   Lower::lower call. Lowering may accept a rule with a typed fault. Only explain an existing refusal with full
   validation.
   Preserve the origin of a SyntaxError. Keep the full PlanError::Admission in RuleRefusal::Plan, including origin,
   span, step and fault.
   Prepare the split graph of each accepted rule in the load dictionary. Use an ordinary WorkerRule with no given bases
   and BindingNumber(Count::from(0usize)). Both Err and Ok with a refused node refuse that rule at load, including a
   project-only rule. Keep the remaining plans, their PlanEmit, cuts, hosted declaration indices and refusals.
   During single-rule preparation, scan PlannedRule.steps in order. For each OperatorCall::Base look up its name in
   Plan.relations and map its step through StepNodes::node for the own-plan binding. Retain every occurrence, including
   repeated names. Programs::bases(rule) lends these ProgramBase records so project can select relations by name and
   seed every matching node in Programs::plan(rule). A rule with no base steps lends an empty slice.

   Use planned.scopes[step] for ordinary host locality and reverse coverage, including ProjectOnly with no slice.
   For an eligible layout use FileSlice.steps. Put the original ordinal in PackRule.ordinal.
   Pass each consumer’s tables, parameters and observations in its own PackRule.context.
   Use Plan.indices to find successful rules after grouping. Keep parse/module refusals in original request order.
   Check referenced host declarations before row binding. Use the file steps typed by lowering, without building
   an evaluator for each rule. file_cells is Keyed iff a referenced host has a File column. sliced_host is Sliced iff
   at least one such host is numbered and no occurrence of a File-bearing host base is nonlocal. A mix of local and
   nonlocal occurrences is Unsliced. Record filesystem.file inventory need and layout eligibility separately from the
   actual layout choice. From the emit walk reachable inputs in reverse, propagating negative dependence from each
   absence-sensitive operand by file/project scope. Keep the emit scope, frontier steps, reached relations and both
   negative relation sets for the ordinary cut and eligible file slice. Programs::coverage lends these to both runners.

   Load interns ordinary empty, link words and the declared terms supplied by Terms::declared_terms. Its only
   reservation
   is the empty-spelling absent sentinel. Load retains its TextId and freezes the dictionary after single-rule
   preparation.
   Execute reserves each selected language reason with the spelling `unknown: {reason}` and interns ordinary kind names.
   Both runners use Programs::absent_word() in their seeded dictionaries.

   Execute's share calls Bind once per compatible load and language before spreading jobs. BindRequest.bindings contains
   one WorkerRule per actual binding in call order, including its load ordinal, binding number, given aliases and active
   BindingSlice. Execute assigns one alias to each actual host table or layout part and keeps the address-to-table
   array.
   Supplier index and provider-local table number distinguish actual host tables with equal declarations. A supplied
   base uses PlanInput::Supplied(address).
   BoundPrograms::input describes ordinary unaliased inputs. Bind scans only the selected file steps and skips hosted
   overrides before testing named declarations or project availability. An unlaid project base in the closed half
   succeeds.
   Consult the injected Catalog::scope_of, fact_form and tree_reading for ordinary bases, including Unclaimed.
   Refuse a reached unlaid project base. Apply the selected language supply to ordinary file inputs.
   Record RenderSyntax or FitsRendered at assembly and include TreeNeed::Render even without a native base or clause.
   Call prepare_screens(programs, requirements, bound, admitted, target, symbols). For each admitted
   ordinal it visits bound.bindings(ordinal) in call order, excluding refused bindings. Execute unions clause-derived
   Fields/Words with the binding's base and render needs before projection. Crossing origin and input position are
   static;
   screen evaluates demand for the file.
   Screen reads BoundPrograms::cut(binding): ordinary uses its load cut; layout uses FileLocal and starts at emit.
   Intern each crossing directly with words.intern(key.text.bytes()). Merge accepted bindings by alias substitution
   and ordinal remap,
   without a fresh semantic check. In Lower::logical's callback, prepare the merged graph and move its StepNodes into
   the owned result. BoundPrograms keys emit, node, reads and crossings by BindingNumber. Execute freezes the dictionary
   and shares BoundPrograms by reference. Each worker seeds a private dictionary and evaluates only its job's bindings.
   Retain the attempted BindingNumbers in logical input order. Dense emit and demand ordinal i maps to attempt i.
   On Ok, map each RuleFault.rule to its binding before publishing successful reads, emits, crossings and bindings.
   At load the single dense ordinal zero maps to the original rule. At bind pass request.kind_words unchanged
   to prepare; execute interns these in kind-code order after reserving unknowns. Unclaimed and load-only use &[].
   A synthetic merged Prepare Err returns an empty graph and faults only attempted successful bindings. Prior load or
   binding failures retain their reasons. Look up reads before using the binding's emit or crossing.

   The owner prepares shapes, matcher-free select records and kernel recipes, static file tests and compiled literal
   patterns. A worker clones a compiled literal pattern on first use. Regex selects keep private search state; constant
   tables, filters, join keys and other worker-dependent records bind on first ask and survive in FileBuffers across
   files.
   A failed shared recipe is omitted so that only a file reaching its node faults. Load builds no worker matcher.

4. WIRE ITS DEPENDENCIES

   | Constructor | Takes | Composed by |
   |---|---|---|
   | `LoadService::<E>::new(E::Parse, E::Lower, E::Prepare, E::Terms, E::Instruments)` where `E: LoadEnv` | ryoql's `Parse` (`ryo_ryoql::Parse`); plan's `Lower` (`ryo_plan::Lower`); operators' `Prepare` (`ryo_operators::Prepare + Send + Sync`); relations' `Terms` (`ryo_relations::Terms + Send + Sync`); the adapter (`ryo_measure::instruments::interface::Instruments`) | edges/sdk and edges/cli compositions; handed to inbound/lint |
   | `BindService::<E>::new(E::Lower, E::Prepare, E::Catalog, E::Instruments)` where `E: BindEnv` | plan's `Lower`; operators' `Prepare` (`ryo_operators::Prepare + Send`); Catalog; the adapter | the same edges; handed to application/execute (called during owner preparation before spread) |

   The downstream bench imports load::service::LoadEnv, bind::service::BindEnv and load::types::ProgramsPoint.
   It implements both environments, constructs both services, and calls load and bind through their bounds.
   Compare qualified paths, re-exports, lifetimes and bounds with the all-feature rustdoc JSON in B2.

   All generic, no `dyn`. `LoadEnv` in load/service.rs and `BindEnv` in bind/service.rs (form B: other crates'
   services).

   | Never built or reached for by the crate | Instead |
   |---|---|
   | a parser, lowering or prepare of its own (`winnow()` and `lowered` were built in place at X/lower.rs:27, :141) | `E::Parse`, `E::Lower`, `E::Prepare` |
   | a `ReaderPlan` built in place | the injected `Lower::logical` |
   | a plan cache across calls; a store, scheduler or cache | lint may keep `Programs` for an equal next call |
   | a dictionary kept past one `bind` call | `&mut impl Intern`, lent per call |
   | a clock (the old `clocks.prepare` reads become points); a global, static, OnceLock, Mutex or singleton | `E::Instruments` (PATTERN.md section 7; `checks/check-di.py`, nothing excused) |

   Inject Terms with the parser, lower, prepare and kit through LoadService::new. Every point uses the injected kit.
   Test parsers return ParsedModules::from(fragments) and SharedProgram::from(written).

5. WRITE THE TESTS (tests.tsv, 46 rows)

   Row numbers count the data rows of tests.tsv from 1, after the column header. 5 carried, 22 restated, 19 new = 46.

   | What it proves | Tests (tests.tsv row) | Kind |
   |---|---|---|
   | Kind refusals, through load | `a_parameter_nothing_is_bound_to_is_refused_by_name` (18), `a_word_for_a_kind_no_language_has_is_refused_with_the_languages_looked..` (19), `a_word_that_names_a_kind_is_not_refused` (20), `a_pattern_is_checked_against_the_kinds_and_not_as_a_kind` (21), `a_query_that_writes_no_kind_asks_no_language` (22) | carried |
   | Main's compile rows | `compiles_each_pattern_once` (1), `each_module_is_parsed_once_per_session` (2), `a_word_for_a_kind_no_linked_language_has_is_refused_before_any_file` (3), `a_blank_rule_never_reaches_the_compiler` (4), `blank_rule_is_refused_before_any_compile` (5) | restated |
   | Main's scenarios and boundary tests | Distinct rules compile (6), An empty request is prepared (7); `public_compiled_independent_rules_keep_exact_per_rule_source_declarati..` (8, bind), `closure_runs_every_partition_and_empty_input_through_the_owner` (9) | restated |
   | Build 133's load | its scenarios: load accepts what it can lower (10), two rules forwarded together (11), distinct bound parameters forwarded (12), a 65,536-column step refused (13), load accepts a rule set (42), a keyless join loads (43), a 65-column definition loads (44); `use_case_test::*` (14), `orders` (15), `unrun` (16), `words` (17) | restated |
   | Execution_domain rows | rules (41) in load | restated |
   | Programs is sealed and shared | Programs compile_fail doctest (23, restated); `programs_is_send_sync_and_shares` (24); `nothing_changes_after_load` (25); `seed_words_are_the_declared_words` (34) | restated / new |
   | Load's mechanisms | `observing_rule_reuses_producers` (26, M11), `one_bad_rule_refuses_only_itself` (27), `lowerable_typed_fault_runs` (28), `each_rule_keeps_its_load_time_plan` (32), `admission_flags_as_build_139` (33, M48), `one_lowering_per_catalog_group` (40, M9) | new |
   | Bind | `crossings_equal_tip` (29, a fixture rule set with the expected values in the test), `reads_unclaimed` (30), `two_binds_give_equal_reads` (31), `a_failed_prepare_refuses_the_binding` (35), `bound_plan_shares_equal_steps` (36), `binding_refusals_keep_their_sentences` (37), BoundPrograms compile_fail doctest (38), clause_only_tree_need (46) | new |
   | Measuring | `load_enters_its_points` (39, fixture Parse and Lower over the local recorder), `programs_enters_every_point` (45, tests/points.rs) | new |

   Not here (ledger L43): `hosted_union_by_name` is inbound/lint's (lint splits a call by declaration set); "a
   vocabulary that states a fixed name twice is refused, naming it" is outbound/language's (fixed names are checked
   where the language is linked).
   The load and bind contracts cross once per compatible group and language, outside file loops.

6. PROFILE
   MAY IMPORT: table, symbols, relations, operators, ryoql, plan, measure.
   TAKES INSTRUMENTS: `LoadService::new`, `BindService::new`: each `I: ryo_measure::instruments::interface::Instruments`
      (generic, never dyn), or `E::Instruments` of its environment; the edge hands a clone of its adapter
      (`ryo_measure::InstrumentsOff` in the product and gate images)
   POINTS: `programs.load` (`Load`, Load::load); `programs.load.parse` (`LoadParse`, around the injected Parse);
      `programs.load.lower` (`LoadLower`, around the injected Lower; plan's points nest inside);
      `programs.load.assemble`
      (`LoadAssemble`, assembling Programs including vocabulary seed traversal); `programs.bind` (`Bind`, Bind::bind);
      `programs.bind.rule` (`BindRule`, one
      rule bound)
   At LoadAssemble once per emitting rule and BindRule once per attempt after partial refusal mapping, call
   Instruments::outcome with typed ryo_measure::instruments::service::outcome_literal(b"accepted") or ryo_measure::instruments::service::outcome_literal(b"refused").
   NOT MEASURED AT A POINT: each place below is per token or has no work of its own; measured out of process by crate
      Each rule's text recorded in the step ledger: none: dropped with the ledger (dormant since d93a15aab4). No point
         replaces it, because no point is per rule text in this crate
      A literal alternative interned while binding: none: per-token
   SWAPPABLE PARTS: Parse, Lower, Prepare and Terms, swappable at load -> `ryo_ryoql::Parse`, `ryo_plan::Lower`,
      `ryo_operators::Prepare`, `ryo_relations::Terms` (through LoadEnv); bind takes
      `ryo_plan::Lower`, `ryo_operators::Prepare`, `ryo_relations::Catalog` (through BindEnv)
   OWNS: P38
   BENCH: benches/performance.rs (divan, harness = false) through the public constructors.
      A local BenchEnv implements LoadEnv and BindEnv. It supplies ParseService,
      `LowerService`, `PrepareService`, `CatalogService` and `TermsService` composed as the SDK edge composes them,
      every adapter set to `ryo_measure::instruments::service::off()`. The microbench_loader probe checks the constructor
      `LoadService::<BenchEnv>::new(parse, lower, prepare, terms, kit)`.
      N = 64 and 4N = 256 generated `select` rules (`rule_<k>`, no pack read); `load/rules`, `bind/rules`, each at N and
      4N printing ns-per-element, ns-per-element-4n, growth-percent. load/rules calls loader.load(request);
      bind/rules calls binder.bind(&programs, request, &mut words) with N or 4N real attempted bindings.
      Compare both sizes to the corresponding performance/programs lock entries at the same worker count.
   LANDING GATE: none (no per-step point)
   DONE WHEN: I10, I11, I12

7. HOLD THE PERFORMANCE

   | Perf gain it carries (perf-gains.tsv row) | Where it lives in this crate | What in the interface it depends on |
   |---|---|---|
   | 1: each catalog group lowered in one call; the cut once (start-up 341.3 -> 317.9 ms) | load/service.rs | `Load::load` takes every pack; `Programs::cut(rule)`, never per source or file |
   | 8: one lowering per catalog group of two or more rules, as `prepare_many` (888 -> 586 M instructions) | load/service.rs | `LoadRequest.packs`, one `Lower::lower` |
   | 25: in process, no encoded plan (django 166.1 -> 77.6 ms) | load/service.rs, bind/service.rs | `Load::load` and `Bind::bind` call `Lower::logical` and `Prepare::prepare` in process |
   | 32: filters compiled once and kept, not per file (cold-list django 2.144 -> 0.961 s, then 0.419 -> 0.137 s on another base: not one chain) | operators (the node's bound record) | The owner prepares static file tests and literal patterns. Each worker binds regex selects on first ask and reuses them across files (upgrades.md §4). |
   | 41: per-node data flat (django 26.49 -> 18.14 CPU-s) | operators | graph built in `Bind::bind`; private records at worker first ask, shared records at owner preparation |

   | Upgrade | Gate on the built engine (upgrades.md sections 2–4; gate-outcome.md section 8.4) |
   |---|---|
   | 2 | Fastapi one-worker lowering/admission 1,470,823,231 → 544,088,380 Ir; SharedSteps::append 282,041 → 0; zero-file expansion::lets 594,731 → 272,001. Record residual split cost. Python startup and CPU1 beat NF. |
   | 3 | Fastapi zero-file 2,934,340,297 → 700,471,502 Ir on matched pack; remove RUF100 observer re-lowering (64 ms) and empty epoch (19 ms). Compare c63 startup_wall at fastapi 71.9 ms and dagster 74.1 ms; record residual typing against 103 ms separately. Hold TypeScript and Rust startup. |
   | 4 | Fastapi ten-worker owner preparation 1.637 → 0.351 CPU-s, 412 requirement_bindings at each worker count. Equal requirement_programs at one and ten on all eight workloads. Six-vs-one median Ir difference within matched shard-specific self NF, ordinary G1 independently. |
   | 4 whole fork | Pool-py pre-join driver, c63 pack: wall10 fastapi 0.276, Django 0.842, pandas 1.090, dagster 1.668 s. Wall10, CPU10, heap10 beat NF on these four; hold TypeScript/Rust. Attribute only shared preparation to §4. Keep the Tastemaker 7.3% join gain. Record any missed target as OWED. |

   | Mechanism | Implementation |
   |---|---|
   | M8, M10 | Bind on the owner using the selected language and actual bindings. |
   | M9, M11 | One lowering, split rules for closed work, producer ordinals from the same lowering. |
   | M48 | One admission per missing group from plan shapes. Lint skips empty epochs. |

   | Criterion | Command | Workload | Who |
   |---|---|---|---|
   | G1 crate and total | `PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 .../price-root-split.py <tag>` | fastapi, dagster, hono, ripgrep, root | Integrator |
   | G3 | `python3 .../price-malloc-calls.py <tag> $p` | the same five | Integrator |
   | Findings, start-up, ten-worker wall, peak (G2) | `images.sh` then `landing-gate.sh` | the gate's workloads, build 139's images | Integrator |
   | One-edit cells | the window-nine run of section 5 | the nine benches | Integrator |
   | Crate bench and profile | `cargo bench`, `benchmark-collector profile`, `profiling.py` | `load/rules`, `bind/rules` at N = 64 and 4N = 256 generated rules | Integrator |

   | Benchmark | What it proves for this crate | Command | Pass | Who |
   |---|---|---|---|---|
   | The crate's own `benches/performance.rs` (divan) | `load/rules`, `bind/rules` grow linearly; Asymptote `performance/programs` lock entries | `cargo bench --manifest-path crates/ryo/Cargo.toml -p idiomatic-sh-ryo-programs --bench performance -- --sample-count 3` | exits 0, prints ns-per-element, ns-per-element-4n, growth-percent per bench | Integrator |
   | Linter parity (Ruff 12,770 of 13,167, Oxlint 2,644 of 2,687, Clippy 1,015 of 1,015) | every rule still loads and binds to the same findings | `ONE_PATH_IMAGES=/workspaces/idiomatic-target/programs-landing-images TIP_TREE=$(git rev-parse --show-toplevel) TIP_PYTHON_PACK=$(git rev-parse --show-toplevel)/crates/ryo/crates/languages/idiomatic-sh-ryo-python/benchmarks/linters/ruff python3 /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/three-scores.py gate$(git rev-parse --short=9 HEAD)` (benchmarks/brief.md item 7) | prints `SCORES ruff 12770 of 13167 \| oxlint 2644 of 2687 \| clippy 1015 of 1015` | Integrator (once benchmarks joins) |
   | Per-rule compile and case times (P38, `bench-verify`) | `compile-ms`, `max-case-ms`, `total-ms` (Asymptote 1,742, 1,745, 1,744 entries) through `verify_cases` (benchmarks/sheet.md:518-520) | the benchmarks crate's `benchmark-collector bench` line (benchmarks/brief.md item 7) | each exits 0 with build 139's PASS, FAIL, DEFERRED counts | Integrator |
   | Landing gate | findings, start-up, ten-worker wall, peak | the images.sh + landing-gate.sh line of section 5 | prints "landing-gate: PASS" | Integrator |
   | 12-workload findings check | findings identical to build 139 | `bash /workspaces/ryo-poc-evidence/next/build/ports/short-check.sh $(git rev-parse HEAD)` | every step PASS, exit 0 | Integrator |
   | Bar-table window (window-nine) | one-edit cells (start-up is inside the findings-only edit) | the window-nine line of section 5 | each cell at build 139 or better within the fresh cell floor | Integrator |
   | Tastemaker benchmark capture | it reaches the real load through the SDK | run by benchmarks (.25) | unchanged | Integrator |
   | Price line by crate | G1: ryo_programs and the total | the PRICE_BY_CRATE loop of section 5 | within +0.2%, no BREACH | Integrator |
   | Allocator calls | G3 | the price-malloc-calls loop of section 5 | within +0.5% | Integrator |
   | Allocation / crossing tests | none: no cells; crossed once per compatible input group | n/a | n/a | n/a |

8. TASTEMAKER

   | Entry | What it holds |
   |---|---|
   | `crate-programs` | spec idiomatic.arch/crate, at crates/domain/idiomatic-sh-ryo-programs |
   | `domain-programs` | spec idiomatic.arch/domain; contracts = [], item-trait = [] |
   | `internal-package-allowlist` | this Cargo.toml: table, symbols, relations, operators, ryoql, plan, measure |
   | `static-domain-interfaces` | no `dyn Load`, `dyn Bind`, `dyn Parse` |
   | `env-beside-struct` | LoadEnv in load/service.rs, BindEnv in bind/service.rs |
   | `no-cell-copies` | the rule as drafted |
   | `crate-layers` | programs above plan, below language and scheduler |
   | `lint-path-never-checks` | programs never names `Check`, `check` or `check_parsed` |
   | `entry-traits-witnessed` | line 71, re-pointed to lint; no other old-path rule names programs |
   | `service-takes-instruments`, `instruments-composed-at-edge`, `no-local-timing` | tm-entries.md section 10c |
   | the domain spec's rules | `concept` 0.2.0 (an `interface.rs` with one trait named for its directory, a `service.rs` of impls only, values as `<value>/value.rs`), `domain-dependencies`, `no-hex-folders`, `root-declares`, `io-at-boundary`, `no-default-trait-methods`, `orphan-rust-files`, `hollow-artifacts` |

## 4. Checklist

| Line | This crate's pass condition | How to verify | Who |
|---|---|---|---|
| A1 | api.txt has USE CASES, PORTS, FACTORIES, then NO LONGER PUBLIC | api.txt section headings | Builder |
| A2 | one trait per concept | `Load` (load/), `Bind` (bind/); the rest reachable | Builder |
| A3 | each port declared by the crate that uses it | no port | Builder |
| A4 | an implementer has everything public | no port to implement; the stub compile builds | Builder |
| A5 | everything else private, with a reason | NO LONGER PUBLIC items are `pub(crate)` or gone (item 3) | Builder |
| A6 | one factory per adapter; only edges call factories | LoadService::new and BindService::new | Builder |
| A7 | built API equals api.txt | `cargo public-api` + `listing-diff.py ryo_programs` prints nothing | Builder |
| B1 | no public Option | `python3 C/checks/check-plain.py C` | Builder |
| B2 | no bare primitives | the same script | Builder |
| B3 | one definition per concept | `python3 C/checks/check-types.py C` | Builder |
| B4 | enums list variants, structs fields | built listing equals api.txt | Builder |
| B5 | no layout word in a signature | no Rc, Vec of rows or column store in a signature (sheet section 9) | Builder |
| C1 | long-lived deps injected once through `new` | item 4 | Builder |
| C2 | no store in a method | `python3 C/checks/check-di.py C` | Builder |
| C3 | methods take only what they act on | `bind(&self, &Programs, BindRequest, &mut impl Intern)`: the dictionary lent within one call and passed down to `Prepare::prepare` (PATTERN.md REQ-PAT-9) | Builder |
| C4 | injected types generic; one env trait | `LoadEnv`, `BindEnv` (form B) | Builder |
| C5 | no `dyn` on a domain trait | `git grep -n 'dyn ' -- src` prints nothing | Builder |
| C6 | only edges name concrete implementations | production compositions only on the edges | Builder |
| C7 | a test drives the crate through fakes | `lowerable_typed_fault_runs` (fixture Parse), `load_enters_its_points` (fixture Parse, Lower), `a_failed_prepare_refuses_the_binding` (fixture Prepare) | Builder |
| D1 | spec matches namespace | `domain-programs` = idiomatic.arch/domain | Integrator (tm check) |
| D2 | files are concept dir + primitive | `python3 C/checks/check-files.py C`; your tree equals item 1 | Builder |
| D3 | behaviour is one trait in interface.rs, impl in service.rs, no I/O | load/, bind/ | Builder |
| D4 | no file over the length rule; no catch-all names | Tastemaker | Integrator (tm check) |
| D5 | imports only allowed; IMPORTS = MAY IMPORT | the `cargo tree` line of section 5; `check-graph.py` | Integrator |
| E1 | no open tm-entries.md section 5.15 row | V6, V20, V45, V81 FIXED | Builder |
| E2 | crate-programs and its spec entry at the new path | tm-entries.md:140-141 | Builder |
| E3 | rules with old paths re-pointed | `entry-traits-witnessed` (line 71) | Integrator (tm check) |
| E4 | new rules drafted | static-domain-interfaces, env-beside-struct, no-cell-copies; the programs manifest declares zero features | Builder |
| F1 | every live gain names a listing item | item 7 table | Builder |
| F2 | hot data stays in the store | n/a: the crate holds no cell; `BoundPrograms` reads are borrowed | n/a |
| F3 | allocation and crossing tests where hot data is touched | n/a: no hot data; crossed once per compatible input group | n/a |
| F4 | gate cells, bar-cell rule, G1, improvements stated | section 2 and item 7 (upgrades 2–4) | Builder |
| G1 | every benchmark reaching this crate still builds and measures the same | item 7; sheet 8 | Integrator |
| G2 | stderr keys and tracing events still produced | `clocks.prepare` around load (batch.rs:223/:235) and around `Bind::bind` during owner preparation before spread (check_session.rs:914/:991) still fed, through the points read by the run-counter adapter in the measuring images | Integrator |
| H1 | Owns is one thing | sheet section 1 | Builder |
| H2 | each lever changeable inside the crate | rows 1, 8 (L4), L2, L3 in load/service.rs (levers.md:47-49 ONE-CRATE); L7 through `Bind` (a build upgrade, D7) | Builder |
| H3 | Self-contained tests | Match both dependency lists to IMPORTS and inspect local mocks. | Builder |
| H4 | Minimal public surface | Check callers and signature types against the sheet surface audit. | Builder |
| I1 | no open choice; DONE WHEN lines are commands | `python3 C/checks/check-workorders.py C` | Builder |
| I2 | moves.tsv covers every file | `coverage.py`; 67 rows accounted for in item 2 | Builder |
| I3 | tests.tsv carries every old test or says why | item 5 (46 rows) | Builder |
| I4 | every DONE WHEN command runs as written | section 5: values, not prose; result after each | Builder |
| I5 | contracts compile together | stub workspace 0 errors 0 warnings | Builder |
| J1 | quoted signatures match the code | `check-quotes.py` | Builder |
| J2 | no trait without a fate | `check-ledger.py` | Builder |
| J3 | spec matches the listing | spec.md 5.3: the adapter in both `new`s, `Prepare` in both environments; 5.4: `ProgramsPoint`, `RuleRefusal::Module`, `Programs::{plan, bases, hosted, admission}`, `Admission`, `BoundPrograms::node` | Builder |
| K1 | dataflow.dot nodes and edges match | Bind, BindEnv, BindService(::new), Load, LoadEnv, LoadService(::new) (dataflow.dot cluster_ryo_programs); each service implements its trait | Builder |
| K2 | dataflow.py passes | `python3 C/checks/dataflow.py` | Builder |
| K4 | fit probes exercise moved calls | Compile fit.rs with warnings denied; run the corresponding tests.tsv cases at I1 | Builder, Integrator |
| K3 | composition probe type-checks | stub workspace with the probe, 0/0 | Builder |
| L1 | no language concept | `leaks.py`; the kind tests use a fake language (checks/leaks.py) | Builder |
| L2 | no linter or benchmark rule concept | `leaks.py` | Builder |
| L3 | relations and words come from a language | relations enter as `LinkedLanguage` data | Builder |
| L4 | no benchmark pack read | `leaks.py`, `check-graph.py` | Builder |
| M1 | new semantic families need no contract change | `InputSource`, `Supply`, `RuleReads` name relations by catalog value | Builder |
| M2 | nothing assumes a parser-filled relation | `Supply::{Embedded, Filled, Tree, Unavailable}` | Builder |
| M3 | repository-wide answers reach rules | `InputSource::Project`; `Programs::cut` | Builder |
| M4 | a whole-program phase could be added | load (per group) and bind (per load/language) are separate calls | Builder |
| M5 | nothing semantic folded or dropped | `RuleReads.tree` keeps every `TreeNeed` | Builder |
| N1 | wall time | crate profile `P1-wall` | Integrator |
| N2 | CPU time | crate profile `P2-cpu` | Integrator |
| N3 | phase clocks | n/a: OWNS P38 only; produces no phase clock | n/a |
| N4 | start-up keys | n/a: start-up not owned (profiling.md section 3, P4 n) | n/a |
| N5 | warm and one edit | n/a: not owned (P5 n) | n/a |
| N6 | CPU samples | finite positive ryo_programs P6-samples in each exercising lint workload | Integrator |
| N7 | off-CPU per point | clock rows carry `off_cpu_ns` | Integrator |
| N8 | call time per point | clock rows carry `calls cpu_ns self_cpu_ns wall_ns` | Integrator |
| N9 | latency distribution | clock rows carry `p50_ns p90_ns p99_ns max_ns` | Integrator |
| N10 | thread utilisation | n/a: runs no workers | n/a |
| N11 | start-up by crate | `P12-startup-ir` lists ryo_programs | Integrator |
| N12 | instructions, G1 +0.2%, PRICE_BY_CRATE command | the PRICE_BY_CRATE loop of section 5 | Integrator |
| N13 | inclusive instructions and calls | `P14-inclusive`; counts rows carry `calls` | Integrator |
| N14 | cache misses | `P15-cache-misses` | Integrator |
| N15 | branch mispredictions | `P16-branch-misses` | Integrator |
| N16 | hardware counters | cycles and IPC, or `unsupported` | Integrator |
| N17 | peak RSS | `P18-peak-rss` | Integrator |
| N18 | peak heap | `P19-peak-heap` | Integrator |
| N19 | heap at peak by crate | `P20-heap-at-peak` | Integrator |
| N20 | allocator calls, G3 | `P21-alloc-calls`; separate one-worker allocator-process captures carry allocs at every entered point; the malloc loop of section 5 | Integrator |
| N21 | allocated bytes | `P22-alloc-bytes`; rows carry `alloc_bytes` | Integrator |
| N22 | allocations independent of N | n/a: not on the per-file path | n/a |
| N23 | cell crossings | n/a: touches no cell | n/a |
| N24 | retained bytes | n/a: keeps no answers past the run | n/a |
| N25 | page faults | the crate's profile reports them | Integrator |
| N26 | context switches | the crate's profile reports them | Integrator |
| N27 | CPU migrations | the crate's profile reports them | Integrator |
| N28 | system calls by crate | `P29-syscalls`: 0 (domain) | Integrator |
| N29 | file bytes by crate | `P30-io-bytes`: 0 (no I/O) | Integrator |
| N30 | kept-store size | n/a: keeps no records | n/a |
| N31 | session counters | n/a: feeds no CHECK_SESSION key | n/a |
| N32 | node counters | n/a: counts no node runs | n/a |
| N33 | rows in and out | counts rows carry rules in and out at `programs.load` | Integrator |
| N34 | outcomes | LoadAssemble and BindRule each emit typed accepted/refused outcomes; exact mixed counts in tests.tsv | Integrator |
| N35 | growth at N and 4N | BENCH line of item 6 | Integrator |
| N36 | micro-bench of every use case through public `new` with `ryo_measure::instruments::service::off()` | `load/rules`, `bind/rules` | Integrator |
| N37 | per-rule compile and case times | `compile-ms`, `max-case-ms`, `total-ms` still run (item 7) | Integrator |
| N38 | binary size by crate | P39-binary-bytes from build profile for every image linking ryo_programs | Integrator |
| N39 | compile time by crate | P40-compile-s in build profile for the actual programs Cargo compilation unit | Integrator |
| N40 | tool: clock | clock row per point in the metered run; none with InstrumentsOff | Integrator |
| N41 | tool: allocations | allocations row per point | Integrator |
| N42 | tool: counts | counts row per point; `programs_enters_every_point` passes | Builder (test), Integrator (run) |
| N43 | tool: trace | a trace span per point | Integrator |
| N44 | tool: instructions | Callgrind trace at the points holds only them | Integrator |
| N45 | tool: samples | point markers in the perf run | Integrator |
| N46 | tool: heap | heap row per point | Integrator |
| N47 | tool: hardware | hardware row or `unsupported` | Integrator |
| N48 | run counters only through the adapter | n/a: reads no run counter itself | n/a |
| N49 | every service `new` takes the adapter, generic | LoadEnv::Instruments and BindEnv::Instruments; `profiling.py static domain/programs` | Builder |
| N50 | `ProgramsPoint` and its From on the listing; no `PointName(` outside types.rs | load/types.rs maps ProgramsPoint through PointName::from | Builder |
| N51 | no point in a per-token loop | NOT MEASURED AT A POINT lines of item 6 | Builder |
| N52 | swappable parts injected | Parse, Lower, Prepare, Terms (LoadEnv); Lower, Prepare, Catalog (BindEnv) (spec.md section 9 constructors) | Builder |
| N53 | only edges pick the tools | no `ryo_profile`, real tool, clock or span in src; `profiling.py static` | Builder |
| N54 | zero cost off | gate images compose `InstrumentsOff`; G1 and G5 at the gate | Integrator |
| N55 | per-step points have a landing gate | n/a: no per-step point | n/a |
| N56 | brief has its PROFILE item | item 6; `profiling.py static domain/programs` prints nothing | Builder |
| N57 | IMPORTS and MAY IMPORT name measure | sheet.md section 9 IMPORTS; item 6 MAY IMPORT | Builder |
| N58 | no withdrawn design on the listing | `profiling.py static` (no ledger, no `Timed<T>`) | Builder |
| N59 | complete profiles and raw receipts | I11 and I12; every applicable source, unit, component and entered point verified | Integrator |

## 5. Done when

9. DONE WHEN:

Start Bash in the product repository root. Use the prepared manifest and built tools on PATH.
The integrator first collects the matched files-mode pricing traces for this revision (gate-nocopy §8.1),
the verified replay configuration, and benchmarks I14 images. Use the same shell for these checks.

```bash
set -euo pipefail
C=/workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts
S=/workspaces/ryo-poc-evidence/next/build/one-engine/scripts
TAG=$(git rev-parse --short=9 HEAD)
CAP=$(mktemp -d)
```

### Builder checks (in your worktree, against the stubs; these finish the bead)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| B1 | the crate compiles with every warning as an error | `RUSTFLAGS=-Dwarnings cargo check --manifest-path crates/ryo/Cargo.toml -p idiomatic-sh-ryo-programs --all-targets --all-features --offline` | exits 0 with no warning |
| B2 | normalized declarations match api.txt and downstream paths compile | see B2 below | empty diff and successful downstream check |
| B3 | every test that reaches no stub body passes | `cargo test --manifest-path crates/ryo/Cargo.toml --all-features -p idiomatic-sh-ryo-programs --no-fail-fast` | none ignored; each failing test panics at a stub's `todo!()` (a path under the stub workspace) and build-notes.md lists it by name as STUB-GAP |
| B4 | no shared mutable state in the crate | see B4 below | prints nothing |
| B5 | the PROFILE item and the listing agree | `python3 $C/checks/profiling.py static domain/programs` | prints nothing |

```bash
# B2: compare every canonical path, root re-export, signature and bound on the built library.
cargo +nightly rustdoc --manifest-path crates/ryo/Cargo.toml -p idiomatic-sh-ryo-programs --all-features --lib --offline --target-dir "$CAP/doc" -- \
  -Z unstable-options --output-format json
python3 "$C/checks/listing-diff.py" ryo_programs "$CAP/doc/doc/ryo_programs.json" "$C"
# Empty diff and exit zero. Compile the downstream bench and private service tests against that library.
cargo check --manifest-path crates/ryo/Cargo.toml -p idiomatic-sh-ryo-programs --all-targets --all-features --offline
cargo clippy --manifest-path crates/ryo/Cargo.toml -p idiomatic-sh-ryo-programs --all-targets --all-features --locked --offline -- -D warnings
# Both exit zero with zero warnings.
# B4: no lazy cell, lock or shared pointer: Programs is fixed after load and shared by clone.
if git grep -nE 'OnceLock|Mutex|RefCell|Rc<' -- crates/ryo/crates/domain/idiomatic-sh-ryo-programs/src; then
  exit 1
else test "$?" -eq 1; fi
# No matches, exit zero.
```

### Integrator checks (bead .26, when the crate joins the integration branch; not yours)

These need real dependencies, the tree-built tm or images (BUILD.md section 3 step 3 says why).

| ID | Proves | Command | Passes when |
|---|---|---|---|
| I1 | all local tests run against programs with locally mocked collaborators | `cargo test --manifest-path crates/ryo/Cargo.toml --all-features -p idiomatic-sh-ryo-programs` | every row whose destination is in this crate passes, by name, none ignored; both compile_fail doctests fail to compile |
| I2 | the crate imports exactly its seven Ryo crates | see I2 below | prints exactly measure, operators, plan, programs, relations, ryoql, symbols, table |
| I3 | build 139's per-rule program, schedule and binding are gone | see I3 below | prints nothing |
| I4 | Tastemaker passes on the item 8 entries | `tm check crates/ryo` | zero violations on the crate placements |
| I5 | instructions within +0.2% of build 139 (gate G1) | see I5 below | total ≤ +0.2% on all five; individual programs ≤ +0.2% wherever its baseline share is at least 1%; no BREACH |
| I6 | allocator calls within +0.5% of build 139 (gate G3) | see I6 below | MALLOC no more than +0.5% on each and no BREACH line |
| I7 | findings, start-up, ten-worker wall and peak (G2) hold | see I7 below | prints "landing-gate: PASS" (findings equal build 139's; the cells within build 139's noise floor, gate-outcome.md) |
| I8 | the one-edit, ten-worker and start-up cells hold | see I8 below | each cell's median no worse than build 139's x (1 + NF) (gate-outcome.md, NF from fresh self-window) |
| I9 | the twelve workloads' findings equal build 139's | `bash /workspaces/ryo-poc-evidence/next/build/ports/short-check.sh $(git rev-parse HEAD)` | prints PASS for every step and exits 0 |
| I10 | the crate bench runs at N and 4N | `cargo bench --manifest-path crates/ryo/Cargo.toml -p idiomatic-sh-ryo-programs --bench performance -- --sample-count 3` | exits 0 and prints positive per-element times at 64 and 256 plus growth-percent for both registered operations, within keyed locks |
| I11 | build, bench, exercising lint and zero-file profiles | see I11 below | exit zero with raw receipts and by-crate.json in each distinct directory |
| I12 | joined measures and actual point outputs | see I12 below | exit zero, no diagnostics, every required point/tool/target and raw artifact verified |

```bash
# I2: the crate's direct Ryo dependencies.
cargo tree --manifest-path crates/ryo/Cargo.toml -p idiomatic-sh-ryo-programs --edges normal --depth 1 |
  grep -o 'idiomatic-sh-ryo-[a-z_-]*' | sed 's/^idiomatic-sh-ryo-//' | sort -u
# Output, one per line: measure operators plan programs relations ryoql symbols table.
# I3: build 139's names of the moved code appear nowhere.
if git grep -nE 'check_session::(Program|Schedule|bind|Bound)|fn (from_typed|prepare_rules|prepared_rule)\b' \
  -- 'crates/ryo/**/*.rs'; then exit 1; else test "$?" -eq 1; fi
# Exit zero, no matching Rust definitions or uses.
# I5: instruction counts by crate on each gate workload, compared with build 139.
for p in fastapi dagster hono ripgrep root; do
  PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 $S/price-root-split.py "$TAG"
done
# I6: allocator calls on each gate workload, compared with build 139.
for p in fastapi dagster hono ripgrep root; do
  python3 $S/price-malloc-calls.py "$TAG" "$p"
done
# I7: build the images, then the landing gate against build 139.
bash /workspaces/ryo-poc-evidence/next/build/ports/images.sh $(git rev-parse HEAD) \
  /workspaces/idiomatic-target/programs-landing-images && \
  bash /workspaces/ryo-poc-evidence/next/build/ports/landing/landing-gate.sh $(git rev-parse HEAD) \
    $(git rev-parse --show-toplevel) /workspaces/idiomatic-target/programs-landing-images
# I8: use the shared gate function to calibrate, collect three alternating passes and compare.
test -r "$C/gate-outcome.md"
source <(sed -n '/^gate_window() (/,/^)/p' "$C/gate-outcome.md")
gate_window /workspaces/idiomatic-target/programs-landing-images "$(git rev-parse HEAD)"
# GATE-COMPARE PASS, exit 0. Exit 2 requires fresh candidate/reference arms; exit 1 fails.
# I11: collect build evidence first, then the Off bench, exercising workloads and matched zero-file runs.
benchmark-collector build-profile --out "$CAP/build"
benchmark-collector profile crate:ryo_programs --by-crate --observers all --out "$CAP/bench"
for pair in vec:fastapi vec:dagster vec_ts:hono vec_rust:ripgrep tm:root; do
  image=${pair%:*}
  work=${pair#*:}
  benchmark-collector profile "image:$image" "$work" --by-crate --observers all --out "$CAP/$work"
  benchmark-collector profile "image:$image" zero-file --by-crate --observers all --out "$CAP/$work-0"
done
# Exit zero. zero-file runs the matching startup pack with no files (empty replay manifest for tm).
# Check raw captures and nonempty by-crate.json in each output.
# I12: use each workload's own run, build and zero-file receipts, then check the actual measured image.
for work in fastapi dagster hono ripgrep root; do
  python3 "$C/benchmarks/verify.py" matrix-set "$CAP/build" "$CAP/bench" "$CAP/$work" "$CAP/$work-0" ryo_programs
done
benchmark-collector profile image:vec_metered fastapi --by-crate --observers native --out "$CAP/metered"
python3 "$C/benchmarks/verify.py" meter "$CAP/metered"
python3 "$C/benchmarks/verify.py" clocks "$image_dir" .
# Exit zero and no verifier diagnostics; the metered twin produces meter.txt and a finalized trace.
mkdir "$CAP/input"
printf '%s\n' 'fn main() {}' > "$CAP/input/main.rs"
query=(query run --root "$CAP/input" --text 'let f = select name, file, span from "function"; emit f subject file key(span);')
for tool in allocations heap; do
  taskset -c 4 ryo-profile-alloc --tool "$tool" "${query[@]}" > "$CAP/$tool.out" 2> "$CAP/$tool.meter"
done
# Each exits zero with its own allocator receipt and positive calls for every entered point.
valgrind --tool=callgrind --collect-atstart=no --callgrind-out-file="$CAP/ir" \
  ryo-profile --tool instructions "${query[@]}" > "$CAP/instructions.out" 2> "$CAP/instructions.meter"
mkfifo "$CAP/control"
perf record -D -1 --control="fifo:$CAP/control" -o "$CAP/perf.data" -- \
  ryo-profile --tool samples --perf-control "$CAP/control" "${query[@]}" > "$CAP/samples.out" 2> "$CAP/samples.meter"
# Both exit zero on the controlled Linux host; nonempty collected Ir and raw perf samples are required.
for tool in allocations heap instructions samples; do
  cmp "$CAP/$tool.out" "$CAP/allocations.out"
  for point in load load.parse load.lower load.assemble bind bind.rule; do
    awk -F '\t' -v p="programs.$point" -v t="$tool" \
      '$1=="METER" && $2==p && $3=="ryo_programs" && $4==t {n++} END {exit n!=1}' "$CAP/$tool.meter"
  done
done
# Equal answers; exactly one matching row for each of the six points per dedicated tool.
test -s "$CAP/ir" && test -s "$CAP/perf.data"
# Exit zero; inspect both original raw captures against the point regions as specified below.
```

I12 also checks the original profile receipts per REVIEW-CHECKLIST §7 and profiling §9.2. Reject missing input,
wrong kind, library, target, unit or component, zero or nonfinite P6 samples, duplicate rows and diagnostics.
Compare P12 to zero-file Ir, P21 to allocator edges, P39 to symbol bytes in every linked image and P40 to the
actual Cargo timing unit. Check each entered programs point against its fixture. Require exactly one row per
emitting library, point and applicable tool, balanced positive calls and the expected outcomes. Verify the five
combined tools in the metered run, including paired trace events. Use separate one-worker allocator and heap
processes, controlled Callgrind and controlled perf with the child FIFO. Require allocs and alloc_bytes, heap
snapshots, positive collected Ir and raw samples. Require zero tool rows on the Off twin with equal answers.

## 6. If the work order is wrong

1. Stop on that item only.
2. Write the exact fix (file, line, replacement text) in C/domain/programs/build-notes.md.
3. Carry on with the rest. The PM folds the fix into the contracts; never edit them yourself.

## 7. Do not

10. DO NOT:

| Rule |
|---|
| add a public item that is not in api.txt; remove no contract |
| cache plans across calls |
| bind separately in each worker |
| merge outside Lower::logical or use rule ordinals as actual binding identities |
| let an observer prevent batching two independent rules of its catalog |
| parse or lower producer text again for an observer |
| give load or bind an error type |
| keep the dictionary past one `bind` call |
| import language or executor |
| hold Parse, Lower, Prepare or the measuring adapter as `dyn` |
| use `Option` in a public signature, a bare primitive, or `#[allow]`, `#[expect]` or an allowlist entry |
| time, count or trace anything outside the injected adapter; import ryo_profile; build an adapter or a tool inside the crate |
| put a point inside a per-cell, per-row, per-element or per-token loop |
| touch anything outside your crate folder, the files moves.tsv names, and build-notes.md; edit a contracts page |
| `rm` with a glob |
