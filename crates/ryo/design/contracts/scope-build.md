PROCEED
BEADS: ryo-fmx3.1.13.23.5.1 ryo-fmx3.1.13.23.5.2 ryo-fmx3.1.13.23.5.3 ryo-fmx3.1.13.23.5.4 ryo-fmx3.1.13.23.5.5 ryo-fmx3.1.13.23.5.6 ryo-fmx3.1.13.23.5.7 ryo-fmx3.1.13.23.5.8 ryo-fmx3.1.13.23.5.9 ryo-fmx3.1.13.23.5.10 ryo-fmx3.1.13.23.5.11 ryo-fmx3.1.13.23.5.12 ryo-fmx3.1.13.23.5.13 ryo-fmx3.1.13.23.5.14 ryo-fmx3.1.13.23.5.15 ryo-fmx3.1.13.23.5.16 ryo-fmx3.1.13.23.5.17 ryo-fmx3.1.13.23.5.18 ryo-fmx3.1.13.23.5.19 ryo-fmx3.1.13.23.5.20 ryo-fmx3.1.13.23.5.21 ryo-fmx3.1.13.23.5.22 ryo-fmx3.1.13.23.5.23 ryo-fmx3.1.13.23.5.24 ryo-fmx3.1.13.23.5.25 ryo-fmx3.1.13.23.5.26 ryo-fmx3.1.13.23.5.27 ryo-fmx3.1.13.23.5.28 ryo-fmx3.1.13.23.5.29

# Scope: build the new Ryo tree to the agreed contracts (epic ryo-fmx3.1.13.23.5, rip and replace)

C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts. How to run it: C/BUILD.md. The first two lines are
read by the launch guard: the verdict, and every bead of the build. The scope review is `C/scope-review-build.json`.

## 1. Should it happen

Yes. The owner: rip and replace to the agreed contracts, no incremental migration; the sheet validates, the work order
instructs. Every crate has its work order (`brief.md`), moves, tests and listing. The listings compile together as stubs
(`C/checks/stub-workspace.py`: 32 packages, 31 crates and the probe, 0 errors, 0 warnings). The trial build of
domain/operators against those stubs found 24 work-order fixes; each is applied, and the pattern sweep closed the same
classes in every crate. The build starts when the owner lifts the build-139 freeze.

## 2. The design

One branch, `claude/ryo-tree` from 2a207464c:

1. Bead .1 makes it, merges main's 5 newer commits, pins the Tastemaker product to build 139's Ryo (bead .29, folded
   into .1), copies the Tastemaker assets in and lands the rewritten `crates/ryo/tastemaker.toml`.
2. Bead .2 fixes the 4 tests failing at build 139.
3. 24 crate builders (beads .3 to .25 and .28: 23 crates, the nine languages counted as one, and benchmarks), five at a
   time, each in `/workspaces/ryo-build/<crate>` on `claude/ryo-tree-<crate>`, against generated stubs of every other
   listing, finish on the BUILDER half of their DONE WHEN.
4. One integrator (bead .26) joins them layer by layer and runs every crate's INTEGRATOR half per layer.
5. One gate (bead .27) against build 139, then one squashed PR into `claude/tm-one-path` for the owner.

The scope adds no concept of its own beyond the crates' sheets: every concept, contract and file below is a sheet's, and
each crate's contract was reviewed against REVIEW-CHECKLIST.md (S8).

### Structure

Before: build 139, 2a207464c. After: `claude/ryo-tree`. Layers and roles are the import directions of
`checks/check-graph.py` and tm-entries.md section 1 (workspace members `crates/<layer>/*`). `-` deleted, `+` added, `>`
moved, `~` changed.

```text
crates/ryo/                                    crates/ryo/
- cli/                     (edge: ryo binary)    + crates/
- crates/                                        +   domain/        (nu-hex domain crates: values, concepts, no I/O)
-   benchmark/             > tools/benchmark     +     idiomatic-sh-ryo-measure     (the one Instruments trait + InstrumentsOff)
-   benchmark_contracts/   > tools/benchmark_contracts  idiomatic-sh-ryo-table      (Tables, StoreFactory, cells)
-   core/                  (deleted by .26)      +     idiomatic-sh-ryo-tree        (FileTree, Locate)
-   engine/                (one stray lock)      +     idiomatic-sh-ryo-symbols     (Dictionary, Intern)
-   execution/             (deleted by .26)      +     idiomatic-sh-ryo-relations   (the relation catalog)
-   execution_domain/      (deleted by .26)      +     idiomatic-sh-ryo-operators   (Prepare, Run, kernels)
-   executor/              (deleted by .26)      +     idiomatic-sh-ryo-ryoql       (Parse, Check)
-   language/              > outbound/..-language      idiomatic-sh-ryo-plan        (Lower, Passes, Partition)
-   matching/              (deleted by .26)      +     idiomatic-sh-ryo-programs    (Load, Bind)
-   query_language/        (deleted by .26)      +   outbound/      (ports' adapters)
-   relations/             > domain/..-relations +     idiomatic-sh-ryo-language    (LanguagePort, the author library)
-   sdk/                   > edges/..-sdk        +     idiomatic-sh-ryo-store       (Stores: the one Tables)
-   values/                (deleted by .26)      +     idiomatic-sh-ryo-cache       (CachePort: file, memory, discard)
- languages/{css,go,html,json,markdown,          +     idiomatic-sh-ryo-corpus      (CorpusPort: ignore, memory)
    python,rust,toml,typescript}                 +     idiomatic-sh-ryo-scheduler   (SchedulerPort, Spread, WorkersToStart)
             > crates/languages/idiomatic-sh-ryo-<language>  idiomatic-sh-ryo-profile (the real tools; no default build links it)
~ Cargo.toml   (members: written by .26)         +   application/   (use cases over domain + outbound)
~ tastemaker.toml, tastemaker.lock (bead .1)     +     idiomatic-sh-ryo-screen, -execute, -cross_file
                                                 +   inbound/       idiomatic-sh-ryo-lint (LintUseCase, RowsUseCase), -validate
                                                 +   edges/         idiomatic-sh-ryo (ryo + ryo-profile binaries), -sdk (lib ryo)
                                                 +   languages/     idiomatic-sh-ryo-{css,go,html,json,markdown,python,rust,toml,typescript}
                                                 + tastemaker/ (new spec/rule versions, bead .1)
                                                 + benchmarks/lint_images/ (from executor/benches)
tools/{install.py,lints}                         tools/{install.py,lints} + benchmark/ + benchmark_contracts/ + profile_tools/ (own workspace)
tastemaker/  (repo specs and rules)              tastemaker/ + the new versions of C/tm-assets/tastemaker (bead .1)
crates/tastemaker/ (product, path deps on        crates/tastemaker/ ~ Cargo.toml [patch.crates-io]: git rev 2a207464c (bead .1, .29)
  ../ryo/*)                                      crates/tastemaker/benchmarks/project/live/ ~ the replay image (benchmarks, .25)
                                                 crates/tastemaker/cli/tests/replay/scaffold.rs ~ copies build 139's crates/ryo (.2)
                                                 crates/tastemaker/asymptote.toml ~ inputs re-pointed (.26)
.github/workflows/release.yml (crates/ryo/cli)   ~ working-directory crates/ryo/crates/edges/idiomatic-sh-ryo (bead .26)
```

Each crate's own files (concept directories, `interface.rs`, `service.rs`, `types.rs`, `value.rs`) are its sheet's
section 5t and its moves.tsv; check-files.py holds them (D2).

### Interfaces and contracts

Every public item is a signature in its crate's listing: `C/domain/{measure,table,tree,symbols,relations,operators,`
`ryoql,plan,programs}/api.txt`, `C/application/{screen,execute,project}/api.txt`,
`C/outbound/{language,store,cache,corpus,scheduler,profile}/api.txt`, `C/inbound/{lint,validate}/api.txt`,
`C/edges/{sdk,cli}/api.txt` and `C/languages/api.txt` (benchmarks has none: sheet 5). Items that leave the public surface
are listed under each `# NO LONGER PUBLIC` (`-- SURFACE private`, written `pub(crate)` by the stub generator, so
E0603/E0446 and `private_interfaces` hold them). The cross-crate seams, as the listings write them:

```rust
/// domain/measure: the one tool contract; every measured service takes it through `new`.
pub trait Instruments: Clone + Send + Sync { type Start; fn enter(&self, PointName) -> Self::Start; fn leave(&self, Self::Start, RowsIn, RowsOut); fn outcome(&self, PointName, OutcomeName); }
/// domain/measure: every tool off, so the product measures nothing.
pub struct InstrumentsOff; impl InstrumentsOff { pub const fn new() -> Self }
/// domain/table: the store seam, implemented once (outbound/store's `Stores`).
pub trait Tables { type Table: Clone; type Reader<'t>: TableRead + Copy; type Packed; .. }
/// domain/table: makes one store per worker.
pub trait StoreFactory: Sync { type Store: Tables; fn worker(&self, WorkerShare) -> Self::Store; }
/// outbound/scheduler: spreads numbered jobs over the workers.
pub trait SchedulerPort: Send + Sync + Debug { fn run(&self, &mut [Box<dyn FnMut(JobNumber) + Send + '_>], JobCount) -> Result<(), SchedulerError>; fn on_owner(&self, &mut (dyn FnMut() + Send)) -> Result<(), SchedulerError>; }
/// outbound/cache: reads and keeps what one run learned.
pub trait CachePort: Send + Sync { fn read(&self) -> Result<Kept, CacheError>; fn keep(&self, &Kept) -> Result<(), CacheError>; }
/// outbound/corpus: the files a request covers (read, observe_entry and observed beside inventory).
pub trait CorpusPort: Send + Sync { fn inventory(&self, CorpusListing) -> Result<CorpusInventory, CorpusError>; }
/// outbound/language: the linked languages.
pub trait LanguagePort: Send + Sync { fn connections(&self) -> &[LanguageConnection]; fn kind_vocabularies(&self) -> KindVocabularies; fn linked(&self) -> LinkedNames; }
/// domain/programs: loads a call's rules once.
pub trait Load: Send + Sync { fn load(&self, LoadRequest<'_>) -> LoadedRules; }
/// domain/programs: binds the loaded rules to one worker.
pub trait Bind: Send + Sync { fn bind(&self, &Programs, BindRequest<'_>, &mut impl Intern) -> BoundPrograms; }
/// domain/operators: runs one plan step on one file.
pub trait Run<S: Tables>: Sync { fn run(&self, &PreparedProgram, PlanNodeId, &mut FileBuffers<S>, &mut impl PlanInputs<S>, &mut impl Resources) -> Result<(), OperatorFault>; }
/// application/execute: shares a call's inputs and opens a worker's scratch.
pub trait ScanWorkers { type Store; type Shared<'p>; fn share<'p>(&self, ScanInputs<'p>) -> Self::Shared<'p>; fn open<'s, 'p>(&self, &'s Self::Shared<'p>, WorkerShare) -> ScanScratch<'s, Self::Store>; }
/// application/execute: scans one file.
pub trait ScanUseCase: ScanWorkers + Send + Sync { fn scan<X: CrossFileSink<Self::Store>>(&self, ScanFile<'_>, &mut ScanScratch<'_, Self::Store>, &mut FileAnswers<Self::Store>, &mut X) -> Result<ScanCounters, ScanError>; }
/// application/screen: decides which rules can find anything in a file.
pub trait ScreenUseCase: Send + Sync { fn contents<F: ScreenFile>(..); fn checks<F: ScreenFile>(..); }
/// application/project: runs the rules that look across files.
pub trait CrossFileUseCase: Send + Sync { fn cross_file<P: ProjectTables + ?Sized>(&self, CrossFileRun<'_, P>, Handovers<Self::Store>) -> Result<CrossFileAnswers, ..>; }
/// inbound/lint: one report or refusal per request.
pub trait LintUseCase: Send + Sync { fn lint(&self, Vec<LintRequest>) -> Vec<Result<LintReport, LintError>>; }
/// inbound/lint: one query run's rows.
pub trait RowsUseCase: Send + Sync { fn rows(&self, RunRequest) -> Result<RunReport, LintError>; }
/// inbound/lint: the kept run, injected.
pub trait KeptRunPort: Send + Sync { fn lookup(&self, &ScopeInputs) -> ScopeLookup<'_>; fn keep(&self, KeptRound); }
/// inbound/lint: the session report, injected.
pub trait SessionReportPort: Send + Sync { fn round(&self, &RoundTally); }
/// inbound/validate: says whether one query is valid.
pub trait ValidateUseCase: Send + Sync { fn validate(&self, ValidateRequest) -> Result<ValidateReport, ValidateError>; }
/// edges/sdk: plain entry functions (DECISIONS.md 20.9), no traits.
impl Linter { pub fn new<C: KeptRunPort + 'static>(Languages, WorkerPool, C) -> Self; pub fn instrumented<C: KeptRunPort + 'static, K: Instruments, R: SessionReportPort + 'static>(Languages, WorkerPool, C, K, R) -> Self; pub fn lint(&self, Vec<LintRequest>) -> Vec<Result<LintReport, LintError>>; }
/// edges/sdk: the kept-run adapters.
pub fn ryo::linter::cache::{off() -> impl KeptRunPort, at(PathBuf) -> impl KeptRunPort};
/// edges/sdk: the session-report adapters.
pub fn ryo::linter::report::{off() -> impl SessionReportPort, check_session_line() -> CheckSessionLineAdapter};
/// edges/sdk: one query run.
pub fn ryo::query::run(Languages, &WorkerPool, MemoryBudget, RunRequest) -> Result<RunReport, RunError>;
/// edges/sdk: one query validated.
pub fn ryo::query::validate(&Languages, ValidateRequest) -> Result<ValidateReport, ValidateError>;
// Gone from the SDK (owner: "crate? delete both."): ryo::query::describe, ryo::operator::{list, describe},
// ryo::relation::{list, describe}.
// edges/cli: two binaries, `ryo` (InstrumentsOff, links no ryo_profile code) and `ryo-profile` (InstrumentsOnAdapter,
// or the one adapter `--tool <name>` names).
```

`CachePort` has no `keeps` (outbound/cache/api.txt:118). The wire formats are unchanged: findings, the `--format json`
rows, `CHECK_SESSION live` keys, the lint images' process contract. Build 139's clock keys move to
`InstrumentsRunCountersAdapter`'s own `CHECK_SESSION clocks` line (measuring images only).

### Logical flow and primitives

Path (b) of dataflow.md section 3, a lint call through the SDK. Path (a), `ryo query run`, is section 2: the command
line composes lint and calls `RowsUseCase::rows`. Path (c), section 4, is Tastemaker's calls, which in this build only the
replay image makes.

1. Edge (factory calls, composition): the host builds `WorkerPool` (`WorkerPool::from(Workers)` or
   `::over(rayon_over(..))`, scheduler factory), the cache adapter (`cache::at`, lint's kept-run factory over cache's
   `factory::file`), `Languages` (each language's `linked` factory); `Linter::new` composes every port and use case once
   (SDK entry; reuses build 139's composition, sheet 5r).
2. Inbound use case: `LintUseCase::lint(Vec<LintRequest>)` (inbound/lint).
3. Outbound ports: `CorpusPort::inventory` (corpus adapter), `KeptRunPort::lookup` over `CachePort::read` (cache
   adapter), `LanguagePort::kind_vocabularies` (language adapter).
4. Domain use cases through lint's `LoadPort`: `Load::load` (programs) over `Parse`/`Check` (ryoql) and `Lower` (plan).
5. Application use case, per worker: `SchedulerPort::run` spreads jobs (scheduler port); each job's `ScanWorkers::open`
   (execute) takes a store from `StoreFactory::worker` (store adapter of the table seam), seeds `Dictionary` (symbols
   value), binds (`Bind::bind`, programs) and prepares screens (`PrepareScreensUseCase`, screen).
6. Per file: `CorpusPort::read`, `WalkEngine`/`NumberedReader::visit` (language port, language crate adapters),
   `ScreenUseCase::contents`, `FactSource::fill` into `Tables::write`, `ScreenUseCase::checks`, `Run::run` (operators
   domain concept, kernels collection) per step; cross-file rows to `CrossFileSink` packed by `Tables::pack` (named
   point).
7. Application use case: `CrossFileUseCase::cross_file` (project) over the hand-overs.
8. Outbound: `KeptRunPort::keep` writes the cache; `SessionReportPort::round` reports (off in the product); findings
   decoded once and returned as `LintReport` plain data (lint value) to the edge.

Every measured service also holds the `Instruments` kit it was given at step 1 (`InstrumentsOff` by default).

### One path: what moves, what is deleted (S4)

Everything kept is a move (each crate's moves.tsv; coverage.py: all 13,719 tip files under crates/ryo claimed, 0
failures).

- **Deleted by bead .26 as the domain layer joins**: build 139's `crates/ryo/crates/{core, execution, execution_domain,
  executor, matching, query_language, values}` with their workspace members, and the stray `crates/ryo/crates/engine`
  lock. Every build-139 member leaves `members` at that join. `describe` is never built (owner: "crate? delete both.").
- **The other build-139 folders** (`cli`, `crates/{benchmark, benchmark_contracts, language, relations, sdk}`,
  `languages/*`) leave in their builders' branches (`git mv` of their moves rows; left-behind rows removed by the same
  builder), and the `git ls-files` check of BUILD.md section 3 prints 0 before the gate.
- **Nothing old is kept for Tastemaker's code or its scaffold test**: the product resolves build 139's Ryo from git rev
  2a207464c (the pin), and the scaffold test copies build 139's `crates/ryo` from `git archive 2a207464c` (.2), neither
  from the tree.
- **No second engine, lowering, store, cache, scheduler or SDK path remains**: each concept has one crate, and each
  brief's DONE WHEN greps the old names out (`ryo_executor|ryo_core|ryo_values|..`).

### Tastemaker in this build (S2b)

- **The product stays on build 139's Ryo** (owner: "huh? tm needs to be on old ryo no?"): bead .1 (with .29 folded in)
  rewrites `crates/tastemaker/Cargo.toml`'s `[patch.crates-io]` (lines 249-262 at 2a207464c) to
  `{ git = "https://github.com/idiomatic-sh/idiomatic", rev = "2a207464cebad3f30235abc5c9276de4bc6a1e9e" }` per
  package, so Tastemaker builds and runs unchanged while `crates/ryo` is replaced; moving it onto the new SDK is a later
  step after the gate. The tree-built `tm` of every `tm check` line is this pinned build: it only reads files.
- **The shared Tastemaker assets** (`C/tm-assets/tastemaker`: domain 0.1.0, nu-hex 0.4.0, concept 0.2.0,
  no-public-options 0.3.0, static-domain-interfaces, test-only-features, ..; and `C/tm-assets/crates/ryo/tastemaker`:
  language 0.5.0 and its rules) are copied by bead .1 into `tastemaker/` and `crates/ryo/tastemaker/`, and .1 lands the
  rewritten `crates/ryo/tastemaker.toml` and lock (moved from edges/cli moves.tsv:272-273), so every builder's branch
  carries the entries.
- **The gate's Tastemaker cells and G5 on `tm`** come from the benchmark's replay image
  (`crates/tastemaker/benchmarks/project/live`, benchmarks' moves rows, DECISIONS.md 23.1): Tastemaker's captured calls
  replayed as SDK `lint` calls through the new SDK, linking no Tastemaker product code. The product's own `tm check`
  cells (keeper-live, warm, one edit, store) are not run in this build (gate-outcome.md section 8.3: both arms would run
  build 139's Ryo, and the kept-cache cells need the product).
- **The scaffold test** (`crates/tastemaker/cli/tests/replay/scaffold.rs:143`, `:189-204`) copies the live `crates/ryo`
  and runs `cargo check -p idiomatic-sh-ryo-zz` in the copy; bead .2 makes it copy build 139's `crates/ryo`
  (`git archive 2a207464c crates/ryo`, the pin's rev), so it stays green after .26 (BUILD.md section 1). The product's
  test suite, this test among them, runs in .26's per-layer check and in .27.
- **`crates/tastemaker/asymptote.toml`**: lines 178, 187, 196, 213 name `../ryo/crates` and `../ryo/languages` as
  inputs; .26 re-points them to the new tree (`../ryo/crates` stays, `../ryo/languages` goes; BUILD.md section 3).
- **`.github`**: bead .26 re-points `release.yml`'s `crates/ryo/cli`; `benchmarks.yml:83` and `check.yml:510, 519` name
  `crates/ryo/.asymptote/..`, which stays.

### Isolation (S5)

Replacing one implementation touches one crate folder, since every edge composes it by its listed factory:

- **The store**: `crates/ryo/crates/outbound/idiomatic-sh-ryo-store/**` and nothing else (as long as `Stores::new` and its
  `StoreFactory`/`Tables` impls keep their listed signatures). Build 139: the store is `executor`'s `finish::{Table,
  PoolBudget, take_col}` and `recycle::` with `FilledColumns` and `FactsPort` (store brief's grep), reached from the
  executor's check session, scan and project code, so a replacement edits the executor.
- **The cache**: `crates/ryo/crates/outbound/idiomatic-sh-ryo-cache/**`. Build 139: `executor`'s
  `check_session::replay::stored`, `stored_block`, the SDK's `Cache::Session` and `LintStorePort` (cache brief's grep):
  two crates.
- **The scheduler**: `crates/ryo/crates/outbound/idiomatic-sh-ryo-scheduler/**`. Build 139: `core`'s
  `outbound::scheduler`, the executor's `check_session::jobs`, `rayon` in the SDK and corpus (scheduler brief's grep):
  four places.

Adding the next concept, a tenth language: one crate `crates/ryo/crates/languages/idiomatic-sh-ryo-<language>/**`
(a member through `crates/languages/*`), its entry lines in `crates/ryo/tastemaker.toml` (the language spec 0.5.0),
and the command line's one generated list (its `Cargo.toml` dependency line read by `build.rs`, which writes
`linked()`); an SDK user adds it to the `Languages` it composes. Build 139: `crates/ryo/languages/<language>/**`,
`tastemaker.toml`, the command line's `Cargo.toml` and four generated lists (`linked`, `linked_connections`,
`linked_sdk`, `skipped`; edges/cli moves.tsv:26). Both lists are no longer than build 139's for the same area; the
replace lists are one folder where build 139's are two to four.

### Behaviour (BDD)

The moved behaviour is unchanged for users; these scenarios are what the change adds, changes or removes, each mapped
to its tests.tsv row or check:

```gherkin
Scenario: ryo-profile measures a query run (new)
  Given a two-file corpus
  When I run `ryo-profile query run` over it, and again with `--tool clock`
  Then its output is the `ryo query run` output, followed by METER rows of `sdk.linter.*` and the engine crates' points
  # edges/cli/tests.tsv:155 ryo_profile_binary_prints_meter_rows

Scenario: the ryo binary links no profiling code (new)
  When I inspect the release `ryo` binary
  Then it holds no `ryo_profile` symbol and `ryo --tool` is refused as an unknown flag
  # edges/cli/tests.tsv:156 ryo_binary_links_no_profile_code; gate G5, G6

Scenario: a host measures its own lint calls (new)
  Given `Linter::instrumented(languages, pool, cache::off(), RecordingInstruments::new(), report::off())`
  When it lints once
  Then the kit saw `sdk.linter.new` and `sdk.linter.lint` entered once each
  # edges/sdk/tests.tsv:71 sdk_enters_every_point (and :70 through the same constructor)

Scenario: the SDK does not list or describe relations and operators (deleted)
  Given a program that called `ryo::relation::list`, `ryo::operator::describe` or `ryo::query::describe`
  When it is built against the new SDK
  Then it does not compile: those items are gone; `ryo relation|operator list|describe` are gone from the command tree
  # edges/sdk: `cargo public-api` + `C/checks/listing-diff.py` (BUILDER half); edges/cli/tests.tsv:94 the_command_surface_is_the_one_checked_in

Scenario: build 139's clock keys come from the run counters line (changed)
  Given a measuring image (`vec_metered` with `RYO_INSTRUMENTS=run_counters`)
  When it lints a pack
  Then stderr holds one `CHECK_SESSION clocks` line with build 139's clock keys, beside the `CHECK_SESSION live` line
  And the readers (full.py, the profile ratchet, the Tastemaker bench) read each key by name from either line
  # outbound/profile/tests.tsv:12 run_counters_adapter_passes_tool_contract; benchmarks/tests.tsv:405 vec_prints_every_check_session_key
```

The moved part stays green on: findings identical on short-check.sh's 12 workloads and the identity receipts (gate);
every row of every tests.tsv by name (carried and restated rows, the INTEGRATOR halves); the old-to-new test names
through each tests.tsv row's source and destination; the four trunk reds of build 139 green after bead .2.

### Enforcement (S7)

The compiler (one crate per concept, `-D warnings`, `private_interfaces`/E0603/E0446 on SURFACE items), listing-diff.py,
and Tastemaker's internal-package-allowlist, domain 0.1.0, nu-hex 0.4.0, no-cell-copies and test-only-features, each
with planted violations (`tm-assets/proof/plants.txt`); these hold once bead .1 copies the assets. The BUILDER and
INTEGRATOR split is held by `checks/check-workorders.py` (a brief without both halves, or a BUILDER line needing tm,
cargo tree or bench, nm, the price, image, window or landing scripts, is printed).

A builder's touch scope (BUILD.md section 2) is held by reviewers and the integrator only. Why: each builder works in a
worktree of the whole repository, and no hook can tell one crate folder from another inside it (a hook sees an edit's
paths, not the bead's folder list); the leak review of each branch head compares its diff's paths with the brief's
moves.tsv before .26 merges it.

What the build already carries for the review's rows: every brief's DONE WHEN is split into BUILDER and INTEGRATOR (24
work orders); the INTEGRATOR halves and the PROFILE items' lines run in .26 per layer; `benchmark-collector profile
--by-crate` is built by .25; BUILD.md section 2 says how a builder's crate resolves its dependencies (its own
`[workspace]` root, absolute path dependencies on the generated stubs, build 139's lock), and .26 rewrites those
manifests when the crate joins (section 3); the .26 row's listing-diff takes two arguments; builds/27-gate.txt and
builds/29-pin-tastemaker.txt exist; the stub workspace is 32 packages in BUILD.md and stub-workspace.py; domain/measure's
DONE WHEN has no `every-tool-has-off`; gate-outcome.md's G6 is "the `ryo` binary links no ryo_profile code".

## 3. The build plan

| bead | step | done when |
|---|---|---|
| .1 (+ .29) | branch `claude/ryo-tree` from 2a207464c; merge main's 5 newer commits; pin Tastemaker's Ryo to git rev 2a207464c (.29); copy C/tm-assets in; land `crates/ryo/tastemaker.toml` and its lock (BUILD.md section 1) | the branch exists; `git log` shows the 5 merged; the workspace builds as before; `cargo tree -i idiomatic-sh-ryo-sdk` on Tastemaker names the git source; the tree-built `tm` builds; the copied assets validate (220 versions) |
| .2 | fix the 4 tests failing at build 139: `measure_corpus`; Ruff `engine_test::succeeds`, `schemas_test::succeeds`; Tastemaker `a_fresh_language_compiles_and_lacks_no_part`, which it also re-points to build 139's `crates/ryo` | `cargo test` on the four names passes; the scaffold test copies build 139's `crates/ryo` (`git archive 2a207464c crates/ryo`, the pin's rev) in place of the live tree (scaffold.rs:143, :189-204; BUILD.md section 1) |
| .3 to .25, .28 | one crate each (C/BUILD.md section 2 for the order and the dependency harness) | every command under the BUILDER half of its brief's DONE WHEN passes |
| .26 | join in layer order: domain; outbound and languages; application; inbound; edges; benchmarks; delete build 139's seven ownerless crates and `engine` at the domain join; rewrite each joined manifest; re-point `release.yml` | per layer: `RUSTFLAGS='-D warnings' cargo check` of the joined packages passes; `python3 C/checks/listing-diff.py <lib> <built>` prints nothing for each joined crate; every joined crate's INTEGRATOR half passes (the PROFILE lines once benchmarks has joined); from the first layer with an image, `/workspaces/ryo-poc-evidence/next/build/ports/short-check.sh <tree>` exits 0 (findings identical on its 12 workloads); per layer, `cargo test --manifest-path crates/tastemaker/Cargo.toml --workspace` passes, `a_fresh_language_compiles_and_lacks_no_part` among them; `crates/tastemaker/asymptote.toml`:178, 187, 196, 213 re-pointed to the new tree's paths; at the end BUILD.md section 3's `git ls-files` check prints 0 |
| .27 | the gate (builds/27-gate.txt) | every line of C/gate-outcome.md holds (findings identical; every bar cell within its floor of build 139, the Tastemaker cells from the replay image; G1 to G5, G5 per binary; G6 the `ryo` binary links no ryo_profile code); the Tastemaker product suite passes (`cargo test --manifest-path crates/tastemaker/Cargo.toml --workspace`, `a_fresh_language_compiles_and_lacks_no_part` among them); then the squashed PR is open |

## 4. Risks

- A work order that is wrong where the trial did not reach (it stopped after 2 of 7 parts of operators): the builder
  stops on that item, writes the fix in build-notes.md and carries on; the PM folds it in. The pattern sweep closed the
  classes the trial found in every crate.
- Derives: the sweep tagged 272 listing lines; a type it did not reach (a struct with fields outside operators' argument
  closure) may still lack a derive a caller needs; the stub compile passes, so no listed caller needs one today.
- The SIMPLER, ADAPTERS and FLAGS rulings changed measure, profile, the SDK constructor, lint, cache, screen, project, the
  command line and the scheduler's fakes; the stubs compile, but no builder has built against them yet.
- Build 139's clock keys come from `InstrumentsRunCountersAdapter`'s own `CHECK_SESSION clocks` line: the readers
  (full.py, the profile ratchet, the Tastemaker bench) read two lines where they read one (benchmarks brief, READERS).
- The pin needs github.com/idiomatic-sh/idiomatic to serve 2a207464c (cargo fetches the git source once): 2a207464c is
  on its branches (`origin/claude/tm-one-path`).
- The 24 builders share one machine: WIP cap 5, the build lock of each brief's commands.

## Decisions for the PM

None open: every decision this scope needs is recorded (C/DECISIONS.md; the SIMPLER, ADAPTERS and FLAGS rulings; the
owner's "huh? tm needs to be on old ryo no?"; .29 folded into .1).

## Not checked

- No crate is built yet beyond the trial; no DONE WHEN half has run.
- The 12-workload findings and the bar table are build 139's; nothing new is measured here.
- The replay image's Tastemaker cells have no nf139 floor yet (gate-outcome.md: taken the nf139 way before the gate).
- The product's own `tm check` cells (keeper-live, warm, one edit, store) are not run in this build (section 2,
  Tastemaker).

## Scope review

Verdict: PASS, round 4, by a fresh read-only reviewer (`scope-review-build.json`). At round 4 a row fails only for
something that does not build, a red test or check, or a wrong answer; everything else is a note for the builder.

| Row | Result | What holds |
|---|---|---|
| S1 | PASS | The owner's rip-and-replace ruling and his Tastemaker ruling are named; all 29 beads are on the BEADS line; .29 is folded into .1 here, in BUILD.md and in builds/29; the trunk stays frozen, so nothing overlaps. |
| S2 | PASS | The Structure tree, the Interfaces and contracts block and the Logical flow with each step's primitive are printed; every listing, sheet, moves.tsv and tests.tsv cited exists for all 24 crates; the seams match the listings. |
| S3 | PASS | The surface is signatures in each api.txt with NO LONGER PUBLIC and SURFACE private lines; `checks/stub-workspace.py` generates the 32 packages and `cargo check -p idiomatic-sh-ryo-probe` (which reaches all 32) under `-D warnings` gives 0 errors and 0 warnings. |
| S4 | PASS | The deletions, their owner (.26 at the domain join), the members and the `git ls-files` check (BUILD.md section 5, I6) are stated; the scaffold test copies `git archive 2a207464c crates/ryo`. |
| S5 | PASS | The replace lists for store, cache and scheduler are each one folder against two to four places at build 139; a tenth language is one crate, its tastemaker.toml lines and one generated list. |
| S6 | PASS | Each Gherkin scenario maps to a tests.tsv row that exists by name (edges/cli 155, 156, 94; edges/sdk 71; outbound/profile 12; benchmarks 405) or to a named check. |
| S7 | PASS | The compiler, listing-diff.py, the Tastemaker assets with planted violations and check-workorders.py (exit 0) hold the boundaries; the touch scope is reviewer-held, with the reason. |
| S8 | PASS | The scope adds no concept beyond the reviewed sheets, and says so. |
| S9 | PASS | The docs check is green: `checks/prose.py` exits 0, vale at error level is clean in the evidence folder and in the synced tree copy, and markdownlint-cli2 reports 0 issues; templates.py and every contract check exit 0. |
| S10 | PASS | Spot-checks hold at 2a207464c: scaffold.rs:143 copies the live `crates/ryo`; asymptote.toml 178, 187, 196, 213 name `../ryo/languages`; Cargo.toml 249-262 is the `[patch.crates-io]` table; `origin/claude/keep/build-139` resolves to 2a207464c. |

The review's notes for the builders, fixed in the first commit that touches each page:

- Section numbers of BUILD.md: the pin, the asset copy and the scaffold re-point are BUILD.md section 3, steps 1 and
  2 (cited here and in builds/1, 2 and 29 as section 1); the builder harness is section 3, step 3 (cited as section 2 here
  and in builds/3 to 25 and 28); the touch scope is section 7; the integration and its `git ls-files` check are section
  3, step 4 and section 5, I6 (cited as section 3); the gate is section 3, step 5 (cited as section 4 in builds/27).
- dataflow.md's paths are sections 7.1 (a), 7.2 (b) and 7.3 (c), not sections 2, 3 and 4.
- `CachePort::keeps` is marked not built at outbound/cache/api.txt:104, not :118.
- The two `crates/ryo/tastemaker.toml` and lock rows live in BUILD.md section 3, step 1.4, not edges/cli moves.tsv:272-273.
- coverage.py reads 13,725 tip files with 0 failures, not 13,719.
- edges/sdk/tests.tsv:70 is `fewer_files_than_workers_open_each_store_with_the_active_count`; keep `:70` in the
  `Linter::instrumented` scenario only if that test goes through the same constructor.
- Bead .1 also carries BUILD.md section 3, step 1.5 (vale and markdownlint in `tools/install.py`, the docs and contracts
  groups in `crates/ryo/asymptote.toml`); add it to the .1 row of the plan.
- Branches: BUILD.md integrates on `claude/ryo-tree-integration` with one stacked PR per crate and opens that branch into
  `claude/tm-one-path`; align section 2 items 4 and 5 and the .26 and .27 rows with it.
- BUILD.md section 3: steps 4 (INTEGRATE) and 5 (GATE) are indented as items of step 3; outdent them.
- The pin's rev stays fetchable through `origin/claude/keep/build-139`; the Risks line can name that branch.

VERDICT: PASS
