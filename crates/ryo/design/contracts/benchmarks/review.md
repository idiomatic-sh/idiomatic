# benchmarks: re-review against REVIEW-CHECKLIST.md (29 Nov 2026)

Bead ryo-fmx3.1.13.23.4.162. Brief: `briefs/rereview.md`. Inputs read: REVIEW-CHECKLIST.md (A1-M5), PATTERN.md, mechanisms.md,
checks/review-prechecks.md, dataflow.md, leaks.md (items 24, 25), gate-outcome.md, stub-compile.md, tm-violations.md, tm-entries.md
(benchmarks section, the allowlists), perf-gains.tsv (rows 42, 57), ledger.tsv, and this sheet's sheet.md, summary.md, brief.md,
moves.tsv, tests.tsv. Code read at 2a207464c and f4ae3bd802 in /workspaces/idiomatic-public-benchmark.

**How section A is read here.** There is no api.txt: the benchmarks offer Ryo nothing. As the PM set it, section A applies as
"the benchmarks reach Ryo only through the SDK and the languages' `linked()`" (sheet 5 (a)-(e)); A2-A7 are judged against that
and against the harness's own surface, which sits in `tools/`, outside the Ryo tree.

**Scripts.** All twelve were run. The first run was on the live contracts folder, which rewrote the derived files
`coverage.tsv`, `dataflow.{md,dot,mmd}`, `DECISIONS.md` and `START.md` from the then-current sheets of every crate (a regeneration,
not an edit; the reconcile pass regenerates them again). Every later run was on a scratch copy. No stub workspace and no cargo
were run (brief 1).
- Before, lines for benchmarks: check-files 19 (precheck D2: no 5t list; 18 concept-named destinations), check-workorders 1
  (`brief.md:24`, the PRECONDITION line); 0 in check-plain, check-types, check-quotes, check-graph, check-di, coverage,
  tests-coverage, leaks, dataflow, decisions, check-ledger.
- After (scratch copy, the revised files): check-workorders 0; check-plain, check-types, check-graph, check-di, leaks, decisions,
  check-ledger 0; check-quotes 0 failures (1,678 quotes, the new `exit_process` quote among them). Three print lines that wait on
  other crates or a script, and none of them is a defect of this sheet:
  - check-files prints 9 lines, all adapter files named `writer.rs` (4), `connection.rs` (2) and `settings.rs` (3). The adapter
    0.4.0 spec places these roles (2a207464c:tastemaker/specs/adapter/0.4.0/spec.toml:4-5, 12), and nu-hex places the adapter
    spec, but the script's NU_HEX set lacks the three names. Needs 7.
  - coverage prints 2 lines: `scenarios.rs` and the replay rule are claimed by both edges/cli and this sheet until the cli lets
    them go. Needs 1.
  - tests-coverage prints 21 lines: the 18 scenarios are counted twice, and the 3 inline-query replay tests are in no tests.tsv,
    until the cli takes them back. Needs 1.
- **Judged from the last compile, not re-run (A4, A5, B4, I5, K3).** stub-compile.md:3-5 records the 21 listings cold with
  `-D warnings`: 0 errors, 0 warnings. dataflow.md:3 records the probe at 0/0. Benchmarks has no listing, so it puts no item
  into the stub workspace or the probe. What it reaches is the SDK's `Linter::new`, `lint`, `print_measurement` and the
  re-exports of sheet 5 (e). Those are the SDK's listed lines, and the compile covers them. The reconcile compile changes
  nothing for this sheet.

## The table

| check | before | fix (REVIEW 29 Nov) | after |
|---|---|---|---|
| A1 three sections / front door only | FAIL. The leak pass moved four Ryo test files in (moves 1189-1192) and noted "runs them through the SDK's lint". The code names `ryo_core::inbound::use_cases::lint::types::{Rule, RuleParameter}` and `ryo_values::domain::{files,hosted,plan_parts,runs,query_tokens,row_texts}::*` (2a207464c:crates/ryo/cli/tests/replay/manifests.rs:7-10, rule_fixtures.rs:8-12). It also uses the cli's `crate::base`, which calls `ryo_cli::linked_sdk` and `ryo_cli::resources::edge_at` (base.rs:75-88). Sheet 5 (e) did not list them | every moved row now spells out its rewrites onto the SDK's types (`(RuleId, Rule)`, `ParameterName`/`ParameterValue`, `Glob::try_from`, `HostRelation { declaration: HostedRelation, rows }`, `Cell`, `ryo::` for `ryo_sdk::`). New support `tests/fixtures/replay/base.rs`, written from the cli's base.rs lines 5-6, 16-77, 172-300, with the nine languages' `linked()`. Sheet 5 (e) gains two rows. The DONE WHEN front-door grep now covers every `ryo_<crate>::` and every engine package in the manifests | PASS |
| A2 one method per use case; only reachable types | PASS (scope). Benchmarks offer Ryo no use case. The harness keeps its own 37 public traits (39 with decision 4), carried as at build 139 (decision 7: "carried unchanged") | none | PASS |
| A3 ports declared by their user | PASS. The harness's `EnginePort` and `SchedulerPort` are its own (sheet 10.7, 8). Its `ProfileToolsPort` is restored with its one user, the profile use case | none | PASS |
| A4 implementer has everything public | PASS (stub-compile.md:3-5): every SDK item the benchmarks name is a listed SDK line | none | PASS (reconcile re-runs) |
| A5 rest private | PASS: benchmarks name nothing outside the SDK's listed surface once part 5 (d) is done | none | PASS |
| A6 one factory per adapter; only edges call factories | PASS. In the harness, only compositions call factories: the collector's `main.rs` and each linter's `composition/` (for example `composition/measure.rs:168` at 2a207464c) | none | PASS |
| A7 built API = listing | PASS as read. There is no api.txt, so listing-diff has nothing to run on. The DONE WHEN grep held only four names (`ryo_executor|ryo_values|request_input|check_session`) | brief 7: two greps. One finds any `ryo_<crate>::` that is not a language or `ryo_lint_images`. The other finds any engine package in a benchmark manifest. Each prints nothing | PASS |
| B1 no Option | PASS (check-plain: no listing) | none | PASS |
| B2 no bare primitives | PASS (no listing) | none | PASS |
| B3 one definition per concept | PASS (check-types: no line) | none | PASS |
| B4 enums/structs written out | PASS (stub compile: no item of its own) | none | PASS |
| B5 no layout word | PASS: sheet 9, "no benchmark names a table, a column or a row type after part 5 (d)" | none | PASS |
| C1 long-lived deps through `new` | PASS. The harness injects its ports in `new` (`OperateUseCaseImpl::new(executables, suite, inventory, ..)`, main.rs:124-133 at 2a207464c) | none | PASS |
| C2 no store in a method | PASS (check-di: no line) | none | PASS |
| C3 methods take what they act on | PASS: `EnginePort::load(&WorkerRequest)` (sheet 10.7) | none | PASS |
| C4 generics; Env over three | PASS (scope). Not applied: the harness holds `Arc<dyn ..Port>` collaborators, eight in `OperateUseCaseImpl`. It sits outside the Ryo tree and is carried as at build 139 (decision 7). Rule 3 would be a redesign nobody asked for. Owner question 2 | none | PASS (scope) |
| C5 `dyn` only at crossings | PASS (scope), as C4. Each benchmark crosses into Ryo once per process (sheet 9) | none | PASS (scope) |
| C6 only edges name concretes | PASS, as A6 | none | PASS |
| C7 a fixture per port; a test through fakes | PASS. EnginePort has a fake and two forwarders (sheet 10.7). The restored ProfileToolsPort fake and contract are tests.tsv rows 401-404 | the duplicate new row "ProfileToolsPort over profile_tools" is gone: main's restored adapter_test rows hold the contract | PASS |
| D1 spec matches namespace | FAIL. tm-entries.md:217, :219 place `idiomatic.arch/nu-hex` on tools/benchmark and tools/benchmark_contracts without nu-hex 0.4.0's required `domain-libraries` (tm-assets/tastemaker/specs/nu-hex/0.4.0/spec.toml:44). tools/profile_tools has no entry at all | brief 6 states the entries (`domain-libraries = []`, `crate-profile-tools`) | PASS in the work order; entries are Needs 3 |
| D2 primitive file names; 5t list | FAIL (19). There was no 5t list. Nine files were named by their concept: profile_tools `heap.rs`, `report.rs`; application `check_profile`, `corpus_profile`, `image_profile`, `profile_evidence`, `profile_images`, `profile_workload`; `measurement/phases.rs`. The other nine flagged are adapter-spec roles | sheet 5t Files added. Each of the nine becomes `<name>/service.rs` with a module file holding only its `mod service;`, as the harness's 23 other application services are. Every caller and `super::` path is rewritten line by line (moves rows 13-17, 47-50, 67-68, 88-90, 98-103, 372, 385, 399, 483, the 9 module-file rows among them) | PASS by reading; the script's 9 adapter-role lines are Needs 7 |
| D3 behaviour behind interface.rs, no I/O in domain | PASS (scope). The harness's application services are free functions in `service.rs`, carried as at build 139. The D2 fix keeps that shape and adds no trait | none | PASS (scope) |
| D4 file length; no catch-all | PASS. `file-length` is placed on the linter benches only (benchmark-linter 0.2.5 spec), which move unchanged. The harness has no length placement at the tip or in the draft. No catch-all names | none | PASS |
| D5 imports; IMPORTS = MAY IMPORT | FAIL. The moved Ryo tests need `ryo_toml` (validate_contract.rs:164) and the nine languages (the replay). Neither the IMPORTS line nor MAY IMPORT had them | sheet 9 IMPORTS and brief 3 MAY IMPORT add the nine languages as tools/benchmark's dev-dependencies. moves row 3 (Cargo.toml) writes them. check-graph 0 | PASS |
| E1 no open tm-violations row | PASS. tm-violations.md:202's row (entries move to the top-level manifest) is done in tm-entries.md:212-222 | none | PASS |
| E2 entries at the new path | FAIL: as D1 (`domain-libraries` missing; no `crate-profile-tools`). The allowlist at tm-entries.md:221 would refuse the moved tests' language dev-dependencies, because the rule reads every dependency kind (2a207464c:tastemaker/rules/internal-package-allowlist/0.2.0/rule.toml:2) | brief 6 | PASS in the work order; Needs 3 |
| E3 old-path rules re-versioned | PASS. provider-imports is re-pointed (tm-entries.md:203). The entries were moved from lines 102, 110-112, 190-191 (tm-entries.md:247). The Asymptote run templates are rewritten so `{lang}` still captures (brief 6) | none | PASS |
| E4 new rules drafted | FAIL. tests.tsv relied on "tastemaker: benchmarks-through-the-front-door", which is drafted nowhere (no hit in tm-entries.md or tm-rules.md), while sheet 9 said "a new rule is not needed" | the row now names the existing `internal-package-allowlist`, placed on the lint images and each linter bench manifest (no new rule). summary "How it's enforced" says so | PASS; entries Needs 3 |
| F1 every live gain names its keeper | FAIL. perf-gains.tsv row 57 ("benchmarks; inbound/lint": the image ends without dropping its session, fastapi -0.74% instructions) had no row in sheet 7 | sheet 7: row 57 is held by `exit_process` (quoted, main.rs:209), moved as is. moves row 1075 note; brief 5; a new process_contract test | PASS |
| F2 hot data stays in the store | PASS: no benchmark names a table or cell type (sheet 5 (d), 9) | none | PASS |
| F3 allocation and crossing tests | PASS. The images cross once per process (sheet 9). `clocks_read_per_file_and_phase_only` holds the measuring cost (tests.tsv) | + `vec_exits_through_exit_process_with_its_outputs_complete` | PASS |
| F4 PERF TO HOLD | PASS on the rule. The brief states the bar-cell rule (NF from nf139, medians of three, never +0.5%), G1 +0.2%, and "no gain of its own", matching gate-outcome.md, which assigns benchmarks no improvement. It did not name the one gain it must not undo | brief 5: row 57 and its Callgrind cell | PASS |
| G1 benchmarks build against the listings | FAIL for the moved Ryo tests (as A1). The validate oracle read the packs at their old home (`crates/ryo/languages/<lang>/benchmarks/`, ROWS L109-L138) from a root four levels up (L90). It also wrote `ValidateRequest { query, .. }` | moves row 1188: root `../..`, the packs at `crates/ryo/crates/languages/idiomatic-sh-ryo-<lang>/benchmarks/`, `text: query` | PASS |
| G2 stderr keys and events produced | PASS. The `CHECK_SESSION live` keys and phase clocks come from execute's `ScanCounters.clocks` and lint's `print_measurement` (sheet System review A1, decision 8). `ryo::node_counters` is held by the process_contract test | none | PASS |
| H1 "Owns" is one thing | PASS: "The measurement of Ryo" (sheet 1) | none | PASS |
| H2 each lever changes inside the crate | PASS. Row 57's lever is the image's `exit_process`, inside lint_images alone. Row 42 is execute's | sheet 7 says so | PASS |
| I1 no open choice; DONE WHEN commands | FAIL, two ways. `brief.md:24` PRECONDITION was a DONE WHEN line and no command (script). The work order also held a contradiction a builder would have to settle: DECIDED 23.4 says "`profile_tools` the one Linux adapter", but the moves restore main's own `linux` adapter (jeprof, perf). profile_tools has no jeprof reader (lib.rs:39-47 at 2a207464c), so the decision cannot be built as written | the PRECONDITION is its own field above MOVE, and DONE WHEN starts with the digest check. Decision 4 is built as restored (main's adapter; profile_tools stays the collector's library), stated in sheet 10.4, brief DECIDED 23.4 and summary 4 for the owner's audit. check-workorders 0 | PASS; owner question 1 |
| I2 moves cover the concept | FAIL by reading (coverage.py passed). The moved replay files could not build alone. `rule_fixtures::check`'s one caller, the cli's `scenarios.rs` (18 tests), stayed behind, and so did the replay rule it reads. No row wrote the runner, the support or a workspace for tools/ (the tip's tools/ has only `lints`, its own workspace, tools/lints/Cargo.toml:6) | rows: scenarios.rs and `replay-rules/error-variant-never-constructed/rule.toml` (moved), `tests/replay/main.rs` (new runner), `tests/fixtures/replay/base.rs` (new, written from cli lines), `tools/Cargo.toml` and `tools/Cargo.lock` (the tools' workspace, `lints` excluded). The restored-main rows rename `ryo_benchmark*` -> `benchmark*` (the tip's rename, dace9d9ada), which the 29 restored files and the three compositions name | PASS; the double claims are Needs 1 |
| I3 tests carried; contract tests per adapter | FAIL. Three replay tests with an inline query and no rule would have left Ryo for a tool: governing.rs:39-81, manifests.rs:34-54, :109-141. They test the engine, not a rule. tests.tsv also lacked the 18 scenarios it now needs | those three stay the command line's (Needs 1). Only the tests that read `workspace-completeness` move (governing.rs 1-34, manifests.rs 56-107), plus the 18 scenarios. tests.tsv: 439 rows | PASS (Needs 1) |
| I4 DONE WHEN runs as written | FAIL. `cargo test -p idiomatic-sh-ryo-python -p ..-rust -p ..-typescript` ran the languages, not the benches (the packages are `idiomatic-sh-ryo-python-ruff-benchmark`, `..-rust-clippy-benchmark`, `..-typescript-oxlint-benchmark`). The `for m in tools/..; cargo test --manifest-path $m/Cargo.toml` loop had no workspace to inherit from. `benchmark-collector bench .. scores 12,770 cases (and .. for the other two)` was prose for two linters and named a figure the collector does not print (it is three-scores.py's). `window-nine.sh <tag>` ran once for "three passes" | brief 7 rewritten: the digest check; `cargo test --manifest-path tools/Cargo.toml --workspace`; the three bench packages by name; two greps; the three collector runs; `three-scores.py` with its env (its usage line, three-scores.py:4) and the printed SCORES; the three-pass loop of gate-outcome.md | PASS |
| I5 contracts compile together | PASS (stub-compile.md:3-5; nothing of benchmarks in the stubs) | none | PASS (reconcile re-runs) |
| J1 quotes match | PASS (check-quotes 0 failures) | + one quote (main.rs:209) | PASS |
| J2 ledger fates | PASS by script (check-ledger 0). FAIL by reading: ledger.tsv rows 10 and 171 give the harness's `CompareUseCase` (benchmark/src/inbound/use_cases/compare/interface.rs) to domain/operators, "renamed Compare (DOMAIN 28 Nov)". That conflates it with the engine's comparison: moves.tsv carries this file path-only into tools/benchmark, and operators lists its own `compare::interface::Compare`. Rows 38 and 197 give the harness's `SchedulerPort` to outbound/scheduler, which sheet 8 and scheduler decision 5 keep in tools/benchmark | Needs 2 | FAIL until reconcile (ledger.tsv is shared) |
| J3 summary matches | FAIL. "sheet.md (570 lines)" (it is 656); decision 9 sat after the "Full detail" line; decision 4's reading; the collector paths at their old place; the moved tests and the allowlist enforcement unmentioned | summary updated | PASS |
| K1 nodes and edges | PASS (scope): no listing, so no node. The benchmarks enter by the SDK's entry (`Linter::new`, `lint`) already in dataflow.dot | none | PASS |
| K2 dataflow.py | PASS: none of its 13 current failures (scratch run) is a benchmarks line | none | PASS |
| K3 probe | PASS (dataflow.md:3, 0/0) | none | PASS (reconcile re-runs) |
| L1 no language concept in Ryo | PASS (leaks.py 0). This sheet is where benchmark and Tastemaker material is allowed to live | none | PASS |
| L2 no rule concept in Ryo | PASS (leaks.py 0). This sheet takes the oracle and the replay out of the SDK and the cli | the replay split keeps only rule-reading tests here | PASS |
| L3 relations declared by languages | PASS: no benchmark row lands in a Ryo crate | none | PASS |
| L4 packs only under tools/ and languages/*/benchmarks/ | PASS. The packs move to `crates/ryo/crates/languages/idiomatic-sh-ryo-<lang>/benchmarks/`, and the oracle and replay to tools/benchmark. The lint images take PACK as an argument and hold none | none | PASS |
| M1-M5 semantic analysis not boxed out | PASS: the benchmarks name only the SDK's request and report. A new relation family reaches them through the packs' queries, with no change here | none | PASS |

Fails before: A1, A7 (as read), D1, D2, D5, E2, E4, F1, G1, I1, I2, I3, I4, J2 (read), J3. Fails after: J2 (the ledger is
shared: Needs 2). D1 and E2 are fixed in the work order, but tm-entries.md must carry the entries (Needs 3).

## Needs other crates (for the reconcile pass)

1. **edges/cli.** These close the coverage and tests-coverage lines above.
   - Row 187 (`tests/replay/scenarios.rs`) and row 157 (`tests/fixtures/replay-rules/error-variant-never-constructed/rule.toml`)
     become `left-behind` to benchmarks.
   - Row 178 (runner `main.rs`) keeps `mod governing;` (L59) and `mod manifests;` (L63) and drops L75 (`mod rule_fixtures;`)
     and L76 (`mod scenarios;`).
   - Row 174 (governing.rs) carries L36-L81 (`a_module_without_a_file_..`) and drops L5 and L7-L34.
   - Row 179 (manifests.rs) carries L1-L54 and L109-L141: `workspace()`, which `manifests_cargo.rs:9` needs, and the two
     inline-query tests. It drops L56-L107.
   - Row 158 (base.rs) drops L5-L6 (`mod rules`) and L16-L71 (`parameter`, whose one caller leaves).
   - tests.tsv: rows 123-140 (scenarios) go, and the three inline-query tests come back as `carried`.
2. **ledger.tsv.** Rows 10 and 171 (`CompareUseCase`, the harness's) and rows 38 and 197 (`SchedulerPort`, the harness's) get
   sheet `benchmarks`, fate "carried (tools/benchmark, unchanged in the rebuild; benchmarks sheet)".
3. **tm-entries.md, benchmarks section.**
   - Add `domain-libraries = []` to `nu-hex-benchmark` (:217) and `nu-hex-benchmark-contracts` (:219).
   - The tools/benchmark allowlist (:221) gains `idiomatic-sh-ryo-{css,go,html,json,markdown,python,rust,toml,typescript}`.
   - New allowlist entries:
     - `crates/ryo/benchmarks/lint_images/Cargo.toml`: sdk, python, typescript, rust.
     - `crates/languages/idiomatic-sh-ryo-python/benchmarks/linters/ruff/Cargo.toml` (and clippy, oxlint likewise): sdk, its
       language, idiomatic-sh-benchmark, idiomatic-sh-benchmark-contracts.
   - New entry `crate-profile-tools` (idiomatic.arch/crate, package idiomatic-sh-profile-tools, library profile_tools,
     binary absent, distribution absent).
4. **edges/cli row 253 (crates/ryo/Cargo.toml).** Its members list "the 23 crates' folders" must also list
   `crates/languages/*/benchmarks/linters/*`, the three linter-bench packages. They are members at the tip
   (2a207464c:crates/ryo/Cargo.toml:2), and brief 7 tests them through that workspace.
5. **edges/sdk.** Nothing new: row 112 is already left-behind to this sheet.
6. **languages.** Nothing new: the provider benches stay its own.
7. **checks/check-files.py.** Add the adapter 0.4.0 roles `writer.rs`, `connection.rs` and `settings.rs` under `adapters/<x>/`
   to the allowed names (checklist D2: "outside `domain/` the nu-hex and edge spec roles"). Then the 9 lines go.

## Owner questions (1 is the summary's decision 4; 2 is recorded here, no decision asked)

1. **Decision 4, as built.** You accepted "restore both, `profile_tools` the one Linux adapter". That cannot be built as a
   move.
   - Main's port is a jemalloc-heap and perf contract with its own `linux` adapter.
   - `profile_tools` observes with heaptrack, perf and Callgrind and has no jeprof reader, so wrapping it would change what
     the port measures.
   - What I recommend, and what the work order now does: restore main's port, use case and adapter as they were, used by
     the linters' profile step, and keep `profile_tools` as the collector's `profile` library. That gives two profiling paths,
     as main and the tip each had one.
   - The alternative is a new port over `profile_tools`, which is a redesign.
2. **PATTERN rule 3 for tools/ (recorded, no change asked).** The harness holds its collaborators as `Arc<dyn ..Port>`, eight
   in its operate use case, with no environment trait. That is carried as at build 139 under decision 7. My recommendation is
   to leave tools/ as it is in this rebuild.
