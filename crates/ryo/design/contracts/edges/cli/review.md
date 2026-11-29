# edges/cli: re-review against REVIEW-CHECKLIST.md (29 Nov, bead ryo-fmx3.1.13.23.4.160)

Brief: `briefs/rereview.md`. Read: REVIEW-CHECKLIST.md, PATTERN.md, mechanisms.md, checks/review-prechecks.md, dataflow.md,
leaks.md, gate-outcome.md, stub-compile.md, tm-entries.md, tm-violations.md, perf-gains.tsv, this crate's sheet.md, api.txt,
summary.md, brief.md, moves.tsv, tests.tsv, and the listings this crate composes (lint, validate, scheduler, programs, ryoql,
plan, operators, relations, execute, project, screen, language, corpus, cache, store) as they stood on 29 Nov after their own
re-reviews. Code read at 2a207464c and f4ae3bd802 (`git show`), incl. `tastemaker/specs/cli/0.13.0/templates/*`.

Scripts run (29 Nov, after the edits): check-plain 0 lines; check-types 826 types, 0 defined twice; check-quotes 1,677 / 0;
check-graph 21 / 0; check-di nothing for cli; check-files 1 line for cli (D2 below); check-workorders nothing for cli;
coverage 13,719 tip files / 0; tests-coverage nothing for cli; leaks 0; decisions nothing (21.9 open); check-ledger 305 / 0;
dataflow.py 3 lines for cli (K2 below). Not run, as the brief says: stub-workspace.py and cargo. A4, A5, B4, I5 and K3 are
judged from stub-compile.md's last result (29 Nov: 29 crates, 0 errors, 0 warnings; dataflow.md: the probe 0 / 0) and my
reading; that result predates the lint, scheduler and programs re-reviews this crate's composition now follows.

| check | before | fix | after |
|---|---|---|---|
| A1 three sections then NO LONGER PUBLIC | PASS (api.txt USE CASES, PORTS, FACTORIES, NO LONGER PUBLIC) | FACTORIES now holds the two test-support lines (A4) | PASS |
| A2 use case = one trait, one method | PASS: an edge offers entries, not traits (dataflow.py kind `entry`); `resources::command`, `resources::run`; nothing else public | none | PASS |
| A3 ports declared by their user | PASS: none | none | PASS |
| A4 an implementer has all it needs | FAIL: the crate's own replay suite (a separate test target) calls `ryo_cli::linked()` (moves row base.rs, languages.rs) and base.rs's `store_at` read `edge_at(..).store`, `Format::Quiet` (2a207464c tests/fixtures/replay/base.rs:79-88); all `pub(crate)` in the listing, so the suite cannot compile | `linked()` and `resources::store_directory()` public behind `fixtures` (api.txt FACTORIES; sheet 5r; moves rows lib.rs, resources.rs, base.rs) | PASS by reading; stub compile to re-run |
| A5 everything else private, with reason | PASS (each NO LONGER PUBLIC line has `-- SURFACE private:`) | `linked` moved out of the private list | PASS |
| A6 one factory per adapter, only edges call | PASS: no adapter here; this crate is the edge | none | PASS |
| A7 built API = api.txt | FAIL: DONE WHEN ran `cargo public-api` without the `fixtures` feature the test support needs, and offered "rustdoc JSON may stand in" | `--features fixtures`, option dropped (brief 7) | PASS |
| B1 no public Option | PASS (check-plain) | none | PASS |
| B2 no bare primitives | PASS (check-plain) | none | PASS |
| B3 one definition per concept | PASS (check-types: none of cli's types defined elsewhere) | none | PASS |
| B4 enums list variants, structs fields | PASS (stub-compile.md 0 / 0) | none | PASS |
| B5 no layout word | PASS (sheet 9) | none | PASS |
| C1 long-lived deps through `new` | FAIL: the composition took the worker count from the free `workers_to_start`, which scheduler made a use case over the machine's count at `new` | `WorkersToStartUseCaseImpl::new(edge.machine)` (sheet 5r step 1) | PASS |
| C2 no store across a method | PASS (check-di) | none | PASS |
| C3 methods take only what they act on | PASS: `run(arguments, edge)` | none | PASS |
| C4 generics; one Env past three deps | FAIL: sheet 5 built `LoadService::new(.., PrepareService::new())` and `SyntaxService::new()`, which programs' `LoadEnv { Parse, Lower, Profile }` and ryoql's `SyntaxEnv { Operators }` no longer take; the marker types for the syntax, lower, load and check environments were unnamed | six markers `CliSyntax` .. `CliLint` named, `ProfileService::new()`, `SyntaxService::new(OperatorCatalogService::new())` (sheet 5r step 3-4) | PASS |
| C5 `dyn` only per call/file | PASS (`Box<dyn Write + Send>` per answer, `Arc<dyn ..Port>` per run) | none | PASS |
| C6 only edges name concrete types | PASS: this is the edge | none | PASS |
| C7 fixtures in a few lines; a test through fakes | FAIL: tests.tsv's new tests named a recording `SchedulerPort` and a crossing count, but the sheet gave no seam to inject one (composition built inside `run`): left to the builder | private `answered(&impl RowsUseCase, &impl ValidateUseCase, ..)` and `composition::build(edge, budget, Pool)`, each test's fake stated (sheet 5r; tests.tsv rows 158-160) | PASS |
| D1 spec matches namespace | FAIL: summary named `crate-cli` and `nu-hex-cli`; tm-entries has `cli-crate` and `idiomatic.arch/cli` (PATTERN.md 4: edges/cli takes the cli spec, no nu-hex) | summary row corrected | PASS |
| D2 destinations are primitives or spec roles | FAIL (script): sheet 5t `src/resources/<resource>.rs` "the `*Command` enum and its `run`" | 5t now names the one file, `src/resources/query.rs`, as the cli spec's `resource` template (an edge spec role, which D2 admits); operator/relation files gone | FAIL by script, PASS by the check's words: check-files.py lacks the cli spec's `resource` role (Needs other crates 4) |
| D3 one trait per concept | PASS: no concept here | none | PASS |
| D4 length, no catch-all names | PASS (`cases`, `output`, `timings`: cli spec files) | none | PASS |
| D5 imports; IMPORTS = MAY IMPORT | FAIL: brief MAY IMPORT named `-project`, no package (application/project is `idiomatic-sh-ryo-cross_file`); sheet 9 said `describe` is called | brief 3 names `-cross_file`; sheet 9 tagged | PASS (check-graph 21 / 0) |
| E1 no open tm-violations row | PASS (cli rows are section 5, allowed, typed by TM 28 Nov) | none | PASS |
| E2 crate entry and spec at the new path | FAIL: tm-entries' cli spec line lacks main's 0.13.0 params `probe` and `languages` (f4ae3bd802 crates/ryo/tastemaker.toml:125), which the `crates-io-smoke` template reads | brief 6 states them; tm-entries.md is not this crate's file | FAIL until Needs other crates 2 |
| E3 old-path rules have new versions | PASS (tm-entries 4: the 7 shared rows that hard-code `cli/`) | none | PASS |
| E4 new rules the crate relies on drafted | FAIL: the listing's `ProgressLine`, `ExitStatus`, `DryRun`, `RemedyText`, `EventName` and `pub(crate)` items contradict the cli spec 0.13.0 templates, which write the files whole (`pub fn layer<S>() -> Option<..>`, `pub const fn code(self) -> u8`, `pub const fn dry_run(self) -> bool`); no new cli version is drafted, and decision 3's accepted pick says none is cut | decision 9 (open, recommendation 0.14.0 for Ryo alone); brief 6 and DONE WHEN follow it | FAIL until the owner answers 9 and Needs other crates 2 lands |
| F1 each gain names its keeping item | FAIL: the sheet carried rows 37 and 52; perf-gains.tsv's crate column names cli in 37 and 54, not 52; row 54's keeping text was the dropped `stores.worker(active)` closure | rows 37, 54 (52 as room), row 54 kept by one `Stores::new()` to scan and cross-file (sheet 7, brief 5) | PASS |
| F2 hot data stays in the store | PASS: the command prints lint's decoded `RunReport` (the named decode point) | none | PASS |
| F3 allocation and crossing tests | PASS: nothing here touches hot data; `query_run_crosses_lint_once` | none | PASS |
| F4 PERF TO HOLD per gate-outcome.md | PASS (gate cells, bar-cell rule, G1 +0.2%, "none of its own") | rows fixed, "never +0.5%" written | PASS |
| G1 benchmarks still build | PASS: the `commands` bench is gone (cli spec 0.13.0); no linter bench calls this crate | none | PASS |
| G2 stderr keys and events | PASS: `timings` carried path-only | none | PASS |
| H1 owns one thing | PASS (sheet 1: the shell) | none | PASS |
| H2 levers change here alone | PASS (allocator in main.rs; teardown in each composition.rs) | none | PASS |
| I1 no open choice; DONE WHEN commands | PASS (script) | none | PASS |
| I2 moves cover the crate | PASS (coverage 0) | none | PASS |
| I3 tests carried or reasoned | PASS (tests-coverage) | query run rows name `RowsUseCase::rows` | PASS |
| I4 DONE WHEN runs as written | FAIL: "(162 less the 14 dropped), by name" (tests.tsv has 167 rows, 141 run by default); `--test smoke` run against an installed binary, which decision 8 makes release-only; brief 1 and 4 counts wrong (moves 127/24/23/2/102, tests 165/118/29) | 141 with `--lib --bins --tests`, `--test smoke --no-run`, counts recounted (118/24/28/2/106; 167: 117/32/4/14) | PASS |
| I5 contracts compile together | PASS (stub-compile.md 0 / 0) | the two new public lines | PASS on the last result; the reconcile stub compile covers the new lines |
| J1 quotes match | PASS (check-quotes) | none | PASS |
| J2 ledger fates | PASS (check-ledger) | none | PASS |
| J3 summary matches listing | FAIL: summary kept `describe` in the dependency row, "builds all six itself", "66 items leave", `linked` among the private, 52 carried tests, line counts 468 / 194 | summary rewritten in those places | PASS |
| K1 dataflow nodes and edges match | FAIL: the composition called `LintUseCase::rows(request, &memory)` (lint split it into `RowsUseCase`), the free `workers_to_start`, scheduler's `impl for Arc<P>` (dropped TM 28 Nov); the private calls and env impls were not on the listing | api.txt use lines, a CALLS line (`RowsUseCase`, `WorkersToStartUseCase`, `ValidateUseCase`) and an IMPLEMENTS line (the six environments); sheet 5r | PASS (dataflow.py no longer reports lint's `RowsUseCase` or scheduler's `WorkersToStartUseCase` unreached) |
| K2 dataflow.py passes | FAIL: `composition: ryo_cli::resources::run: composes ryo_scheduler::workers_to_start`; `path a step 1: workers_to_start is on no listing`; `path a step 12: LintUseCase::rows is on no listing` | the sheet is fixed; the three lines come from checks/dataflow_paths.py, which still writes the old calls | FAIL until Needs other crates 1 |
| K3 the probe type-checks | PASS on dataflow.md's last result (0 / 0), but its `a_query_run` calls `workers_to_start` and `lint.rows(.., &memory)`, which the listings no longer have: it fails at its next run | none in the probe (it is not this crate's) | FAIL expected until Needs other crates 1 |
| L1 no language concept | PASS (leaks.py 0; languages.rs is leaks allowlist row 9) | none | PASS |
| L2 no rule concept | PASS (leaks.py; the rule-reading replay files go to benchmarks) | none | PASS |
| L3 relations declared by languages | PASS: this crate names no relation | none | PASS |
| L4 rule packs only under tools/ | PASS (leaks.py, check-graph) | none | PASS |
| M1-M5 semantic analysis not boxed out | PASS: the command composes lint's parts and prints; a new relation family, another filler, repository-wide answers or a whole-program phase change lint's `LintPorts`, which this crate's `composition.rs` fills, not its contract | none | PASS |

Fails before: 15 (A4, A7, C1, C4, C7, D1, D2, D5, E2, E4, F1, I4, J3, K1, K2). Fails after: 4, each waiting on a file
that is not this crate's: D2 (check-files.py), E2 and E4 (tm-entries.md; E4 also on owner decision 9), K2 (dataflow_paths.py);
K3 passes on its last result and is expected to fail at its next run for the same reason as K2.

Also fixed while reading (counted under K1): only validate's `Refused { error }` becomes `LintError::Rule { id, error }`;
`Uncompilable` and `UnknownKind` leave `Unrunnable` (lint api.txt `LintError::Rule`, FACT 29 Nov), where the sheet said
`Refused` or `Uncompilable`.

## Needs other crates (for the reconcile pass)

1. **checks/dataflow_paths.py** (K2, K3): `COMPOSITIONS["ryo_cli::resources::run"]` and `["ryo::query::run"]`: replace
   `ryo_scheduler::workers_to_start` with scheduler's `WorkersToStartUseCaseImpl::new` (and the `WorkersToStartUseCase` call),
   add lint's `RowsUseCaseImpl::new` and `RowsUseCase`; path (a) step 1 becomes `WorkersToStartUseCase::workers_to_start`
   (`WorkersAsked` -> `WorkerCount`, over `WorkersToStartUseCaseImpl::new(WorkerCount)`), step 11 the memory port goes in at
   `RowsUseCaseImpl::new(RowsPorts { lint, memory })`, step 12 `RowsUseCase::rows(RunRequest) -> RunReport`; the probe's
   `a_query_run` writes the same, and `compose` builds `LoadService::new(parse, lower, ProfileService::new())` (path a step 7,
   programs' REVIEW 29 Nov).
2. **tm-entries.md** (E2, E4): the edges/cli `idiomatic.arch/cli` line gains main's params `probe = "`query run` of a comment
   query over one `smoke.rs`"` and `languages = "linked"`; section 4 drafts `idiomatic.arch/cli` 0.14.0 (decision 9): the
   templates `output-progress` (`ProgressLine { Drawn, Silent }`), `outcome` (`code -> ExitStatus`), `outcome-remedy`
   (`Next::{Fix, Run}(RemedyText)`), `output-dry-run` (`DryRun`), `cli-timings` (`EventName`), `edge` (Ryo's typed fields) and
   every template item but `resources::{command, run}` `pub(crate)`, locked by Ryo's `tastemaker.lock` alone. Optionally the
   alias `cli-crate` renamed `crate-cli` to match every other crate's `crate-<name>`.
3. **application/execute, application/project, inbound/lint** (with operators' and programs' REVIEW 29 Nov): operators says the
   edge injects `ProfileService` into execute, project, programs and lint; programs says `BindService` goes into execute's
   `ScanEnv`. Only programs' listing takes them yet. When the others do, this crate's composition (sheet 5r) adds the same
   values; the reconcile pass edits sheet 5r with them.
4. **checks/check-files.py** (D2): admit the cli spec's `resource` template (`src/resources/{resource}.rs`: the resource's `mod`
   lines, its `*Command` enum and `run`) and `command-module` (`src/resources/{resource}/{command}.rs`) as edge roles, beside
   `CLI_FIXED`.
5. **inbound/lint** (if the SDK's request lands): the SDK's review asks lint for `RefusalPort` in `LintPorts` (edges/sdk sheet 5r).
   If the reconcile pass accepts it, `query run` composes `refusal: Arc::new(CliRefusal(validate))` over its validate use case
   and `answered` drops its after-call wording of `Unrunnable`; sheet 5r says so.

## Owner questions

- **Decision 9 (new, open; DECISIONS.md 21.9):** a new `idiomatic.arch/cli` version for Ryo's command line. Decision 3's
  accepted pick ("no new cli spec version for this build") cannot stand beside the owner's no-Option, no-bare-primitive (no
  exemption for the command line) and use-cases-only rules the listing applies: Tastemaker fails every such file under 0.13.0.
  Recommend: 0.14.0, locked by Ryo alone; Tastemaker's and Asymptote's command lines keep 0.13.0 until they move; decision 3
  reads "superseded by decision 9". The work order follows the recommendation (brief 6).
