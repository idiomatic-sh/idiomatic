# Build domain/programs

BEAD: ryo-fmx3.1.13.23.5.11            WORKTREE: /workspaces/ryo-build/programs
BRANCH: claude/ryo-tree-programs            PR BASE: claude/ryo-tree-plan
CRATE: crates/ryo/crates/domain/idiomatic-sh-ryo-programs  (library ryo_programs)

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.5.11 | this build (the BEAD line above) | open |
| ryo-fmx3.1.13.23.4.171.12 | the spec this build follows (spec.md section 0) | open |
| none yet | any follow-up found while building (one per item in build-notes.md) | none |

## 1. Inputs

The crate takes a lint call's rules as text and lowers them once per call (`Load::load`), as build 139 admits them: it
answers `LoadedRules`, the accepted rules as one fixed `Programs` (each rule's own plan prepared once at load, its cut,
emit, host relations and admission flags, the frozen seed words) and each refused rule with its typed reason. Then, once
per worker and language, at the worker's first file of that language, `Bind::bind` binds the rules that worker needs
and merges them into the worker's own plan (`BoundPrograms`), as build 139's visit does before its first file. Callers:
inbound/lint calls `load` once per call and reads `Programs::admission`, `hosted` and `emit`; application/execute calls
`bind`; application/screen reads `Programs` and `BoundPrograms`; application/project runs `Programs::plan(rule)` in the
cross-file run. `LoadService::new` is handed ryoql's `Parse`, plan's `Lower`, operators' `Prepare` and the measuring
adapter; `BindService::new` is handed plan's `Lower`, operators' `Prepare` and the measuring adapter.

The build moves build 139's mechanisms behind the contract, never redesigned (mechanisms.md): M8 binding and the
reader-plan merge run per worker at its first file of a language (decision 2), each node's bound record at its first ask
(operators; decision 15); M9 plans lowered per catalog group and split per query, each rule's own plan prepared at load
(decisions 3, 7, 12); M10 language facts asked at the worker's first file of a language (decision 5); M11 an observing
rule's producers carried with their text (decision 4); M48 plan computes the cut and `load` the admission flags lint
reads (decision 13).

Paths used below: C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts; B133 =
f0219b3b3:crates/ryo/crates/engine/src, X = 2a207464c:crates/ryo/crates/executor/src, M =
f4ae3bd802:crates/ryo/crates/execution.

| File | What it gives you |
|---|---|
| spec.md | what the crate is: contract, requirements, behaviour, decisions |
| api.txt | the exact public interface (133 lines above `# NO LONGER PUBLIC`: 116 USE CASES, 0 PORTS, 17 FACTORIES) |
| moves.tsv | every file or range to move, from where, and how it changes (65 rows) |
| tests.tsv | every test that must pass (51 rows) |
| sheet.md | the evidence: 5a the call, 5b what a caller hands in, 5c what a load answers, 5d the prepared set, 5h domain pattern, 5t Files, 5r the design (M8 to M11 as the listing has them), 7 perf gains, 8 benchmarks, 9 checks, 10 decisions, Profiling |
| C/mechanisms.md | M8, M9, M10, M11, M48 |
| C/BUILD.md | the shared rules, the stubs (section 3 step 3), the lint settings, the PR stack |
| C/upgrades.md | The speed upgrades this crate carries are in `upgrades.md` sections 2, 3 and 4; they are part of this build, not later. |

Your dependencies are the generated stubs (BUILD.md section 3 step 3):

1. `git -C /workspaces/idiomatic-public-benchmark show 2a207464c:crates/ryo/Cargo.lock > <scratch>/Cargo.lock`
2. `STUB_LOCK=<scratch>/Cargo.lock python3 C/checks/stub-workspace.py C <out>`
3. Make the crate its own workspace root (an empty `[workspace]` table), each Ryo dependency an absolute path into
   `<out>`, build 139's lock beside it, resolved offline. Stubs have no `fixtures` feature: leave it off stub
   dev-dependencies.

| Dependency kind | Crates |
|---|---|
| Ryo crates imported (7) | idiomatic-sh-ryo-table, -symbols, -relations, -operators, -ryoql, -plan, -measure (the injected adapter) |
| Outside crates | none |
| Dev | idiomatic-sh-ryo-measure with features ["fixtures"] (RecordingInstruments); divan =0.1.21 |
| Never | language (languages enter as `LinkedLanguage` data), executor |

Decisions in force (spec.md section 10; DECISIONS.md 8.1 to 8.15):

| # | Decision |
|---|---|
| 1 | one load per lint call; lint may keep `Programs` for an equal next call; no plan cache in programs |
| 2 | reads and the reader plan bound per worker and language, at its first file of that language, by `Bind::bind` (M8) |
| 3 | plans split per query at load, merged per worker by `Lower::logical` (M9) |
| 4 | an observing rule's pack holds its producers with their text, parsed again (M11) |
| 5 | `LinkedLanguage` is the language's facts as data, asked at the worker's first file of a language and handed to `Bind::bind`; at load only its kinds and declarations are read (M10) |
| 6 | host declarations merged by name; a separate load per distinct shape (lint splits; its test is lint's) |
| 7 | lowered per catalog group as build 139, each rule its own plan (M9) |
| 8 | main's execution seam superseded, not carried |
| 9 | tests left behind on no-caller evidence are restated |
| 10 | `bind` takes the worker's dictionary as `&mut impl Intern`, lent within the one call and never kept, and passes it down to `Prepare::prepare` within that call (PATTERN.md REQ-PAT-9) |
| 11 | a `Prepare::prepare` fault at bind refuses every rule of the binding with `Operator(fault)`; `plan()` answers a plan of no node |
| 12 | each rule's own plan is prepared once at load (`Programs::plan`), with the host relations it names (`Programs::hosted`), for the cross-file run |
| 13 | `load` computes the admission flags (`Programs::admission`: `file_cells`, `sliced_host`, `file_inventory`, `layout`); plan computes the cut |
| 14 | `load` seeds `Programs::symbols` with the empty word, the links, the absent word and relations' declared terms; execute reserves each language's words |
| 15 | each node's bound record is made at its first ask, once per worker (operators; owner decision D1) |

## 2. Success criteria

| ID | Criterion | Pass | Command | Who |
|---|---|---|---|---|
| S1 | compiles clean | exits 0, no warning | `RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-programs --all-targets --all-features --offline` | Builder |
| S2 | public interface equals api.txt | prints nothing (133 listing lines) | `cargo public-api` and `listing-diff.py ryo_programs` (section 5) | Builder |
| S3 | no shared mutable state | prints nothing | `git grep 'OnceLock\|Mutex\|RefCell\|Rc<'` over src | Builder |
| S4 | every tests.tsv test passes | the 51 rows pass by name, none ignored; both compile_fail doctests fail to compile | `cargo test -p idiomatic-sh-ryo-programs` | Builder (stub run), Integrator (full run) |
| S5 | checklist A to N | every line PASS or `n/a` with its reason | section 4 | Builder, Integrator |
| S6 | findings identical to build 139 | "landing-gate: PASS"; 12 of 12 workloads equal | `landing-gate.sh` (findings step); `short-check.sh` | Integrator |
| S7 | G1 instructions, this crate | +0.2% or less against build 139 where at least 1% of build 139's total, on fastapi, dagster, hono, ripgrep, root (gate-nocopy.md:13, :70-73) | `PRICE_BY_CRATE=1 price-root-split.py`, `CRATE ryo_programs` | Integrator |
| S8 | G1 program total | +0.2% or less on the same five (gate-nocopy.md:13, :77-78) | the same run, `TOTAL` | Integrator |
| S9 | G3 allocator calls | no workload more than build 139 +0.5% (gate-nocopy.md:15, :88-96) | `price-malloc-calls.py` | Integrator |
| S10 | G2 peak | no workload worse than build 139 beyond its noise floor (gate-nocopy.md:14) | window (landing-gate) | Integrator |
| S11 | G4 holds | 0 test-only symbols in tm, vec, vec_ts, vec_rust (gate-nocopy.md:16) | `nm` | Integrator (gate .27) |
| S12 | start-up cells | zero-file start-up: dagster <= 299.1 ms x (1 + 2.21%), Django <= 298.0 x (1 + 2.69%), pandas <= 297.8 x (1 + 3.07%), fastapi <= 298.5 x (1 + 6.51%); hono, vite <= 27.4 x (1 + 3.20% / 1.43%); ripgrep, clap <= 21.7 x (1 + 1.65% / 1.26%) (gate-outcome.md section 8.4: :304, :311, :318, :325, :332, :339, :346, :353) | landing-gate, window-nine | Integrator |
| S13 | ten-worker wall cells | ten workers, CPUs 0-9: dagster <= 4,385.3 ms x (1 + 1.15%); Django <= 1,898.9 x (1 + 1.90%); pandas <= 2,141.9 x (1 + 2.58%); fastapi <= 807.1 x (1 + 3.95%); hono <= 189.6 x (1 + 5.32%); vite <= 328.7 x (1 + 10.55%); ripgrep <= 117.7 x (1 + 8.84%); clap <= 129.2 x (1 + 16.36%) (gate-outcome.md section 8.4: :300, :307, :314, :321, :328, :335, :342, :349) | landing-gate, window-nine | Integrator |
| S14 | one-edit cells | dagster <= 5,384.0 ms x (1 + 5.16%); Django <= 2,313.2 x (1 + 6.05%); pandas <= 2,524.6 x (1 + 9.25%); fastapi <= 835.8 x (1 + 1.77%); hono <= 55.9 x (1 + 25.57%); vite <= 70.2 x (1 + 8.94%); ripgrep <= 58.7 x (1 + 25.49%); clap <= 55.4 x (1 + 13.63%) (gate-outcome.md section 8.4: :303, :310, :317, :324, :331, :338, :345, :352) | window-nine | Integrator |
| S15 | bar-cell rule, every cell | no cell worse than build 139 beyond that cell's measured noise floor: build 139 re-measured in the same window, medians of three passes, NF from nf139 (never "+0.5%"); an expected improvement that does not show is OWED (gate-outcome.md:41-53) | `gate-window.py`, `gate-compare.py` | Integrator (join and gate) |
| S16 | per-step landing gate | n/a: this crate has no per-step point | n/a | n/a |
| S17 | expected improvement | none of its own in the move: the start-up cells are held at build 139 (nf139), never below it by this crate (gate-outcome.md section 8.6); one admission (levers L1, L2, M48), producers parsed once (L3, M11) and the frozen set (L7, row 13, M8) are gains the lift brings in through their seams after the move and before the merge (BUILD.md; owner decision D7) | n/a | Integrator |
| S18 | crate bench | prints the three growth measures for `load/rules`, `bind/rules` | `cargo bench -p idiomatic-sh-ryo-programs --bench performance` | Integrator (after .25 joins) |
| S19 | crate profile | by-crate.json written; no `MISSING` line | `benchmark-collector profile crate:ryo_programs` + `profiling.py outputs` | Integrator (after .25 joins) |

## 3. Steps

1. CREATE THE CRATE

   `Cargo.toml` (moves.tsv row 1): `[dependencies]` ryo_table, ryo_symbols, ryo_relations, ryo_operators, ryo_ryoql,
   ryo_plan, ryo_measure (packages idiomatic-sh-ryo-{table,symbols,relations,operators,ryoql,plan,measure}), no outside
   crate; `[dev-dependencies]` idiomatic-sh-ryo-measure with features ["fixtures"], divan =0.1.21; `[[bench]]`
   performance, path benches/performance.rs, harness = false; `[features]` none (no `fixtures`: no contract concept;
   callers take the real services). The src tree (sheet 5t Files; every `<dir>.rs` holds `mod` lines only):

   ```text
   idiomatic-sh-ryo-programs/
   ├── Cargo.toml                          # the manifest: the seven Ryo crates of item 1, no outside crate, the bench
   ├── benches/                            # benchmarks only; never built into the product
   │   └── performance.rs                  # divan: load/rules, bind/rules at N = 64 and 4N = 256
   ├── tests/                              # integration tests that need the crate's public face only
   │   └── points.rs                       # programs_enters_every_point over fixture Parse and Lower
   └── src/                                # the crate's code, one folder per concept
       ├── lib.rs                          # `mod load; mod bind;` and the flat pub use of the listed items
       ├── load.rs                         # mod lines of the load concept
       ├── load/                           # once per call: the call's rules lowered
       │   ├── interface.rs                # pub trait Load: Send + Sync { load } (infallible)
       │   ├── service.rs                  # LoadService<E>, LoadEnv { Parse, Lower, Prepare, Instruments }
       │   ├── service_test.rs             # the load rows of tests.tsv (the restated scenarios are rows here)
       │   ├── types.rs                    # request, language, refusal, admission types; ProgramsPoint
       │   ├── programs.rs                 # mod lines of the programs value
       │   └── programs/                   # the load's value
       │       ├── value.rs                # Programs (private fields, the reads, Clone shares, compile_fail doctest)
       │       └── value_test.rs           # Send + Sync; Clone shares; nothing changes after load
       ├── bind.rs                         # mod lines of the bind concept
       └── bind/                           # once per worker and language: the worker's rules bound
           ├── interface.rs                # pub trait Bind: Send + Sync { bind }
           ├── service.rs                  # BindService<E>, BindEnv { Lower, Prepare: Send, Instruments }, impl Bind
           ├── service_test.rs             # the bind rows of tests.tsv
           ├── types.rs                    # BindRequest, BindLanguage, RuleReads, FilledRead, InputSource, TreeNeed, BoundCrossing, BoundKey, BoundEmit
           ├── bound_programs.rs           # mod lines of the bound_programs value
           └── bound_programs/             # one worker's bound rules
               ├── value.rs                # BoundPrograms (private fields, compile_fail doctest)
               └── value_test.rs           # two binds give equal reads
   ```

   No errors.rs, constants.rs, collections/, fixtures/ or acceptance files. No OnceLock, Mutex, Rc or RefCell in the
   crate.

2. MOVE THE CODE (moves.tsv, 65 rows)

   Counts: 30 rewritten (13 of them new files, source `-`), 12 restored-133, 5 restored-main, 18 left behind = 65.

   | Destination | Rows | Source -> destination | Kind | What changes |
   |---|---|---|---|---|
   | Cargo.toml, lib.rs, module files | 6 | new (Cargo.toml, lib.rs, load.rs, load/programs.rs, bind.rs, bind/bound_programs.rs) | 6 new | dependencies as item 1; lib.rs `mod load; mod bind;` and the flat pub use |
   | load/interface.rs, types.rs, service.rs | 5 | B133 inbound/use_cases/load/{interface, types, use_case, service}.rs; B133 domain/lowering/types.rs 150-174 | 5 restored-133 | LoadUseCase -> `Load` (infallible, no LoadError); LoadSource::Pack goes ("we aren't shipping rule packs"); `LoadedRules { programs, refused }` minus matched; LoadUseCaseImpl -> `LoadService<E: LoadEnv>` (Parse, Lower, Prepare, Instruments); `RefusedRule`; LoadRefusal -> `RuleRefusal { Plan(PlanError), Operator(OperatorFault), UnknownRelation { name }, ProjectFacts { name }, NoEngineSchema, Module(UnreadFragment) }`, `Clone` |
   | load/programs/value.rs | 1 | B133 domain/programs/types.rs | restored-133 | `Programs`: private fields, its reads (`cut`, `emit`, `symbols`, `plan`, `hosted`, `admission`), Clone shares, Debug, pub(crate) construction, its compile_fail doctest |
   | load/service_test.rs (restored-133) | 6 | B133 load/{acceptance.feature, acceptance.rs, use_case_test.rs, use_case_test/{orders, unrun, words}/test.rs} | restored-133 | 4 of 12 scenarios restated as test rows over LoadService; the pack and statistics rows dropped |
   | load/ (from build 139) | 10 | X/check_session.rs 43-45, 56-69, 87-133, 250-263, 313-341 and 344-359; X/check_session/replay/batch.rs 82-148, 205-238; X/check_session/query.rs 40-80; X/check_session/refusal.rs 7-41, 43-70; X/check_session/named.rs 1-9, 30-38 | rewritten | Parameters -> `Parameter { name, value: PlanConstant }`; Program per (query, parameters) -> one `Programs` per load (requirements, a Mutex, go to application/screen; unknown_kind, a OnceLock, computed once in load); `Program::prepare`, `assemble`, `refuse_unknown_kind` done once in load, refusals typed; the per-session dedup goes (lint dedups per call, decision 1); `prepare_many`'s grouping and `Schedule::prepare`'s per-rule path as build 139 (M9), each rule's own plan prepared at load (decision 12); the admission flags (batch.rs 205-213) computed at load (decision 13); the declared shapes (`Catalog`, `declare_bases`) handed to plan; Query -> `RuleSource { rule, role, text, parameters, observes }` (digest -> outbound/cache); refusal sentences byte for byte ("unplanned query no caller gives {name}", ...) |
   | load/service_test.rs (from build 139 and main) | 6 | X/check_session/kinds_test.rs; M compile_rules use_case_test.rs 99-135, rule_compilation service_test.rs 40-174, compile_rules and prepare acceptance.feature, tests/boundary_contract/compiled_rules/test.rs | 1 rewritten, 5 restored-main | the 5 kind tests driven through load (a fake language, checks/leaks.py); main's rows restated ("A repeated rule id is refused" -> inbound/lint) |
   | load/programs/value_test.rs | 1 | new | new | Send + Sync; Clone shares; two loads give equal reads; nothing changes after load |
   | bind/ | 10 | X/check_session.rs 549-600, 601-706, 951-958 and 975-991; X/check_session/shared.rs 1-41, 64-84; X/finish.rs 490-497; X/check_session/named.rs 39-60; new interface, bound_programs/{value, value_test}, service_test | 6 rewritten, 4 new | Bindings, FactMask, requested_facts, Bound's per-rule, per-language half -> `RuleReads`; `bind` (reads, reads_unclaimed for a language with no parser) per worker and language at its first file of that language (M8): a host relation `InputSource::Hosted(HostedNumber)`, a relation the rule's `RuleSlice` lays out `InputSource::Project`, `ProjectFacts` only with no layout, a declared relation `InputSource::Named`; the per-visit merge -> `Lower::logical` inside `Bind::bind` (M9); `ReaderPlan`'s host aliasing (`add`, 17-40) by `HostedNumber` and `plan`/`finish` (64-84); Plan.emits -> `BoundEmit { node, subject, key }` by number |
   | tests/points.rs | 1 | new | new | `programs_enters_every_point` over test-local fixture Parse and Lower and `RecordingInstruments::new()` |
   | benches/performance.rs | 1 | new | new | the bench of item 6 (BENCH): `BenchEnv` over the real Parse, Lower and Prepare, `load/rules`, `bind/rules` at N = 64 and 4N = 256 |

   Rows: 6 + 5 + 1 + 6 + 10 + 6 + 1 + 10 + 1 + 1 = 47 moved, 18 left behind = 65.

   | Left behind | Rows | Why |
   |---|---|---|
   | B133 load/errors.rs (LoadError) | 1 | load is infallible: every failure is one rule's (refused) or one rule's on one language |
   | B133 load/fixtures.rs | 1 | no fixtures/: no contract concept; callers take the real LoadService |
   | B133 load/use_case_test/{orders, unrun, words}.rs | 3 | module files |
   | X/check_session/refusal.rs 73 (`Planned`) | 1 | becomes `LoadedRules.refused` |
   | X/finish/plan_load.rs 19-95 (IndexedSteps, StepInputs, from_typed) | 1 | replaced by plan's `logical` and operators' `prepare` inside load (per rule) and bind (per worker) |
   | 2a207464c execution_domain/src/domain/{rule_intent, rules, spelling}/** | 11 | no caller outside execution_domain at build 139 |

   Not here: lower.rs is ryoql's and plan's; batch.rs 149-204 is plan's (the cut); shared.rs 42-63 is plan's
   (`Lower::logical`), called from bind/service.rs; requirements and reader_declaration (check_session.rs 70-71, 86,
   134-143) are application/screen's; contribution.rs 1-320 (the projection and `Registry::identify`) is
   application/execute's (ledger L62); named.rs 10-29 (`Catalog::from_readers`) is inbound/lint's (ledger L73); the file
   half of Bound and the call of bind at a worker's first file of a language are application/execute's.

3. MATCH THE INTERFACE (api.txt, 133 lines)

   133 non-comment lines before `# NO LONGER PUBLIC`: 116 USE CASES, 0 PORTS, 17 FACTORIES (123 `pub` and 10 `impl`).

   | Group | Items |
   |---|---|
   | Use cases | `Load` (load), `Bind` (bind), each `Send + Sync` |
   | Load's types | LoadRequest, PackSource, RuleSource, Parameter, LinkedLanguage, DeclaredRelation, RelationSupply, Supply, LoadedRules, RefusedRule, RuleRefusal, Admission, HostFiles, HostSlicing, InventoryNeed, LayoutUse, `Programs` and its reads (`cut`, `emit`, `symbols`, `plan`, `hosted`, `admission`) |
   | Bind's types | BindRequest, BindLanguage, BoundPrograms and its reads (`plan`, `node`, `emit`, `reads`, `input`, `crossings`), RuleReads, FilledRead, InputSource, TreeNeed, BoundCrossing, BoundKey, BoundEmit |
   | Points | `ProgramsPoint` (6 variants, load/types.rs) and `impl From<ProgramsPoint> for ryo_measure::instruments::types::PointName` |
   | Ports | none |
   | Factories (not a contract) | `LoadService<E>` + `new(E::Parse, E::Lower, E::Prepare, E::Instruments)`, `LoadEnv`; `BindService<E>` + `new(E::Lower, E::Prepare, E::Instruments)`, `BindEnv` |
   | Must not be public (NO LONGER PUBLIC gives each reason) | LoadError, the load fixtures, `Programs`/`BoundPrograms` constructors (pub(crate)), build 139's `check_session::{Program, Schedule, bind, Bound}`, `from_typed`, `prepare_rules`, `prepared_rule` |

   How the services run (sheet 5r):

   1. Load, in order, once per call: each catalog parsed once (`Parse::modules`); packs formed as
      `Schedule::prepare_many` groups queries (a catalog's rules with no observation, two or more, one pack; every other
      rule its own pack; an observing rule's pack also holds each producer as an `Observed` rule with the producer's
      text, parsed again); one `Lower::lower` over the packs; per rule its own plan (`PlannedRule.steps`), bases,
      renders, emit, cut and slice; a load dictionary seeded with the empty word, the links, the absent word and
      relations' declared terms (`TermsService::declared_terms`); per rule `Lower::logical` over that rule alone
      (`WorkerRule { rule, given: [] }`) and `Prepare::prepare` into that dictionary (`Programs::plan`, decision 12; a
      fault refuses the rule with `Operator`); per rule the host relations it names (`hosted`) and its admission flags
      (batch.rs 205-213, `admission`); the dictionary frozen into `Programs::symbols`. No worker binding is made at
      load.
   2. Bind, in order, once per call: for each rule of `BindRequest.rules`, its load refusal or build 139's bind against
      `BindLanguage` (Claimed: the language's declarations and supplies; Unclaimed: build 139's parser None): a host
      relation `InputSource::Hosted(HostedNumber)`, a relation the rule's `RuleSlice` lays out
      `InputSource::Project(name)`, a project-scope relation with no layout `ProjectFacts`; crossing words interned into
      the dictionary given (a crossing's output is numbered by execute, L75); then `Lower::logical` over the bound
      rules, each a `WorkerRule` whose `given` holds one alias per distinct host table and per layout part (build 139's
      `ReaderPlan::add`, shared.rs:17-51) (keeping its `StepNodes` for `node`) and `Prepare::prepare` with the
      dictionary given; a rule `PreparedProgram::refused` names answers `Operator`, and a fault of the whole program
      refuses every rule of the binding and leaves `plan()` a plan of no node (decision 11). The dictionary is `&mut
      impl Intern`, lent within the one call and passed down to `Prepare::prepare`, never kept (decision 10, PATTERN.md
      REQ-PAT-9).

4. WIRE ITS DEPENDENCIES

   | Constructor | Takes | Composed by |
   |---|---|---|
   | `LoadService::<E>::new(E::Parse, E::Lower, E::Prepare, E::Instruments)` where `E: LoadEnv` | ryoql's `Parse` (`ryo_ryoql::Parse`); plan's `Lower` (`ryo_plan::Lower`); operators' `Prepare` (`ryo_operators::Prepare + Send + Sync`); the adapter (`ryo_measure::instruments::interface::Instruments`) | edges/sdk and edges/cli compositions; handed to inbound/lint |
   | `BindService::<E>::new(E::Lower, E::Prepare, E::Instruments)` where `E: BindEnv` | plan's `Lower`; operators' `Prepare` (`ryo_operators::Prepare + Send`); the adapter | the same edges; handed to application/execute (called at a worker's first file of a language) |

   All generic, no `dyn`. `LoadEnv` in load/service.rs and `BindEnv` in bind/service.rs (form B: other crates'
   services).

   | Never built or reached for by the crate | Instead |
   |---|---|
   | a parser, lowering or prepare of its own (`winnow()` and `lowered` were built in place at X/lower.rs:27, :141) | `E::Parse`, `E::Lower`, `E::Prepare` |
   | a `ReaderPlan` built in place | the injected `Lower::logical` |
   | a plan cache across calls; a store, scheduler or cache | lint may keep `Programs` for an equal next call |
   | a dictionary kept past one `bind` call | `&mut impl Intern`, lent per call |
   | a clock (the old `clocks.prepare` reads become points); a global, static, OnceLock, Mutex or singleton | `E::Instruments` (PATTERN.md section 7; `checks/check-di.py`, nothing excused) |

   No flags: no cargo feature (not even `fixtures`); no environment read; no mode or boolean argument that picks an
   algorithm; no cfg switch (cfg(test) only). Build 139's moved ranges hold no `env::var` and no feature; the state they
   held is replaced: `Program.requirements` (a Mutex) goes to application/screen, `Program.unknown_kind` (a OnceLock) is
   computed once in load. spec.md section 9 has no row for this crate. Swappable parts instead: the parser, the lowering
   and the prepare at load, the lowering and the prepare at bind. Relations' `TermsService` is a stateless unit service
   named where called (relations spec.md section 9), not a collaborator. Measuring: 6 points through the injected
   adapter, none per token; default compositions pass `ryo_measure::InstrumentsOff`.

5. WRITE THE TESTS (tests.tsv, 51 rows)

   Row numbers count the data rows of tests.tsv from 1, after the column header. 5 carried, 26 restated, 20 new = 51.

   | What it proves | Tests (tests.tsv row) | Kind |
   |---|---|---|
   | Kind refusals, through load | `a_parameter_nothing_is_bound_to_is_refused_by_name` (20), `a_word_for_a_kind_no_language_has_is_refused_with_the_languages_looked..` (21), `a_word_that_names_a_kind_is_not_refused` (22), `a_pattern_is_checked_against_the_kinds_and_not_as_a_kind` (23), `a_query_that_writes_no_kind_asks_no_language` (24) | carried |
   | Main's compile rows | `compiles_each_pattern_once` (1), `each_module_is_parsed_once_per_session` (2), `a_word_for_a_kind_no_linked_language_has_is_refused_before_any_file` (3), `an_index_past_the_rules_is_refused_with_the_count` (4), `a_blank_rule_never_reaches_the_compiler` (5), `blank_rule_is_refused_before_any_compile` (6) | restated |
   | Main's scenarios and boundary tests | Distinct rules compile (7), An empty request is prepared (8), A binding without its rule is refused (9); `public_compiled_independent_rules_keep_exact_per_rule_source_declarati..` (10, bind), `closure_runs_every_partition_and_empty_input_through_the_owner` (11) | restated |
   | Build 133's load | its scenarios: load accepts what it can lower (12), a shared sub-plan lowered once (13), bound values keep nodes apart (14), a 65,536-column step refused (15), load accepts a rule set (48), a keyless join loads (49), a 65-column definition loads (50); `use_case_test::*` (16), `orders` (17), `unrun` (18), `words` (19) | restated |
   | Execution_domain rows | `succeeds` (44, 45), `refuses` (46) | restated |
   | Programs is sealed and shared | Programs compile_fail doctest (25, restated); `programs_is_send_sync_and_shares` (26); `nothing_changes_after_load` (27); `seed_words_are_the_declared_words` (36) | restated / new |
   | Load's mechanisms | `observing_rule_parses_its_producers_again` (28, M11), `one_bad_rule_refuses_only_itself` (29), `typed_refusal_at_load` (30), `each_rule_keeps_its_load_time_plan` (34), `admission_flags_as_build_139` (35, M48), `one_lowering_per_catalog_group` (42, M9) | new |
   | Bind | `crossings_equal_tip` (31, a fixture rule set with the expected values in the test), `reads_unclaimed` (32), `two_binds_give_equal_reads` (33), `a_failed_prepare_refuses_the_binding` (37), `bound_plan_shares_equal_steps` (38), `binding_refusals_keep_their_sentences` (39), BoundPrograms compile_fail doctest (40) | new |
   | Measuring | `load_enters_its_points` (41, fixture Parse and Lower over RecordingInstruments), `programs_enters_every_point` (51, tests/points.rs) | new |
   | End to end and listing | start-up and ten-worker wall within build 139, the Tastemaker capture (43); the listing (47) | new |

   Not here (ledger L43): `hosted_union_by_name` is inbound/lint's (lint splits a call by declaration set); "a
   vocabulary that states a fixed name twice is refused, naming it" is outbound/language's (fixed names are checked
   where the language is linked).

   No allocation or crossing test of its own: the crate holds no cells and is crossed once per call (load) or once per
   worker and language (bind).

6. PROFILE
   MAY IMPORT: measure (idiomatic-sh-ryo-measure); dev: idiomatic-sh-ryo-measure with features ["fixtures"]
      (RecordingInstruments)
   TAKES INSTRUMENTS: `LoadService::new`, `BindService::new`: each `I: ryo_measure::instruments::interface::Instruments`
      (generic, never dyn), or `E::Instruments` of its environment; the edge hands a clone of its adapter
      (`ryo_measure::InstrumentsOff` in the product and gate images)
   POINTS: `programs.load` (`Load`, Load::load); `programs.load.parse` (`LoadParse`, around the injected Parse);
      `programs.load.lower` (`LoadLower`, around the injected Lower; plan's points nest inside); `programs.load.assemble`
      (`LoadAssemble`, assembling Programs); `programs.bind` (`Bind`, Bind::bind); `programs.bind.rule` (`BindRule`, one
      rule bound)
   NOT MEASURED AT A POINT: each place below is per token or has no work of its own; measured out of process by crate
      Each rule's text recorded in the step ledger: none: dropped with the ledger (dormant since d93a15aab4). No point
         replaces it, because no point is per rule text in this crate
      A literal alternative interned while binding: none: per-token
   SWAPPABLE PARTS: The parser, the lowering and the prepare, swappable at load -> `ryo_ryoql::Parse`, `ryo_plan::Lower`,
      `ryo_operators::Prepare` (existing, through LoadEnv); The lowering and the prepare, swappable at bind ->
      `ryo_plan::Lower`, `ryo_operators::Prepare` (existing, through BindEnv)
   OWNS: P38
   BENCH: benches/performance.rs (divan, harness = false) through the crate's public `new` only (no `fixtures`
      feature): a bench-local `BenchEnv` implementing `LoadEnv` and `BindEnv` with the real `ParseService`,
      `LowerService`, `PrepareService` composed as the SDK edge composes them, every adapter `InstrumentsOff::new()`;
      N = 64 and 4N = 256 generated `select` rules (`rule_<k>`, no pack read); `load/rules`, `bind/rules`, each at N and
      4N printing ns-per-element, ns-per-element-4n, growth-percent
   LANDING GATE: none (no per-step point)
   DONE WHEN: I10, I11, I12

7. HOLD THE PERFORMANCE

   | Perf gain it carries (perf-gains.tsv row) | Where it lives in this crate | What in the interface it depends on |
   |---|---|---|
   | 1: each catalog group lowered in one call; the cut once (start-up 341.3 -> 317.9 ms) | load/service.rs | `Load::load` takes every pack; `Programs::cut(rule)`, never per source or file |
   | 8: one lowering per catalog group of two or more rules, as `prepare_many` (888 -> 586 M instructions) | load/service.rs | `LoadRequest.packs`, one `Lower::lower` |
   | 25: in process, no encoded plan (django 166.1 -> 77.6 ms) | load/service.rs, bind/service.rs | `Load::load` and `Bind::bind` call `Lower::logical` and `Prepare::prepare` in process |
   | 32: filters compiled once and kept, not per file (cold-list django 2.144 -> 0.961 s, then 0.419 -> 0.137 s on another base: not one chain) | operators (the node's bound record) | `Bind::bind` builds the worker's graph; each node's filters are bound at its first ask and kept across files (operators, D1) |
   | 41: per-node data flat (django 26.49 -> 18.14 CPU-s) | operators | graph built in `Bind::bind`; bound records at first ask (operators, D1) |

   Row 49 is screen's (`Programs` is fixed after load). Row 13 is not carried by the move (M8: bound per worker as build
   139); the frozen set is the lift's gain L7, brought in through `Bind` before the merge (BUILD.md, owner decision D7).
   Rows 46 and 48 lost (the load contract restored; no plan cache, decision 1).

   | Mechanism it must not change (mechanisms.md) | What it means here |
   |---|---|
   | M8 | bind per worker and language, at the worker's first file of that language; bound records at a node's first ask (operators, D1) |
   | M9 | lowered per catalog group, split per query, each rule's own plan prepared at load; merged only by `Lower::logical` inside `Bind::bind` |
   | M10 | language facts asked at the worker's first file of a language, handed to `Bind::bind`; at load only kinds and declarations are read |
   | M11 | producers carried with their text, parsed again |
   | M48 | plan computes the cut and `load` the admission flags (`Programs::admission`); lint admits again what its `admit` re-shaped, the empty epoch included |

   | Criterion | Command | Workload | Who |
   |---|---|---|---|
   | G1 crate and total | `PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 .../price-root-split.py <tag>` | fastapi, dagster, hono, ripgrep, root | Integrator |
   | G3 | `python3 .../price-malloc-calls.py <tag> $p` | the same five | Integrator |
   | Findings, start-up, ten-worker wall, peak (G2) | `images.sh` then `landing-gate.sh` | the gate's workloads, build 139's images | Integrator |
   | One-edit cells | the window-nine run of section 5 | the nine benches | Integrator |
   | Crate bench and profile | `cargo bench`, `benchmark-collector profile`, `profiling.py` | `load/rules`, `bind/rules` at N = 64 and 4N = 256 generated rules | Integrator |

   | Benchmark | What it proves for this crate | Command | Pass | Who |
   |---|---|---|---|---|
   | The crate's own `benches/performance.rs` (divan) | `load/rules`, `bind/rules` grow linearly; Asymptote `performance/programs` lock entries | `cargo bench -p idiomatic-sh-ryo-programs --bench performance -- --sample-count 3` | exits 0, prints ns-per-element, ns-per-element-4n, growth-percent per bench | Integrator |
   | Linter parity (Ruff 12,770 of 13,167, Oxlint 2,644 of 2,687, Clippy 1,015 of 1,015) | every rule still loads and binds to the same findings | `ONE_PATH_IMAGES=/workspaces/idiomatic-target/programs-landing-images TIP_TREE=$(git rev-parse --show-toplevel) TIP_PYTHON_PACK=$(git rev-parse --show-toplevel)/crates/ryo/crates/languages/idiomatic-sh-ryo-python/benchmarks/linters/ruff python3 /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/three-scores.py gate$(git rev-parse --short=9 HEAD)` (benchmarks/brief.md item 7) | prints `SCORES ruff 12770 of 13167 \| oxlint 2644 of 2687 \| clippy 1015 of 1015` | Integrator (once benchmarks joins) |
   | Per-rule compile and case times (P38, `bench-verify`) | `compile-ms`, `max-case-ms`, `total-ms` (Asymptote 1,742, 1,745, 1,744 entries) through `verify_cases` (benchmarks/sheet.md:518-520) | the benchmarks crate's `benchmark-collector bench` line (benchmarks/brief.md item 7) | each exits 0 with build 139's PASS, FAIL, DEFERRED counts | Integrator |
   | Landing gate | findings, start-up, ten-worker wall, peak | the images.sh + landing-gate.sh line of section 5 | prints "landing-gate: PASS" | Integrator |
   | 12-workload findings check | findings identical to build 139 | `bash /workspaces/ryo-poc-evidence/next/build/ports/short-check.sh $(git rev-parse HEAD)` | every step PASS, exit 0 | Integrator |
   | Bar-table window (window-nine) | one-edit cells (start-up is inside the findings-only edit) | the window-nine line of section 5 | each cell at build 139 or better beyond nf139's floor | Integrator |
   | Tastemaker benchmark capture | it reaches load through the SDK (was `ryo_executor::check_session::replay`); what it measures is unchanged | run by benchmarks (.25) | unchanged | Integrator |
   | Price line by crate | G1: ryo_programs and the total | the PRICE_BY_CRATE loop of section 5 | within +0.2%, no BREACH | Integrator |
   | Allocator calls | G3 | the price-malloc-calls loop of section 5 | within +0.5% | Integrator |
   | Allocation / crossing tests | none: no cells; crossed once per call or per worker | n/a | n/a | n/a |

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
| A1 | api.txt has USE CASES, PORTS, FACTORIES, then NO LONGER PUBLIC | api.txt:25, :157, :160, :184 | Builder |
| A2 | one trait per concept | `Load` (load/), `Bind` (bind/); the rest reachable | Builder |
| A3 | each port declared by the crate that uses it | no port | Builder |
| A4 | an implementer has everything public | no port to implement; the stub compile builds | Builder |
| A5 | everything else private, with a reason | NO LONGER PUBLIC items are `pub(crate)` or gone (item 3) | Builder |
| A6 | one factory per adapter; only edges call factories | one `new` per service (api.txt:162, :166) | Builder |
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
| C6 | only edges name concrete implementations | no fixtures; compositions only on the edges | Builder |
| C7 | a test drives the crate through fakes | `typed_refusal_at_load` (fixture Parse), `load_enters_its_points` (fixture Parse, Lower), `a_failed_prepare_refuses_the_binding` (fixture Prepare) | Builder |
| D1 | spec matches namespace | `domain-programs` = idiomatic.arch/domain | Integrator (tm check) |
| D2 | files are concept dir + primitive | `python3 C/checks/check-files.py C`; your tree equals item 1 | Builder |
| D3 | behaviour is one trait in interface.rs, impl in service.rs, no I/O | load/, bind/ | Builder |
| D4 | no file over the length rule; no catch-all names | Tastemaker | Integrator (tm check) |
| D5 | imports only allowed; IMPORTS = MAY IMPORT | the `cargo tree` line of section 5; `check-graph.py` | Integrator |
| E1 | no open tm-entries.md section 5.15 row | V6, V20, V45, V81 FIXED | Builder |
| E2 | crate-programs and its spec entry at the new path | tm-entries.md:140-141 | Builder |
| E3 | rules with old paths re-pointed | `entry-traits-witnessed` (line 71) | Integrator (tm check) |
| E4 | new rules drafted | static-domain-interfaces, env-beside-struct, no-cell-copies; `test-only-features` covers measure/fixtures | Builder |
| F1 | every live gain names a listing item | item 7 table | Builder |
| F2 | hot data stays in the store | n/a: the crate holds no cell; `BoundPrograms` reads are borrowed | n/a |
| F3 | allocation and crossing tests where hot data is touched | n/a: no hot data; crossed once per call or per worker | n/a |
| F4 | gate cells, bar-cell rule, G1, improvements stated | section 2 and item 7 ("none of its own") | Builder |
| G1 | every benchmark reaching this crate still builds and measures the same | item 7; sheet 8 | Integrator |
| G2 | stderr keys and tracing events still produced | `clocks.prepare` around load (batch.rs:223/:235) and around `Bind::bind` at a worker's first file of a language (check_session.rs:914/:991) still fed, through the points read by the run-counter adapter in the measuring images | Integrator |
| H1 | Owns is one thing | sheet section 1 | Builder |
| H2 | each lever changeable inside the crate | rows 1, 8 (L4), L2, L3 in load/service.rs (levers.md:47-49 ONE-CRATE); L7 through `Bind` (a lift gain, D7) | Builder |
| I1 | no open choice; DONE WHEN lines are commands | `python3 C/checks/check-workorders.py C` | Builder |
| I2 | moves.tsv covers every file | `coverage.py`; 65 rows accounted for in item 2 | Builder |
| I3 | tests.tsv carries every old test or says why | item 5 (51 rows) | Builder |
| I4 | every DONE WHEN command runs as written | section 5: values, not prose; result after each | Builder |
| I5 | contracts compile together | stub workspace 0 errors 0 warnings | Builder |
| J1 | quoted signatures match the code | `check-quotes.py` | Builder |
| J2 | no trait without a fate | `check-ledger.py` | Builder |
| J3 | spec matches the listing | spec.md 5.3: the adapter in both `new`s, `Prepare` in both environments; 5.4: `ProgramsPoint`, `RuleRefusal::Module`, `Programs::{plan, hosted, admission}`, `Admission`, `BoundPrograms::node` | Builder |
| K1 | dataflow.dot nodes and edges match | Bind, BindEnv, BindService(::new), Load, LoadEnv, LoadService(::new) (dataflow.dot cluster_ryo_programs); each service implements its trait | Builder |
| K2 | dataflow.py passes | `python3 C/checks/dataflow.py` | Builder |
| K3 | composition probe type-checks | stub workspace with the probe, 0/0 | Builder |
| L1 | no language concept | `leaks.py`; the kind tests use a fake language (checks/leaks.py) | Builder |
| L2 | no linter or benchmark rule concept | `leaks.py` | Builder |
| L3 | relations and words come from a language | relations enter as `LinkedLanguage` data | Builder |
| L4 | no benchmark pack read | `leaks.py`, `check-graph.py` | Builder |
| M1 | new semantic families need no contract change | `InputSource`, `Supply`, `RuleReads` name relations by catalog value | Builder |
| M2 | nothing assumes a parser-filled relation | `Supply::{Embedded, Filled, Tree, Unavailable}` | Builder |
| M3 | repository-wide answers reach rules | `InputSource::Project`; `Programs::cut` | Builder |
| M4 | a whole-program phase could be added | load (per call) and bind (per worker) are separate calls | Builder |
| M5 | nothing semantic folded or dropped | `RuleReads.tree` keeps every `TreeNeed` | Builder |
| N1 | wall time | crate profile `P1-wall` | Integrator |
| N2 | CPU time | crate profile `P2-cpu` | Integrator |
| N3 | phase clocks | n/a: OWNS P38 only; produces no phase clock | n/a |
| N4 | start-up keys | n/a: start-up not owned (profiling.md section 3, P4 n) | n/a |
| N5 | warm and one edit | n/a: not owned (P5 n) | n/a |
| N6 | CPU samples | `P6-samples` lists ryo_programs | Integrator |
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
| N20 | allocator calls, G3 | `P21-alloc-calls`; allocations rows carry `allocs`; the malloc loop of section 5 | Integrator |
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
| N34 | outcomes | refused or accepted shows as rows in less rows out at `programs.load` | Integrator |
| N35 | growth at N and 4N | BENCH line of item 6 | Integrator |
| N36 | micro-bench of every use case through public `new` with `InstrumentsOff::new()` | `load/rules`, `bind/rules` | Integrator |
| N37 | per-rule compile and case times | `compile-ms`, `max-case-ms`, `total-ms` still run (item 7) | Integrator |
| N38 | binary size by crate | `P39-binary-bytes` | Integrator |
| N39 | compile time by crate | `P40-compile-s` | Integrator |
| N40 | tool: clock | clock row per point in the metered run; none with InstrumentsOff | Integrator |
| N41 | tool: allocations | allocations row per point | Integrator |
| N42 | tool: counts | counts row per point; `programs_enters_every_point` passes | Builder (test), Integrator (run) |
| N43 | tool: trace | a trace span per point | Integrator |
| N44 | tool: instructions | Callgrind trace at the points holds only them | Integrator |
| N45 | tool: samples | point markers in the perf run | Integrator |
| N46 | tool: heap | heap row per point | Integrator |
| N47 | tool: hardware | hardware row or `unsupported` | Integrator |
| N48 | run counters only through the adapter | n/a: reads no run counter itself | n/a |
| N49 | every service `new` takes the adapter, generic | api.txt:162, :166, :181-182; `profiling.py static domain/programs` | Builder |
| N50 | `ProgramsPoint` and its From on the listing; no `PointName(` outside types.rs | api.txt:148-155; `git grep -n 'PointName(' -- src` only in load/types.rs | Builder |
| N51 | no point in a per-token loop | NOT MEASURED AT A POINT lines of item 6 | Builder |
| N52 | swappable parts injected | Parse, Lower (LoadEnv); Lower, Prepare (BindEnv) (spec.md section 9 rows 7, 11) | Builder |
| N53 | only edges pick the tools | no `ryo_profile`, real tool, clock or span in src; `profiling.py static` | Builder |
| N54 | zero cost off | gate images compose `InstrumentsOff`; G1 and G5 at the gate | Integrator |
| N55 | per-step points have a landing gate | n/a: no per-step point | n/a |
| N56 | brief has its PROFILE item | item 6; `profiling.py static domain/programs` prints nothing | Builder |
| N57 | IMPORTS and MAY IMPORT name measure | sheet.md section 9 IMPORTS; item 6 MAY IMPORT | Builder |
| N58 | no withdrawn design on the listing | `profiling.py static` (no ledger, no `Timed<T>`) | Builder |
| N59 | the crate appears in every per-crate measure | `profiling.py outputs /tmp/ryo_programs-profile --crate ryo_programs` prints no MISSING | Integrator |

## 5. Done when

9. DONE WHEN:

### Builder checks (in your worktree, against the stubs; these finish the bead)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| B1 | the crate compiles with every warning as an error | `RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-programs --all-targets --all-features --offline` | exits 0 with no warning |
| B2 | the public interface equals api.txt | see B2 below | prints nothing |
| B3 | every test that reaches no stub body passes | `cargo test -p idiomatic-sh-ryo-programs --no-fail-fast` | none ignored; each failing test panics at a stub's `todo!()` (a path under the stub workspace) and build-notes.md lists it by name as STUB-GAP |
| B4 | no shared mutable state in the crate | see B4 below | prints nothing |
| B5 | the PROFILE item and the listing agree | `python3 $C/checks/profiling.py static domain/programs` | prints nothing |

```bash
# B2: list the built crate's public items and compare them with api.txt.
cargo public-api -p idiomatic-sh-ryo-programs -sss > /tmp/ryo_programs.api && \
  python3 $C/checks/listing-diff.py ryo_programs /tmp/ryo_programs.api
# B4: no lazy cell, lock or shared pointer: Programs is fixed after load and shared by clone.
git grep -n -E 'OnceLock|Mutex|RefCell|Rc<' -- crates/ryo/crates/domain/idiomatic-sh-ryo-programs/src
```

### Integrator checks (bead .26, when the crate joins the integration branch; not yours)

These need real dependencies, the tree-built tm or images (BUILD.md section 3 step 3 says why).

| ID | Proves | Command | Passes when |
|---|---|---|---|
| I1 | every tests.tsv row of this crate passes against the real crates | `cargo test -p idiomatic-sh-ryo-programs` | every row whose destination is in this crate passes, by name, none ignored; both compile_fail doctests fail to compile |
| I2 | the crate imports exactly its seven Ryo crates | see I2 below | prints exactly measure, operators, plan, programs, relations, ryoql, symbols, table |
| I3 | build 139's per-rule program, schedule and binding are gone | see I3 below | prints nothing |
| I4 | Tastemaker passes on the item 8 entries | `tm check crates/ryo` | no new violation |
| I5 | instructions within +0.2% of build 139 (gate G1) | see I5 below | a CRATE ryo_programs line within +0.2% for each project and no BREACH line (root runs Tastemaker on its pinned Ryo, so the four gate workloads are where ryo_programs runs) |
| I6 | allocator calls within +0.5% of build 139 (gate G3) | see I6 below | MALLOC no more than +0.5% on each and no BREACH line |
| I7 | findings, start-up, ten-worker wall and peak (G2) hold | see I7 below | prints "landing-gate: PASS" (findings equal build 139's; the cells within build 139's noise floor, gate-outcome.md) |
| I8 | the one-edit, ten-worker and start-up cells hold | see I8 below | each cell's median no worse than build 139's x (1 + NF) (gate-outcome.md, NF from nf139) |
| I9 | the twelve workloads' findings equal build 139's | `bash /workspaces/ryo-poc-evidence/next/build/ports/short-check.sh $(git rev-parse HEAD)` | prints PASS for every step and exits 0 |
| I10 | the crate bench runs at N and 4N | `cargo bench -p idiomatic-sh-ryo-programs --bench performance -- --sample-count 3` | exits 0 and prints the three growth measures for each bench |
| I11 | the crate's profile is written | `benchmark-collector profile crate:ryo_programs --by-crate --observers all --out /tmp/ryo_programs-profile` | exits 0 and writes /tmp/ryo_programs-profile/by-crate.json |
| I12 | the crate appears in every per-crate measure | `python3 $C/checks/profiling.py outputs /tmp/ryo_programs-profile --crate ryo_programs` | prints nothing |

```bash
# I2: the crate's direct Ryo dependencies.
cargo tree -p idiomatic-sh-ryo-programs --edges normal --depth 1 | grep -o 'idiomatic-sh-ryo-[a-z_-]*' | sort -u
# I3: build 139's names of the moved code appear nowhere.
git grep -n -E 'check_session::(Program|Schedule|bind|Bound)|from_typed|prepare_rules|prepared_rule' -- crates/ryo
# I5: instruction counts by crate on each gate workload, compared with build 139.
for p in fastapi dagster hono ripgrep root; do
  PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 $S/price-root-split.py "$(git rev-parse --short=9 HEAD)" || echo "BREACH $p"
done
# I6: allocator calls on each gate workload, compared with build 139.
for p in fastapi dagster hono ripgrep root; do
  python3 $S/price-malloc-calls.py "$(git rev-parse --short=9 HEAD)" $p || echo "BREACH $p"
done
# I7: build the images, then the landing gate against build 139.
bash /workspaces/ryo-poc-evidence/next/build/ports/images.sh $(git rev-parse HEAD) \
  /workspaces/idiomatic-target/programs-landing-images && \
  bash /workspaces/ryo-poc-evidence/next/build/ports/landing/landing-gate.sh $(git rev-parse HEAD) \
    $(git rev-parse --show-toplevel) /workspaces/idiomatic-target/programs-landing-images
# I8: three window-nine passes beside build 139 (gate-paths.sh sets REFERENCE_IMAGES and REFERENCE_REVISION).
for r in 1 2 3; do
  source /workspaces/ryo-poc-evidence/next/build/ports/gate-paths.sh
  bash /workspaces/ryo-poc-evidence/next/build/codex/lane.sh window bash \
    /workspaces/ryo-poc-evidence/next/build/tm-int/scripts/window-nine.sh gate-programs-r$r \
    "b139=$REFERENCE_IMAGES@$REFERENCE_REVISION,new=/workspaces/idiomatic-target/programs-landing-images@$(git rev-parse HEAD)"
done
```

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
| bind a worker's rules at load or once for every worker (M8: per worker and language, at its first file of that language, through `Bind::bind`) |
| merge plans anywhere but `Lower::logical` inside `Bind::bind` (M9) |
| lower every pack into one plan, or lower a catalog's rules together when one has an observation (M9) |
| name an observing rule's producers without their text (M11) |
| give load or bind an error type |
| keep the dictionary past one `bind` call |
| import language or executor |
| hold Parse, Lower, Prepare or the measuring adapter as `dyn` |
| use `Option` in a public signature, a bare primitive, or `#[allow]`, `#[expect]` or an allowlist entry |
| time, count or trace anything outside the injected adapter; import ryo_profile; build an adapter or a tool inside the crate |
| put a point inside a per-cell, per-row, per-element or per-token loop |
| touch anything outside your crate folder, the files moves.tsv names, and build-notes.md; edit a contracts page |
| `rm` with a glob |
