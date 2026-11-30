# Flags and special cases audit (29 Nov)

Owner, 29 Nov: "can you please look for flags and special cases across the rest of the interfaces and contracts", after
"feature flags should be different adapters passed in" (and: one execution path, no fast path; no special cases for
benchmarked rules; no exemptions; behaviour chosen by what is injected through `new`). Coordinator: "one bead for each".

Scope read: `api.txt`, `sheet.md`, `brief.md`, `moves.tsv` of the 23 crate folders, `languages/` (nine crates) and
`benchmarks/`; `PATTERN.md`; `tm-entries.md`; build 139 code read with `git -C /workspaces/idiomatic-public-benchmark show
2a207464c:<path>` where a drafted row moves it. Every `std::env::var*` and every non-test `cfg(feature)` under
`crates/ryo` at 2a207464c was listed by `git grep` and traced to its draft row. Profiling lines are being rewritten by
another editor; they are only listed (section 4), not given beads.

C = `/workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts`. `@139:` = `2a207464c:`.

## 1. Findings, sorted by impact (one bead each)

Hot path = per file, per step or per lint call. Kinds: FEAT cargo feature, ENV environment read, MODE caller-chosen
mode/bool, CFG compile-time switch, SPEC special case or bench-only hook, GLOBAL process-global switch, GAP a check or
row that lets a removed switch survive.

| ID | Bead title | Kind | Crate | Path | Where (C-relative) |
|---|---|---|---|---|---|
| F1 | Replace lint's `bench-hooks` feature, `print_measurement` and the `MEASURED` static with an injected session-report adapter | FEAT, CFG, SPEC, GLOBAL | inbound/lint, edges/sdk, benchmarks | per lint call | inbound/lint/moves.tsv:3, :4, :16, :17; inbound/lint/api.txt:227; inbound/lint/sheet.md:415, :451-453, :487; edges/sdk/api.txt:123; edges/sdk/moves.tsv:3, :37; edges/sdk/sheet.md:289, :481-482; edges/sdk/brief.md:36, :38; benchmarks/moves.tsv:1070; benchmarks/brief.md:31 |
| F2 | Split `ScreenUseCase::screen(.., ScreenPass, ..)` into `contents` and `checks` methods | MODE | application/screen, application/execute | per file, twice | application/screen/api.txt:50, :67-69; application/screen/sheet.md:307, :535; application/execute/sheet.md:1008 |
| F3 | Emit the `ryo::node_counters` event from an injected adapter, not unconditionally from lint | SPEC | inbound/lint, benchmarks (tools/benchmark) | per lint call | inbound/lint/moves.tsv:3 (`tracing (the ryo::node_counters event)`), :13; inbound/lint/sheet.md:172, :337; application/execute/sheet.md:466, :804 |
| F4 | Remove `CachePort::keeps`/`CacheKeeping`: lint's keyed replay becomes a port with an Off and a Cached adapter | MODE | outbound/cache, inbound/lint | per lint call | outbound/cache/api.txt:67, :102-104; outbound/cache/sheet.md:283-288, :416; inbound/lint/sheet.md:277, :596 |
| F5 | Replace the SDK's `Cache { None, At(PathBuf) }` enum with an injected cache adapter in `Linter::new` | MODE | edges/sdk (+ cli replay test, lint images) | per Linter | edges/sdk/api.txt:48, :51-53; edges/sdk/sheet.md:205-212, :432-433, :526, :545-546; edges/sdk/moves.tsv:74; edges/cli/moves.tsv:158 |
| F6 | Inject the cross-file rule budget through `CrossFileEnv`, not a closure field of `CrossFileRun` | MODE, SPEC | application/project, inbound/lint | per rule per call | application/project/api.txt:65, :87-89, :103, :107; application/project/moves.tsv:24; application/project/sheet.md:802-807 |
| F7 | If the whole-call memo returns, make it an injected adapter, never conditioned on `Corpus::Given` and a discarding cache | SPEC (latent) | inbound/lint | per lint call | inbound/lint/sheet.md:596 (build 139: `@139:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:529`) |
| F8 | Remove the cli's global `QUIET` AtomicBool; pass the progress choice explicitly | GLOBAL | edges/cli | per command | edges/cli/moves.tsv:39 (`layer<S>()` keeps no argument), :34; edges/cli/api.txt:206, :213 (build 139: `output/progress.rs:16, :29`, `output.rs:256`, `output/dry_run.rs:31`) |
| F9 | Replace the cli's `Format` enum matches with one render adapter chosen at composition | MODE | edges/cli | per command | edges/cli/api.txt:185-189; edges/cli/moves.tsv:34 (build 139: `output.rs:118-123, :165, :262, :267-271`, `output/schemas.rs:147`) |
| F10 | Remove `--timings` (`Timings`, `TimingsGuard`, the `phase-diagnostic` cfg and the `TimingsView` adapters) from the `ryo` binary; timing a run is `ryo-profile` passing a `ryo_profile` adapter [changed: NO-TIMINGS-FLAG 30 Nov: owner "i dont want flags. i want different adapters"]: was "Replace `--timings` `Timings`/`TimingsGuard` enums and the `phase-diagnostic` cfg with timing-view adapters" | MODE, CFG, FEAT | edges/cli | per command | edges/cli/api.txt:216-229; edges/cli/moves.tsv:3, :130-131 (build 139: `timings.rs:8, :32, :54, :125`; `cli/Cargo.toml` `phase-diagnostic = []`) |
| F11 | Replace the conformance kit's `RYO_ROUTES_RECORD`/`RYO_ROUTES_CORPUS(_NAME)` env reads with explicit functions and a recorder binary | ENV | outbound/language (kit), languages | test kit | outbound/language/api.txt:832; outbound/language/moves.tsv:94 (build 139: `sdk/src/resources/languages/contract.rs:177, :187`) |
| F12 | Split `SchedulerFake.outcome: FakeOutcome` into two fakes | MODE | outbound/scheduler | test double | outbound/scheduler/api.txt:76-78; outbound/scheduler/moves.tsv:33 |
| F13 | Replace the benchmark collector's `heap-profile` cargo feature with a second binary | FEAT, CFG | benchmarks (tools/benchmark) | tool | benchmarks/moves.tsv:3, :482, :573 (build 139: `benchmark/Cargo.toml:67`, `src/lib.rs:11, :17`, `outbound/executables/adapters/cargo/adapter.rs:115`) |
| F14 | Name every dropped `pair-diagnostics` block in screen's move rows and widen its DONE WHEN grep | GAP | application/screen | n/a | application/screen/moves.tsv:3, :40, :49; application/screen/brief.md:74 |
| F15 | List every crate's `fixtures` feature in the `test-only-features` entry | GAP | tm-entries | n/a | tm-entries.md:391 |
| F17 | Remove the cli's nine per-language cargo features: the `ryo` composition passes all nine languages | FEAT | edges/cli | per build | edges/cli/moves.tsv:3; edges/cli/brief.md:22 (added 29 Nov, coordinator: decided by the owner's standing rulings) |
| F16 | Drop the harness's `fixtures = ["ryo/fixtures"]` and the SDK dev-dependency's `fixtures`: the SDK has no such feature | GAP | benchmarks (tools/benchmark) | n/a | benchmarks/moves.tsv:3 ("the dev-dependency's `fixtures` feature as today"); edges/sdk/moves.tsv:3 ("no `fixtures` feature (5f)") |

## 2. The exact change, per finding

**F1** (lint, SDK, images). Today: lint's Cargo row declares `bench-hooks`; `pub fn print_measurement()` exists only
under it; build 139's `session/measure.rs` (a `static MEASURED: Mutex<Measurement>`, `measure.rs:25`) moves to
`lint/service.rs` "under bench-hooks" (lint moves.tsv:17); build 139 also changes the call path under the cfg
(`session/entry.rs:104, :312-363, :376-411, :619-624`). The SDK forwards the feature and re-exports the function.
Change:
- New lint port `ryo_lint::outbound::session_report::interface::SessionReportPort: Send + Sync` with one method
  `fn round(&self, &ryo_lint::RoundTally)`, called once at the end of every `lint` call in every build.
  `RoundTally` (lint `types.rs`) holds every CHECK_SESSION key lint already computes (calls, requests, failed_calls,
  programs, bindings, sources, reads, parses, distinct_pairs, skipped, evaluated, productive, empty, refused, the
  phase seconds from the summed `ScanCounters.clocks`, admission, bound_proofs, literal_positions, certified_pairs,
  requirement_programs, requirement_bindings, visit_projects, the UNANSWERED reasons, reused_binding_entries, round sizes).
- Adapters (lint `outbound/session_report/adapters/`): `SessionReportOffAdapter` (factory `off()`, every method empty;
  the product, `query::run`, Tastemaker) and `CheckSessionLineAdapter` (factory `check_session_line()`; sums rounds
  and writes build 139's `UNANSWERED`, `ADMISSION_EPOCH`, `TM_ROUND_COUNTS`, `CHECK_SESSION live` lines, same keys and
  order as `@139:crates/ryo/crates/sdk/src/resources/linter/lint/session/measure.rs:47-75`, from
  `fn write(&self, &mut dyn std::io::Write)`). Fixture: `RecordingSessionReport` (lint `fixtures`), which the restated
  test `print_measurement_prints_every_check_session_key` reads.
- `LintPorts` gains `session_report: Arc<dyn SessionReportPort>`; the SDK's `Linter::new` takes it as an argument (with
  F5's cache adapter) and re-exports both factories as `ryo::linter::report::{off, check_session_line}`.
- Delete: lint moves.tsv:3 "feature `bench-hooks` (print_measurement) and"; moves.tsv:4 "`pub fn print_measurement`
  under bench-hooks"; moves.tsv:17 "under bench-hooks" (destination becomes
  `src/outbound/session_report/adapters/check_session_line/adapter.rs`, no static); lint api.txt:227 (replace by the
  port, the two factories and `RoundTally`); lint sheet.md:415, :487 the `bench-hooks` clauses; SDK api.txt:123,
  moves.tsv:3 `feature bench-hooks = [..]`, moves.tsv:37 "print_measurement under bench-hooks", sheet.md:289,
  :481-482, brief.md:36 and :38 (`--features bench-hooks` becomes plain `cargo test`).
- Images: benchmarks/moves.tsv:1070 drops `features [bench-hooks]`; the lint images build their `Linter` with
  `report::check_session_line()` and call its `write(&mut stderr)` where build 139 calls `sdk::print_measurement()`
  (`@139:crates/ryo/crates/executor/benches/lint_image/main.rs:157`); benchmarks/brief.md:31 "its bench-hooks
  print_measurement" becomes "the `check_session_line` report adapter". The `tm` image's call
  (`@139:crates/tastemaker/benchmarks/project/live/tm_main.rs:72`) is Tastemaker's work order (section 5).
- Coordinate with the profiling editor: the clock keys come from `ScanCounters.clocks` (RunCounters through the
  injected `Instruments`); this bead moves only the reporting, not the clock source.

**F2** (screen, execute). `ScreenUseCase::screen<F>(&self, &Screens, ScreenPass, &[RuleOrdinal], &F, &mut
ScreenScratch, &mut [Verdict])` takes `ScreenPass { Checks, Contents }` and dispatches to the injected `Clauses::contents`
or `WitnessRun::checks`. Change: screen api.txt:50 becomes two lines, `ScreenUseCase::contents<F>(&self, &Screens,
&[RuleOrdinal], &F, &mut ScreenScratch, &mut [Verdict])` and `ScreenUseCase::checks<F>(..)` (same arguments); delete
api.txt:67-69 (`ScreenPass`); sheet.md:307, :535 and :595 name the two methods; execute sheet.md:1008 calls `contents`
before the fill and `checks` after it. No adapter is needed: both always run, so they are two methods (owner, 28 Nov:
"two cases are two methods or a named enum"; the named enum is allowed, so this is the owner's call, section 5).

**F3** (lint, benchmark harness). Lint emits `tracing::event!(name: "run", target: "ryo::node_counters", ..)` in every
build for one reader, the benchmark harness (`@139:crates/ryo/crates/benchmark/src/outbound/engine/adapters/local/writer.rs:24`,
`application/profile_evidence.rs:325`). Change: `RoundTally` (F1) carries `step_runs` and `nodes_made`; a third adapter
of `SessionReportPort`, `NodeCountersEventAdapter` (factory `node_counters_event()`), emits the same event (target,
name, fields) from `round`; tools/benchmark's local engine adapter composes it (benchmarks moves row for
`outbound/engine/adapters/local/adapter.rs` gains the factory call). Delete `tracing` from lint moves.tsv:3 and the
event from moves.tsv:13 and sheet.md:172, :337; execute sheet.md:466, :804 say "lint's report adapter".

**F4** (cache, lint). Lint asks `CachePort::keeps()` and branches (sheet.md:277 "only when `CachePort::keeps()` says the
cache keeps", :596). Change: new lint port `ryo_lint::outbound::kept_run::interface::KeptRunPort: Send + Sync` with
`fn lookup(&self, &ryo_lint::ScopeInputs<'_>) -> ryo_cache::ScopeLookup<'_>` (makes the scope key with `KeyWriter`,
reads the snapshot once per call, `Kept::find`) and `fn keep(&self, ryo_lint::KeptRound)`; adapters
`KeptRunOffAdapter` (factory `off()`: `lookup` answers `ScopeLookup::Missing` with no key made and no read, `keep` is
empty) and `KeptRunCachedAdapter<C: ryo_cache::CachePort>` (factory `cached(C)`: today's step 2 and the keep, moved
whole). Lint calls both unconditionally. Delete cache api.txt:67 (`keeps`) and :102-104 (`CacheKeeping`), cache
sheet.md:283-288 and :416; lint sheet.md:277 and :596 say "the injected kept-run adapter". `ryo_cache::factory::discard`
stays (a designed contract, the null `CachePort` its own tests use).

**F5** (SDK). `Linter::new(Languages, WorkerPool, Cache)` with `#[non_exhaustive] enum Cache { None, At(PathBuf) }`;
`new` maps the variant to an adapter (sheet.md:208-209). Change: SDK api.txt:48 becomes
`pub fn ryo::linter::Linter::new<K: ryo_lint::KeptRunPort + 'static, R: ryo_lint::SessionReportPort + 'static>(Languages, WorkerPool, K, R) -> Self`
(R from F1); delete api.txt:51-53; add `pub fn ryo::linter::cache::none() -> impl ryo_lint::KeptRunPort` (F4's `off()`)
and `pub fn ryo::linter::cache::at(std::path::PathBuf) -> impl ryo_lint::KeptRunPort` (F4's `cached(ryo_cache::factory::file(CacheLocation { directory, build }, ..))`,
the build identity taken there once). Rewrite sheet.md:205-212 (5b), :432-433, :526, :545-546; moves.tsv:74 (`query::run`
uses `cache::none()`); cli moves.tsv:158 (`sdk::cache::at(root.join(..))`); the lint images map `--retain-findings` to
`cache::at(root.join(".ryo_cache"))`, else `cache::none()` (benchmarks moves row for `lint_image/main.rs`).

**F6** (cross_file, lint). `CrossFileRun.budget: &dyn Fn(RuleOrdinal) -> BudgetCheck` is behaviour handed in as request
data; the lint path and the rows path differ only by the closure they pass. Change: new
`ryo_cross_file::domain::budget::interface::RuleBudget: Send + Sync` with `fn check(&self, ryo_operators::RuleOrdinal) -> ryo_cross_file::BudgetCheck`;
`CrossFileEnv::Budget: RuleBudget` (project api.txt:107 block); `CrossFileUseCaseImpl::new(.., E::Budget, ..)` (api.txt:103);
delete the `budget` field from api.txt:65. Adapters: `UnboundedBudget` (cross_file `domain/budget/service.rs`, always
`Fits`; the lint edge composition) and `ResidentMemoryBudget<M: ryo_lint::MemoryPort>` (lint `outbound/budget/`, main's
`within(memory.resident_bytes()?, ..)` from `@f4ae3bd802:crates/ryo/crates/core/src/application/cross_file/ordinary/service.rs:34`;
the rows edge composition). project moves.tsv:24 and sheet.md:802-807 name the trait.

**F7** (lint). sheet.md:596: "if one is, the memo comes back inside lint (private)". Build 139's memo applies only when
`unbounded && self.store.is_none() && authority == Authority::Given` (entry.rs:529): a special case for one caller
shape. Change the sentence to: "if one is, the memo comes back as an injected `CallMemoPort` (`CallMemoOffAdapter`,
`RecentCallsAdapter`), applied to every request whatever its corpus or cache".

**F8** (cli). `static QUIET: AtomicBool` (`@139:crates/ryo/cli/src/output/progress.rs:16`) is set by `output.rs:256` and
read by `progress.rs:29` and `dry_run.rs:31`; the draft keeps `layer<S>()` with no argument (cli moves.tsv:39, api.txt:213),
so the global survives. Change: moves.tsv:39 adds "the `QUIET` static goes"; api.txt:213 becomes
`layer<S>(ryo_cli::output::Format) -> ProgressLine<impl Layer<S>>` (`Silent` for `Format::Quiet` or a non-terminal
stderr); api.txt:206 becomes `planned(ryo_cli::output::Format, &dyn Display)`; moves.tsv:34 adds "no store into
`progress::QUIET`".

**F9** (cli). `Format { Json, Markdown, Quiet, Terminal }` is matched at five sites. Change: private trait
`ryo_cli::output::render::interface::Render` (`fn answer(&self, &dyn Display) -> io::Result<()>`, `fn schema(&self) -> SchemaForm`,
`fn progress(&self) -> ProgressLine<..>`) with `TerminalRender` (pager and styles), `JsonRender`, `MarkdownRender`,
`QuietRender`; the global flags pick one in `resources.rs`'s composition and every command takes `&dyn Render`.
api.txt:185-189 list the four renders in place of `Format`'s variants; moves.tsv:34 says so. (F8 then takes `&dyn Render`.)

**F10** (cli). `Timings { Off, Tree, Chrome, Phases }` and `TimingsGuard` are matched in `install`; `Phases` is under
`#[cfg(all(feature = "phase-diagnostic", target_os = "linux"))]` at build 139, yet cli moves.tsv:3 does not list the
feature while api.txt:219, :225 list `Phases` (not confirmed which is meant). Change: private trait
`ryo_cli::timings::interface::TimingsView` (`fn install(&self, Instant, &'static [EventName]) -> Result<Box<dyn Any + Send>, SetGlobalDefaultError>`)
with `NoTimings`, `TreeTimings`, `ChromeTrace`, `PhaseTable` (always compiled; off Linux its `install` answers an error
the command prints); `--timings` maps to one at composition. Delete the four cfgs and `phase-diagnostic`; api.txt:216-229
list the trait and four views; moves.tsv:130-131 say so. The profiling editor's `--profile` is separate (cli brief.md:42).

**F10 as settled, 30 Nov** [changed: NO-TIMINGS-FLAG 30 Nov: owner "i dont want flags. i want different adapters"]. Owner, 30 Nov: "i dont want flags. i want different adapters", on the `TimingsView`
change above, which kept `--timings` on the default `ryo` binary, read `std::time::Instant` and installed `tracing` spans,
and so left the cli crate outside `no-local-timing`'s scope. The change above is superseded:
- The `ryo` binary has no `--timings`: no `Timings`, `TimingsArgs`, `TimingsTree`, `TimingsView` or its four adapters, no
  `EventName`, no `src/timings.rs` or `src/timings/phases.rs`, no `Instant::now()` in `resources.rs`, no `tracing-chrome`
  dependency, and their 14 tests (cli tests.tsv, dropped). It passes `InstrumentsOff` and prints no timings. What build
  139's `Timings::Off` branch also did, installing the progress line's subscriber (`timings.rs:92-99`), moves to the
  private `output::progress::install(&dyn Render)` (cli api.txt; moves.tsv), which reads no clock.
- Timing a run is the `ryo-profile` binary: its `entry.rs` passes the adapter, chosen once at its edge
  (`ryo_profile::outbound::instruments::factory::on()`, or the one adapter `--tool <name>` names, e.g. `--tool clock`), to
  `resources::run`, and its output view prints that adapter's `lines()` after the run. It reads no clock of its own.
- What each build 139 view becomes: `tree` (wall per crate, hex and port method, self time) is `ryo-profile --tool clock`
  (thread CPU, wall and self time per point); `chrome` is `ryo-profile --tool trace` (one `tracing` span per point, in
  `ryo_profile`); `phases` is `ryo-profile --tool run_counters` (build 139's printed run clocks). No view behaviour is kept
  in the command line; `ryo-profile`'s output prints the adapter's lines as they are, so nothing of the tree's printer
  (`TimingsTree::print`, its overlap arithmetic over its own `Instant` reads) is carried.
- `no-local-timing` (tm-entries.md 10b) includes `crates/edges/idiomatic-sh-ryo/src/**/*.rs` again; only
  `idiomatic-sh-ryo-profile` stays outside.

**F11** (language kit). `routes_frozen` is carried "as the tip has it" (api.txt:832): it reads `RYO_ROUTES_RECORD` to
switch from verifying to rewriting the frozen files, and `RYO_ROUTES_CORPUS`/`RYO_ROUTES_CORPUS_NAME` to add a corpus.
Change: api.txt:832 stays verify-only; add `pub fn ryo_language::contract::record_routes(&LanguageConnection, ManifestDir, &LanguageName, ryo_language::contract::RecordReason)`
and `pub fn ryo_language::contract::routes_corpus_frozen(&LanguageConnection, ManifestDir, &LanguageName, ryo_language::contract::CorpusRoots, ryo_language::contract::CorpusName)`;
moves.tsv:94 says no environment read. The recorder (`routes-rerecord.sh`) calls a new tools-workspace binary
`tools/routes_record` (`routes-record <language> <reason> [<corpus roots> <name>]`) that calls `record_routes`.

**F12** (scheduler). `SchedulerFake { outcome: FakeOutcome { Runs, Fails } }`. Change: `SchedulerFake` (runs) and
`FailingSchedulerFake` (fails), both `impl SchedulerPort`; delete api.txt:76-78's `outcome` field and `FakeOutcome`;
moves.tsv:33 says "`fails: bool` becomes two fakes".

**F13** (benchmark harness). `heap-profile = []` picks the system allocator (`lib.rs:11, :17`) and the cargo adapter
passes `--features benchmark/heap-profile` (`adapter.rs:115`). A global allocator is static, so the choice is two
binaries: `benchmark-collector` (shipping allocator) and `benchmark-collector-heap` (`src/bin/benchmark-collector-heap.rs`,
system allocator); the cargo adapter builds the second by `--bin`. benchmarks moves.tsv:3 drops the feature, :482 the
cfg, :573 the `--features` argument.

**F14** (screen). moves.tsv:3's body still says "feature pair-diagnostics = [] (.. `VEC_PAIR_METER`, `VEC_PAIR_TRACE`,
`VEC_PAIR_OMIT`, `VEC_PAIR_FULL`, `VEC_PAY_PREP` read inside the crate)" under a later `[changed]` that removes it;
moves.tsv:40 does not name `pair_summary.rs:1771-1783` (`VEC_PAIR_METER`, the `PAYREGEX` print) as dropped; moves.tsv:49
(`exact.rs` 713-1025, rewritten) does not name the three `pair-diagnostics` blocks at `exact.rs:776-784` (`VEC_PAY_PREP`,
`PAYPROOF`), `:898-905` (`VEC_PAIR_TRACE`, `PROVEN`), `:906-921` (`VEC_EXACT_DIAG`, `PROOF`). Change: delete the stale
clause from row 3's body; add "dropped" notes for those ranges to rows 40 and 49; brief.md:74's grep becomes
`'pair-diagnostics|VEC_|PAYREGEX|PAYPROOF|PROVEN|thread_cpu|cpu_time|Instant::now|const PROFILE|Meter\b'`.

**F15** (tm-entries). `test-only-features` (tm-entries.md:391) lists only measure, language, table, tree, relations,
screen and scheduler, but the drafts also give `fixtures` to operators (brief.md:105), plan (:95), ryoql (:90), describe
(:22), validate (:22), lint (:41), corpus (:57), the cli (api.txt:58-61) and the nine languages (languages/brief.md:78-79).
Change: add `idiomatic-sh-ryo-{operators,plan,ryoql,describe,validate,lint,corpus}/fixtures`, `idiomatic-sh-ryo/fixtures`
and `idiomatic-sh-ryo-{css,go,html,json,markdown,python,rust,toml,typescript}/fixtures` to `params.features`, and the
same to the description.

**F16** (benchmark harness). Build 139's harness has `fixtures = ["ryo/fixtures"]` and benchmarks moves.tsv:3 keeps "the
dev-dependency's `fixtures` feature as today", but the drafted SDK has no `fixtures` feature (edges/sdk/moves.tsv:3), so
the manifest cannot resolve. Change: moves.tsv:3 drops the harness's `fixtures` feature and the SDK dev-dependency's
`features = ["fixtures"]`; the harness keeps its own `fixtures = []` for its self dev-dependency
(`@139:crates/ryo/crates/benchmark/Cargo.toml:51`). The SDK's only `fixtures` item at build 139, `ryo::cases`, is "read
by no crate outside the SDK at the tip" (edges/sdk/api.txt:306), so nothing in the harness loses a name.

**F17** (cli; added 29 Nov, decided). Owner 2026-10-22: "For now let's just include all the languages" (alpha links every
language), and 29 Nov: flags become adapters passed in. Change: the cli's nine per-language cargo features go; `ryo`'s
composition passes all nine languages' `linked(..)` connections to the SDK; a per-registry build later is a separate
composition (its own binary) passing its own language set, never a feature. cli moves.tsv:3 and brief.md:22 say so.
[changed: FLAGS 29 Nov: F17 cli language features]

**Applied 29 Nov (HANDOFF pass).** F1-F17 are applied to the listings, the probe and the work orders, each change tagged
`[changed: FLAGS 29 Nov: F<n>]`, with the coordinator's decisions: F2 two methods (`contents`, `checks`), no enum; F4/F5
`Linter::new(languages, pool, cache)` keeps its shape, `cache` an injected kept-run adapter (`cache::off()` or
`cache::at(path)`), and the session-report adapter (F1) goes to `Linter::instrumented`; F7 the rule written, nothing built.
Section 4's profiling leftovers are fixed under ADAPTERS 29 Nov. Section 5's per-language features became F17; the `tm`
image's `--tm-batch-retained` and `TM_CORPUS_*` stay Tastemaker's work order.

## 3. The `fixtures` features (the standard test-only pattern)

None of these switches behaviour: each gates the compiling of test adapters and kits that are already passed through
`new` or called by tests. Keep the pattern; the changes are F12, F15 and F16.

| Crate | What `fixtures` holds | Test double? | Verdict |
|---|---|---|---|
| domain/measure | `RecordingInstruments`, `tool_contract`, `reports_every_point` (api.txt) | yes, an `Instruments` adapter | keep |
| outbound/language | the conformance kit `ryo_language::contract::*` (about 60 items, api.txt:741-832); `#[cfg(any(test, feature = "fixtures"))]` fixtures module (moves.tsv:71) | no, a kit | keep (F11 for its env reads) |
| languages (nine) | `fixtures::{walk, expected}`, python's `fixtures::contracts` (languages/api.txt) | no, test data | keep; add to the rule (F15) |
| domain/table | `tables` and `store_factory` fixtures (moves.tsv:25, :27) | yes, `Tables`/`StoreFactory` adapters | keep |
| domain/tree | tree fixtures (moves.tsv:83) | yes | keep |
| domain/relations | `row_writer` fixtures (moves.tsv:425); `cases.rs` under `cfg(test, fixtures)` (moves.tsv:438) | yes / kit | keep |
| application/screen | fake `ScreenFile`, contract cases (moves.tsv:3) | yes, a `ScreenFile` adapter | keep |
| outbound/scheduler | `SchedulerFake`, `CountingSchedulerFake` (with `dhat`) (api.txt:76-78) | yes | keep the feature; F12 for the mode field |
| outbound/corpus | `CorpusFake`, `contract::check` (api.txt:110) | yes, a `CorpusPort` adapter | keep; add to the rule (F15) |
| operators, plan, ryoql, describe, validate, lint | contract cases and fakes their tests name (`--features fixtures` in each brief) | yes | keep; add to the rule (F15) |
| edges/cli | `ryo_cli::linked()`, `resources::store_directory()` public only under it (api.txt:58-61) | no: production functions made public for the replay test target | keep (visibility, not behaviour); add to the rule (F15) |
| outbound/store | `crossings` feature: dropped (moves.tsv:3 `[changed: PROFILING 29 Nov]`, brief.md:38) | n/a | confirmed gone |

## 4. Profiling: what still names a flag (for the profiling editor; no bead here)

As read during this audit (the other editor is mid-change, so recheck at their landing):
- cli cargo feature `profile` and `#[cfg(feature = "profile")]`: edges/cli/api.txt:112, moves.tsv:3, :282, sheet.md:342,
  brief.md:47, :50, :51; tm-entries.md:196 allowlists `idiomatic-sh-ryo-profile` for the cli.
- lint images' cargo feature `metered` (`required-features = ["metered"]`): benchmarks/brief.md:32, :53, :63, :64;
  benchmarks/moves.tsv:1214-1216; benchmarks/sheet.md:534.
- `RYO_INSTRUMENTS`: outbound/profile/sheet.md:49 still says `InstrumentsOnService::new(..)` reads it, while outbound/profile/api.txt:10
  says it is gone; readers still name it at benchmarks/brief.md (three lines), application/execute/brief.md:36, :99,
  inbound/lint/api.txt:227, application/project/api.txt:90, outbound/scheduler/brief.md:19, :72, edges/sdk/brief.md:53.
- Two SDK constructors `Linter::new` / `Linter::instrumented` (edges/sdk/api.txt:48-49): an adapter choice made by which
  constructor is called; F5 already adds arguments to `new`, so the kit can join them as one more argument.
- Historic sentences only: domain/measure/sheet.md:28 and domain/operators/api.txt:491 describe the old `profile`
  feature of operators (gone).

## 5. Needs the owner

- **Per-language cargo features in the cli** (edges/cli/moves.tsv:3, brief.md:22: "the nine languages each optional
  behind its feature, as today"). A compile-time choice of which language adapters exist. Owner, 2026-10-19: "we can just
  allow registration for now" (languages linked behind Cargo features), and 2026-10-22 for alpha: "For now let's just
  include all the languages". Under the 29 Nov ruling the alternative is the cli always linking the nine (alpha's state)
  and the features going. Not given a bead until the owner says.
- **F2**: the owner's 28 Nov rule allows a named enum; I recommend two methods (both passes always run, the enum only
  selects which injected service is called).
- **F4/F5** change the SDK's public constructor.
- **Tastemaker-owned, not in these work orders** (edges/sdk/brief.md:43 "This work order edits nothing under
  crates/tastemaker"): the `tm` image's `--tm-batch-retained` flag (benchmarks/sheet.md:294, :565) and its capture
  decoder's `TM_CORPUS_INVENTORIES`/`TM_CORPUS_PROJECTS` (build 139 read them in `executor/src/check_session/replay.rs:53,
  :148, :154`, left behind by application/execute/moves.tsv:103; benchmarks/sheet.md:559 gives the decoder to the bench
  package; whether it still reads them from the environment is not confirmed); Tastemaker's `Cache::None` on a dry run
  (outbound/cache/sheet.md:496) moves with F5.

## 6. Keep (data, not a switch; no bead)

- Build 139 switches confirmed left behind: the `sw!` macro and `VEC_OLD_UNION`/`VEC_OLD_ANTIJOIN`/`VEC_OLD_SELECT`
  (operators moves.tsv:587, :642, :651, :682, :734; brief.md:111 greps them); `VEC_STEP_TIME` (operators moves.tsv:588;
  execute moves.tsv:20; execute brief.md:84); `VEC_EMPTY_WHY` (operators moves.tsv:712); `VEC_NO_KNOWN` etc. were run-time
  ablation switches, the file-decided stop is now the injected `Stops` (operators api.txt:460); `RYO_X_FILLS` (language
  moves.tsv:50); `pair-diagnostics`, `VEC_PAIR_*`, `VEC_PAY_PREP` (screen moves.tsv:3, :44, :66, brief.md:74, :80; F14
  closes the remaining gaps); the whole-session replay and `TM_CHECK_SESSION=retained` (cache decision 1, cache
  sheet.md:496, :530); `RYO_PROBE_NO_SCREEN`/`RYO_PROBE_NO_WITNESSES` never reached build 139 (screen sheet.md:778).
- `EnabledRule.syntax: SyntaxGate`, `.rows: RowKeeping` (execute api.txt:67, :86-91): each rule's own property
  (build 139's `Program.accepted_only`, `Query.every_row`), set when rules load.
- `Rule.applicability: RuleApplicability`, `LintRequest.source_language: SourceLanguage`, `ParameterValue::Flag(FlagState)`
  (lint api.txt): what the rule or request says.
- `Corpus::{Given, Disk}` (lint) and `CorpusListing::{Listed, Walked}` (corpus api.txt): the request's files; both corpus
  adapters (`factory::ignore`, `factory::memory`) are injected as factories (sdk sheet.md:428-430).
- `MemoryBudget::{Bytes, Machine}` (lint): the budget value given to the `sysinfo` factory.
- `WalkRequest.{naming, notes, fields}` (`LanguageNaming`, `NoteRequest`, `FieldRequest`; language api.txt:154): per-file
  demand from the enabled rules and whether the request named the language.
- Language facts answered by the language: `ProjectUse`, `FillCompleteness`, `TextCarriage`, `Coverage`, `Recognition`,
  `SourceWords` (language api.txt:156-206).
- `ProjectPopulation::per_file -> ProjectReach`, `RequestProject`, `RequestFile` (project api.txt): computed from data.
- `ScreenTarget::{Claimed, Unclaimed}`, `FileLanguage` (screen, execute): whether a language claims the file.
- `Store::write` and `Store::write_retained` (store api.txt:116-117, M47): two methods for two table lifetimes, chosen at
  the seven sites build 139 uses `Table::retained`; the owner's rule is two methods for two cases.
- `Expansions`, `TreeCoverage` (relations api.txt:52-53, :137-142): per-language data.
- Operators' plan marks (`ExistsMark`, `ProbeMark`, `CountMark`, `Demand`, `EmptyWhen`): the planner's output; kernels
  and stops are injected (`RunService::new(K, T, I)`, api.txt:460; `KernelsService::with(OperatorName, kernel)` swaps one).
- The globset adapter's literal, prefix-range and scan choice (lint moves.tsv:144): decided inside one adapter by the
  patterns' shape, for every caller.
- `ryo_python::linked_with_settings(PythonParserSettings, I)` and `PythonTargetVersion` (languages/api.txt:49-62): the
  language's configuration handed to its constructor.
- `PAGER` (cli `output/pager.rs`, path-only, moves.tsv:37): the user's pager program at the edge, as git and gh read it.
- `RAYON_NUM_THREADS` (outbound/scheduler/sheet.md:373; `asymptote.toml:284`): set by the bench runner for the harness's
  rayon pool, a tool's process input; the engine's pool is sized by `WorkerCount` through `new`.
- The lint images' `--retain-findings` argument (benchmarks/sheet.md:102): a process argument the image maps to a cache
  adapter at its own edge (after F5).
- The cli's `DryRun`/`DryRunSwitch` (api.txt:204-209): private, and no command reads it at build 139 (only its test);
  if a command takes `--dry-run`, it picks a writer adapter (F9's pattern). It reads `QUIET` today (F8).
