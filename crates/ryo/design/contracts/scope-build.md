PROCEED
BEADS: ryo-fmx3.1.13.23.5.1 ryo-fmx3.1.13.23.5.2 ryo-fmx3.1.13.23.5.3 ryo-fmx3.1.13.23.5.4 ryo-fmx3.1.13.23.5.5 ryo-fmx3.1.13.23.5.6 ryo-fmx3.1.13.23.5.7 ryo-fmx3.1.13.23.5.8 ryo-fmx3.1.13.23.5.9 ryo-fmx3.1.13.23.5.10 ryo-fmx3.1.13.23.5.11 ryo-fmx3.1.13.23.5.12 ryo-fmx3.1.13.23.5.13 ryo-fmx3.1.13.23.5.14 ryo-fmx3.1.13.23.5.15 ryo-fmx3.1.13.23.5.16 ryo-fmx3.1.13.23.5.17 ryo-fmx3.1.13.23.5.18 ryo-fmx3.1.13.23.5.19 ryo-fmx3.1.13.23.5.20 ryo-fmx3.1.13.23.5.21 ryo-fmx3.1.13.23.5.22 ryo-fmx3.1.13.23.5.23 ryo-fmx3.1.13.23.5.24 ryo-fmx3.1.13.23.5.25 ryo-fmx3.1.13.23.5.26 ryo-fmx3.1.13.23.5.27 ryo-fmx3.1.13.23.5.28 ryo-fmx3.1.13.23.5.29

# Scope: build the new Ryo tree to the agreed contracts (epic ryo-fmx3.1.13.23.5, rip and replace)

C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts. How to run it: C/BUILD.md. [new: HANDOFF 29 Nov]
[changed: SCOPE-R1 29 Nov: round 1 failed S2, S4, S5, S6, S9 (C/scope-review-build.json); every failing row and note is fixed
below, with the PM's decisions; the owner, 29 Nov, on Tastemaker: "huh? tm needs to be on old ryo no?". The map of fixes is at
the end of section 2.]
[changed: SCOPE-R2 29 Nov: round 2 failed S9 only ("Scope review (round 2)" below); its fix and the 5 notes are applied:
the scaffold test is .2's, the Tastemaker product suite is in .26 and .27, .26 owns `crates/tastemaker/asymptote.toml`'s
inputs, risk 6 dropped. The map is at the end of section 2.]

## 1. Should it happen

Yes. The owner (28 Nov): rip and replace to the agreed contracts, no incremental migration; the sheet validates, the work
order instructs. Every crate has its work order (`brief.md`), moves, tests and listing; the listings compile together as
stubs (C/stub-compile.md, re-run in this pass and recorded there: 32 packages, 0 errors, 0 warnings); the trial on
domain/operators (C/domain/operators/trial.md) built against those stubs and its 24 fixes are applied and swept
(C/trial-sweep.md). Starts when the owner lifts the build-139 freeze.

## 2. The design

One branch, `claude/ryo-tree` from 2a207464c. Bead .1 makes it, merges main's 5 newer commits, pins the Tastemaker product to
build 139's Ryo (bead .29, folded into .1), copies the Tastemaker assets in and lands the rewritten `crates/ryo/tastemaker.toml`;
bead .2 fixes the 4 tests failing at build 139. Then 24 crate builders (beads .3 to .25 and .28: 23 crates, the nine languages
counted as one, and benchmarks), five at a time, each in `/workspaces/ryo-build/<crate>` on `claude/ryo-tree-<crate>`, against
generated stubs of every other listing, finishing on the BUILDER half of their DONE WHEN. One integrator (bead .26) joins them
layer by layer and runs every crate's INTEGRATOR half per layer. One gate (bead .27) against build 139, then one squashed PR into
`claude/tm-one-path` for the owner. The scope adds no concept of its own beyond the crates' sheets: every concept, contract and
file below is a reviewed sheet's (REVIEW-CHECKLIST.md; review.md and recheck/ per crate) (S8).

### Structure (before: build 139, 2a207464c; after: claude/ryo-tree)
Layers and roles are PLAN.md section 4 and tm-entries.md section 1 (workspace members `crates/<layer>/*`). `-` deleted,
`+` added, `>` moved, `~` changed.
```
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
[changed: SCOPE-R2 29 Nov: `+ tastemaker/` and `+ benchmarks/lint_images/` moved to the after column; the scaffold test and
asymptote.toml rows added]
Each crate's own files (concept dirs, `interface.rs`, `service.rs`, `types.rs`, `value.rs`) are its sheet's section 5t and
moves.tsv; check-files.py holds them (D2).

### Interfaces and contracts
Every public item is a signature in its crate's listing: C/domain/{measure,table,tree,symbols,relations,operators,ryoql,plan,
programs}/api.txt, C/application/{screen,execute,project}/api.txt, C/outbound/{language,store,cache,corpus,scheduler,profile}/api.txt,
C/inbound/{lint,validate}/api.txt, C/edges/{sdk,cli}/api.txt, C/languages/api.txt (benchmarks has none: sheet 5). Items no
longer public are listed under each `# NO LONGER PUBLIC` (`-- SURFACE private`, written `pub(crate)` by the stub generator, so
E0603/E0446 and `private_interfaces` hold them). The cross-crate seams, as the listings write them:
```rust
// domain/measure: the one tool contract (SIMPLER 29 Nov); every measured service takes I through `new`
pub trait Instruments: Clone + Send + Sync { type Start;
    fn enter(&self, PointName) -> Self::Start; fn leave(&self, Self::Start, RowsIn, RowsOut); fn outcome(&self, PointName, OutcomeName); }
pub struct InstrumentsOff; impl InstrumentsOff { pub const fn new() -> Self }
// domain/table: the store seam (implemented once, outbound/store's Stores)
pub trait Tables { type Table: Clone; type Reader<'t>: TableRead + Copy; type Packed; .. }
pub trait StoreFactory: Sync { type Store: Tables; fn worker(&self, WorkerShare) -> Self::Store; }
// outbound ports
pub trait SchedulerPort: Send + Sync + Debug {
    fn run(&self, &mut [Box<dyn FnMut(JobNumber) + Send + '_>], JobCount) -> Result<(), SchedulerError>;
    fn on_owner(&self, &mut (dyn FnMut() + Send)) -> Result<(), SchedulerError>; }
pub trait CachePort: Send + Sync { fn read(&self) -> Result<Kept, CacheError>; fn keep(&self, &Kept) -> Result<(), CacheError>; }
pub trait CorpusPort: Send + Sync { fn inventory(&self, CorpusListing) -> Result<CorpusInventory, CorpusError>; /* read, observe_entry, observed */ }
pub trait LanguagePort: Send + Sync { fn connections(&self) -> &[LanguageConnection]; fn kind_vocabularies(&self) -> KindVocabularies; fn linked(&self) -> LinkedNames; }
// domain use cases
pub trait Load: Send + Sync { fn load(&self, LoadRequest<'_>) -> LoadedRules; }
pub trait Bind: Send + Sync { fn bind(&self, &Programs, BindRequest<'_>, &mut impl Intern) -> BoundPrograms; }
pub trait Run<S: Tables>: Sync { fn run(&self, &PreparedProgram, PlanNodeId, &mut FileBuffers<S>, &mut impl PlanInputs<S>, &mut impl Resources) -> Result<(), OperatorFault>; }
// application use cases
pub trait ScanWorkers { type Store; type Shared<'p>; fn share<'p>(&self, ScanInputs<'p>) -> Self::Shared<'p>;
    fn open<'s, 'p>(&self, &'s Self::Shared<'p>, WorkerShare) -> ScanScratch<'s, Self::Store>; }
pub trait ScanUseCase: ScanWorkers + Send + Sync { fn scan<X: CrossFileSink<Self::Store>>(&self, ScanFile<'_>, &mut ScanScratch<'_, Self::Store>, &mut FileAnswers<Self::Store>, &mut X) -> Result<ScanCounters, ScanError>; }
pub trait ScreenUseCase: Send + Sync { fn contents<F: ScreenFile>(..); fn checks<F: ScreenFile>(..); }
pub trait CrossFileUseCase: Send + Sync { fn cross_file<P: ProjectTables + ?Sized>(&self, CrossFileRun<'_, P>, Handovers<Self::Store>) -> Result<CrossFileAnswers, ..>; }
// inbound use cases and their injected ports
pub trait LintUseCase: Send + Sync { fn lint(&self, Vec<LintRequest>) -> Vec<Result<LintReport, LintError>>; }
pub trait RowsUseCase: Send + Sync { fn rows(&self, RunRequest) -> Result<RunReport, LintError>; }
pub trait KeptRunPort: Send + Sync { fn lookup(&self, &ScopeInputs) -> ScopeLookup<'_>; fn keep(&self, KeptRound); }
pub trait SessionReportPort: Send + Sync { fn round(&self, &RoundTally); }
pub trait ValidateUseCase: Send + Sync { fn validate(&self, ValidateRequest) -> Result<ValidateReport, ValidateError>; }
// edges/sdk: plain entry functions (DECISIONS.md 20.9), no traits
impl Linter { pub fn new<C: KeptRunPort + 'static>(Languages, WorkerPool, C) -> Self;
    pub fn instrumented<C: KeptRunPort + 'static, K: Instruments, R: SessionReportPort + 'static>(Languages, WorkerPool, C, K, R) -> Self;
    pub fn lint(&self, Vec<LintRequest>) -> Vec<Result<LintReport, LintError>>; }
pub fn ryo::linter::cache::{off() -> impl KeptRunPort, at(PathBuf) -> impl KeptRunPort};
pub fn ryo::linter::report::{off() -> impl SessionReportPort, check_session_line() -> CheckSessionLineAdapter};
pub fn ryo::query::run(Languages, &WorkerPool, MemoryBudget, RunRequest) -> Result<RunReport, RunError>;
pub fn ryo::query::validate(&Languages, ValidateRequest) -> Result<ValidateReport, ValidateError>;
// removed from the SDK ("crate? delete both."): ryo::query::describe, ryo::operator::{list, describe}, ryo::relation::{list, describe}
// edges/cli: two binaries, `ryo` (InstrumentsOff, links no ryo_profile code) and `ryo-profile` (InstrumentsOnAdapter or `--tool <name>`) [changed: ON-ADAPTER 29 Nov: owner "simplify it": was `InstrumentsOnService`, an application service over nine adapters]
```
[changed: SCOPE-R2 29 Nov: `CachePort::keeps` dropped, outbound/cache/api.txt:118 removes it (FLAGS 29 Nov F4)]
The wire formats are unchanged: findings, the `--format json` rows, `CHECK_SESSION live` keys, the lint images' process
contract; build 139's clock keys move to `InstrumentsRunCountersAdapter`' own `CHECK_SESSION clocks` line (measuring images only).

### Logical flow and primitives
Path (b) of dataflow.md section 3, a lint call through the SDK (path (a), `ryo query run`, is section 2: the command line
composes lint and calls `RowsUseCase::rows`; path (c), section 4, is Tastemaker's calls, which in this build only the replay
image makes):
1. Edge (factory calls, composition): the host builds `WorkerPool` (`WorkerPool::from(Workers)` or `::over(rayon_over(..))`,
   scheduler factory), the cache adapter (`cache::at`, lint's kept-run factory over cache's `factory::file`), `Languages`
   (each language's `linked` factory); `Linter::new` composes every port and use case once (sdk entry; reuses build 139's
   composition, sheet 5r).
2. Inbound use case: `LintUseCase::lint(Vec<LintRequest>)` (inbound/lint).
3. Outbound ports: `CorpusPort::inventory` (corpus adapter), `KeptRunPort::lookup` over `CachePort::read` (cache adapter),
   `LanguagePort::kind_vocabularies` (language adapter).
4. Domain use cases through lint's `LoadPort`: `Load::load` (programs) over `Parse`/`Check` (ryoql) and `Lower` (plan).
5. Application use case, per worker: `SchedulerPort::run` spreads jobs (scheduler port); each job `ScanWorkers::open` (execute)
   takes a store from `StoreFactory::worker` (store adapter of the table seam), seeds `Dictionary` (symbols value), binds
   (`Bind::bind`, programs) and prepares screens (`PrepareScreensUseCase`, screen).
6. Per file: `CorpusPort::read`, `WalkEngine`/`NumberedReader::visit` (language port, language crate adapters),
   `ScreenUseCase::contents`, `FactSource::fill` into `Tables::write`, `ScreenUseCase::checks`, `Run::run` (operators domain
   concept, kernels collection) per step; cross-file rows to `CrossFileSink` packed by `Tables::pack` (named point).
7. Application use case: `CrossFileUseCase::cross_file` (project) over the hand-overs.
8. Outbound: `KeptRunPort::keep` writes the cache; `SessionReportPort::round` reports (Off in the product); findings decoded
   once and returned as `LintReport` plain data (lint value) to the edge.
Every measured service also holds the `Instruments` kit it was given at step 1 (`InstrumentsOff` by default).

### One path: what moves, what is deleted (S4)
Everything kept is a move (each crate's moves.tsv; coverage.py: all 13,719 tip files under crates/ryo claimed, 0 failures).
**Deleted by bead .26 as the domain layer joins**: build 139's `crates/ryo/crates/{core, execution, execution_domain, executor,
matching, query_language, values}` with their workspace members, and the stray `crates/ryo/crates/engine` lock; every build-139
member leaves `members` at that join; `describe` is never built (owner: "crate? delete both."). The other build-139 folders
(`cli`, `crates/{benchmark, benchmark_contracts, language, relations, sdk}`, `languages/*`) leave in their builders' branches
(`git mv` of their moves rows; left-behind rows removed by the same builder) and the `git ls-files` check of BUILD.md section 3
prints 0 before the gate. Nothing old is kept for Tastemaker's code or its scaffold test: the product resolves build 139's Ryo from git rev
2a207464c (the pin), and the scaffold test copies build 139's `crates/ryo` from `git archive 2a207464c` (.2), neither from
the tree [changed: SCOPE-R2 29 Nov: the scaffold test named]. No second engine, lowering, store, cache, scheduler or SDK path remains: each concept has one crate,
and each brief's DONE WHEN greps the old names out (`ryo_executor|ryo_core|ryo_values|..`).

### Tastemaker in this build (S2b)
- **The product stays on build 139's Ryo** (owner, 29 Nov: "huh? tm needs to be on old ryo no?"): bead .1 (with .29 folded in)
  rewrites `crates/tastemaker/Cargo.toml`'s `[patch.crates-io]` (lines 249-262 at 2a207464c) to
  `{ git = "https://github.com/idiomatic-sh/idiomatic", rev = "2a207464cebad3f30235abc5c9276de4bc6a1e9e" }` per package, so
  Tastemaker builds and runs unchanged while `crates/ryo` is replaced; moving it onto the new SDK is a later step after the
  gate. The tree-built `tm` of every `tm check` line is this pinned build: it only reads files.
- **The shared Tastemaker assets** (C/tm-assets/tastemaker: domain 0.1.0, nu-hex 0.4.0, concept 0.2.0, no-public-options 0.3.0,
  static-domain-interfaces, test-only-features, ..; and C/tm-assets/crates/ryo/tastemaker: language 0.5.0 and its rules) are
  copied by bead .1 into `tastemaker/` and `crates/ryo/tastemaker/`, and .1 lands the rewritten `crates/ryo/tastemaker.toml`
  and lock (moved from edges/cli moves.tsv:272-273), so every builder's branch carries the entries.
- **The gate's Tastemaker cells and G5 on `tm`** come from the benchmark's replay image
  (`crates/tastemaker/benchmarks/project/live`, now benchmarks' moves rows, DECISIONS.md 23.1): Tastemaker's captured calls
  replayed as SDK `lint` calls through the NEW SDK, linking no Tastemaker product code. The product's own `tm check` cells
  (keeper-live, warm, one edit, store) are not run in this build (gate-outcome.md, "The Tastemaker check row": both arms would
  run build 139's Ryo, and the kept-cache cells need the product).
- **The scaffold test** [new: SCOPE-R2 29 Nov] (`crates/tastemaker/cli/tests/replay/scaffold.rs:143`, `:189-204`) copied
  the live `crates/ryo` and ran `cargo check -p idiomatic-sh-ryo-zz` in the copy; bead .2 makes it copy build 139's
  `crates/ryo` (`git archive 2a207464c crates/ryo`, the pin's rev), so it stays green after .26 (BUILD.md section 1). The
  product's test suite, this test among them, runs in .26's per-layer check and in .27.
- **`crates/tastemaker/asymptote.toml`** [new: SCOPE-R2 29 Nov]: lines 178, 187, 196, 213 name `../ryo/crates` and
  `../ryo/languages` as inputs; .26 re-points them to the new tree (`../ryo/crates` stays, `../ryo/languages` goes; BUILD.md
  section 3).
- **`.github`**: bead .26 re-points `release.yml`'s `crates/ryo/cli`; `benchmarks.yml:83` and `check.yml:510, 519` name
  `crates/ryo/.asymptote/..`, which stays.

### Isolation (S5)
Replacing one implementation touches one crate folder, since every edge composes it by its listed factory:
- **The store**: `crates/ryo/crates/outbound/idiomatic-sh-ryo-store/**` and nothing else (as long as `Stores::new` and its
  `StoreFactory`/`Tables` impls keep their listed signatures). Build 139: the store was `executor`'s `finish::{Table,
  PoolBudget, take_col}` and `recycle::` with `FilledColumns` and `FactsPort` (store brief's grep), reached from the executor's
  check session, scan and project code, so a replacement edited the executor.
- **The cache**: `crates/ryo/crates/outbound/idiomatic-sh-ryo-cache/**`. Build 139: `executor`'s
  `check_session::replay::stored`, `stored_block`, the SDK's `Cache::Session` and `LintStorePort` (cache brief's grep): two
  crates.
- **The scheduler**: `crates/ryo/crates/outbound/idiomatic-sh-ryo-scheduler/**`. Build 139: `core`'s `outbound::scheduler`,
  the executor's `check_session::jobs`, `rayon` in the SDK and corpus (scheduler brief's grep): four places.
Adding the next concept, a tenth language: one crate `crates/ryo/crates/languages/idiomatic-sh-ryo-<language>/**` (already a
member through `crates/languages/*`), its entry lines in `crates/ryo/tastemaker.toml` (the language spec 0.5.0), and the
command line's one generated list (its `Cargo.toml` dependency line read by `build.rs`, which writes `linked()`); an SDK user
adds it to the `Languages` it composes. Build 139: `crates/ryo/languages/<language>/**`, `tastemaker.toml`, the command line's
`Cargo.toml` and four generated lists (`linked`, `linked_connections`, `linked_sdk`, `skipped`; edges/cli moves.tsv:26). Both
lists are no longer than build 139's for the same area; the replace lists are one folder where build 139's were two to four.

### Behaviour (BDD)
The moved behaviour is unchanged for users; these scenarios are what the change adds, changes or removes, each mapped to its
existing tests.tsv row:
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

Scenario: the SDK no longer lists or describes relations and operators (deleted)
  Given a program that called `ryo::relation::list`, `ryo::operator::describe` or `ryo::query::describe`
  When it is built against the new SDK
  Then it does not compile: those items are gone; `ryo relation|operator list|describe` are gone from the command tree
  # edges/sdk: `cargo public-api` + `C/checks/listing-diff.py` (BUILDER half); edges/cli/tests.tsv:94 the_command_surface_is_the_one_checked_in
  # [changed: SCOPE-R2 29 Nov: was the dropped rows sdk tests.tsv:45-56, 76-82 and cli tests.tsv:39-44, 57-62]

Scenario: build 139's clock keys come from the run counters line (changed)
  Given a measuring image (`vec_metered` with `RYO_INSTRUMENTS=run_counters`)
  When it lints a pack
  Then stderr holds one `CHECK_SESSION clocks` line with build 139's clock keys, beside the `CHECK_SESSION live` line
  And the readers (full.py, the profile ratchet, the Tastemaker bench) read each key by name from either line
  # outbound/profile/tests.tsv:12 run_counters_adapter_passes_tool_contract; benchmarks/tests.tsv:405 vec_prints_every_check_session_key
```
The moved part stays green on: findings identical on short-check.sh's 12 workloads and the identity receipts (gate); every
row of every tests.tsv by name (carried and restated rows, the INTEGRATOR halves); the old-to-new test names through the map
of old to new package names (PLAN.md section 9); the four trunk reds of build 139 green after bead .2.

### Enforcement (S7)
The compiler (one crate per concept, `-D warnings`, `private_interfaces`/E0603/E0446 on SURFACE items), listing-diff.py, and
Tastemaker's internal-package-allowlist, domain 0.1.0, nu-hex 0.4.0, no-cell-copies and test-only-features, each with planted
violations (tm-assets/proof/plants.txt); these hold once bead .1 copies the assets. The BUILDER/INTEGRATOR split is held by
`checks/check-workorders.py` (a brief without both halves, or a BUILDER line needing tm, cargo tree/bench, nm, the price,
image, window or landing scripts, is printed). **Held by reviewers and the integrator only: a builder's touch scope** (BUILD.md
section 2). Why: each builder works in a worktree of the whole repository and no hook can tell one crate folder from another
inside it (a hook sees an edit's paths, not the bead's folder list); the leak review of each branch head compares its diff's
paths with the brief's moves.tsv before .26 merges it.

### Round 1 fixes (SCOPE-R1 29 Nov)
- S2: the Structure, Interfaces and Logical flow blocks above; the three homeless concepts homed (assets and tastemaker.toml:
  bead .1; Tastemaker's Ryo: pinned by .1/.29 to git rev 2a207464c; `.github`: .26).
- S4: "One path" above.
- S5: "Isolation" above.
- S6: "Behaviour (BDD)" above.
- S9: (1) every brief's DONE WHEN split into BUILDER and INTEGRATOR (24 work orders; C/checks/check-workorders.py holds it),
  the INTEGRATOR halves and the PROFILE items' lines run by .26 per layer, `benchmark-collector profile --by-crate` built by .25;
  (2) the tm-assets and `crates/ryo/tastemaker.toml` land in .1; (3) `tm` builds on the new tree because Tastemaker resolves
  build 139's Ryo from git (the pin); short-check.sh needs only the lint images; G5 on `tm` reads the replay image; (4)
  BUILD.md section 2 says how a builder's crate resolves its dependencies (own `[workspace]` root, absolute path dependencies on
  the generated stubs, build 139's lock), and .26 rewrites those manifests when the crate joins (section 3).
- Notes: 1 the .26 row's listing-diff has two arguments; 2 builds/27-gate.txt (and builds/29-pin-tastemaker.txt); 3 32
  packages in BUILD.md and stub-workspace.py; 4 the Tastemaker scaffold test is .2's (BUILD.md section 1; the bead's text is the
  PM's); 5 `every-tool-has-off` gone from measure's DONE WHEN; 6 stub-compile.md records the re-run; 7 gate-outcome.md's G6 is
  "the `ryo` binary links no ryo_profile code"; 8 the touch scope is reviewer-held, with the reason (Enforcement).

### Round 2 fixes (SCOPE-R2 29 Nov)
- S9: the scaffold test is .2's (BUILD.md section 1, the .2 row); the Tastemaker product suite with
  `a_fresh_language_compiles_and_lacks_no_part` is in .26's per-layer check and .27's done-when (BUILD.md sections 3, 4);
  `crates/tastemaker/asymptote.toml`:178, 187, 196, 213 are .26's (BUILD.md section 3); risk 6 dropped.
- Notes: 1 builds/29-pin-tastemaker.txt says step 2; 2 `CachePort::keeps` out of the Interfaces block; 3 the removal
  scenario names the SDK public-api + listing-diff and cli tests.tsv:94; 4 the two `+` entries in the after column; 5 "Nothing
  old is kept" names the scaffold test (One path, BUILD.md section 3).

## 3. The build plan

| bead | step | done when |
|---|---|---|
| .1 (+ .29) | branch `claude/ryo-tree` from 2a207464c; merge main's 5 newer commits; pin Tastemaker's Ryo to git rev 2a207464c (.29); copy C/tm-assets in; land `crates/ryo/tastemaker.toml` and its lock (BUILD.md section 1) | the branch exists; `git log` shows the 5 merged; the workspace builds as before; `cargo tree -i idiomatic-sh-ryo-sdk` on Tastemaker names the git source; the tree-built `tm` builds; the copied assets validate (220 versions) |
| .2 | fix the 4 tests failing at build 139: `measure_corpus`; Ruff `engine_test::succeeds`, `schemas_test::succeeds`; Tastemaker `a_fresh_language_compiles_and_lacks_no_part`, which it also re-points to build 139's `crates/ryo` | `cargo test` on the four names passes; the scaffold test copies build 139's `crates/ryo` (`git archive 2a207464c crates/ryo`, the pin's rev) in place of the live tree (scaffold.rs:143, :189-204; BUILD.md section 1) [changed: SCOPE-R2 29 Nov] |
| .3 to .25, .28 | one crate each (C/BUILD.md section 2 for the order and the dependency harness) | every command under the BUILDER half of its brief's DONE WHEN passes |
| .26 | join in layer order: domain; outbound and languages; application; inbound; edges; benchmarks; delete build 139's seven ownerless crates and `engine` at the domain join; rewrite each joined manifest; re-point `release.yml` | per layer: `RUSTFLAGS='-D warnings' cargo check` of the joined packages passes; `python3 C/checks/listing-diff.py <lib> <built>` prints nothing for each joined crate; every joined crate's INTEGRATOR half passes (the PROFILE lines once benchmarks has joined); from the first layer with an image, `/workspaces/ryo-poc-evidence/next/build/ports/short-check.sh <tree>` exits 0 (findings identical on its 12 workloads); per layer, `cargo test --manifest-path crates/tastemaker/Cargo.toml --workspace` passes, `a_fresh_language_compiles_and_lacks_no_part` among them; `crates/tastemaker/asymptote.toml`:178, 187, 196, 213 re-pointed to the new tree's paths; at the end BUILD.md section 3's `git ls-files` check prints 0 [changed: SCOPE-R2 29 Nov] |
| .27 | the gate (builds/27-gate.txt) | every line of C/gate-outcome.md holds (findings identical; every bar cell within its floor of build 139, the Tastemaker cells from the replay image; G1 to G5, G5 per binary; G6 the `ryo` binary links no ryo_profile code); the Tastemaker product suite passes (`cargo test --manifest-path crates/tastemaker/Cargo.toml --workspace`, `a_fresh_language_compiles_and_lacks_no_part` among them); then the squashed PR is open [changed: SCOPE-R2 29 Nov] |

## 4. Risks
[changed: SCOPE-R2 29 Nov: risk 6 (the scaffold test) dropped: .2 owns it, section 2 Tastemaker]

- A work order that is wrong where the trial did not reach (it stopped after 2 of 7 parts of operators): the builder stops
  on that item, writes the fix in build-notes.md and carries on; the PM folds it in. The pattern sweep (C/trial-sweep.md)
  closed the classes the trial found in every crate.
- Derives: the sweep tagged 272 listing lines; a type it did not reach (a struct with fields outside operators' argument
  closure) may still lack a derive a caller needs; the stub compile passes, so no listed caller needs one today.
- SIMPLER, ADAPTERS and FLAGS (29 Nov) changed measure, profile, the SDK constructor, lint, cache, screen, project, the cli
  and the scheduler's fakes in this pass; the stubs compile, but no builder has built against them yet.
- Build 139's clock keys now come from `InstrumentsRunCountersAdapter`' own `CHECK_SESSION clocks` line: the readers (full.py, the
  profile ratchet, the Tastemaker bench) read two lines where they read one (benchmarks brief, READERS).
- The pin needs github.com/idiomatic-sh/idiomatic to serve 2a207464c (cargo fetches the git source once); unverified from here.
- The 24 builders share one machine: WIP cap 5, the build lock of each brief's commands.

## Decisions for the PM

None open: every decision this scope needs is recorded (C/DECISIONS.md; the 29 Nov SIMPLER, ADAPTERS and FLAGS rulings; the
owner's 29 Nov "huh? tm needs to be on old ryo no?"; .29 folded into .1).

## Not checked

- No crate is built yet beyond the trial; no DONE WHEN half has run.
- The 12-workload findings and the bar table are build 139's; nothing new is measured here.
- The replay image's Tastemaker cells have no nf139 floor yet (gate-outcome.md: taken the nf139 way before the gate).
- The product's own `tm check` cells (keeper-live, warm, one edit, store) are not run in this build (section 2, Tastemaker).

## Scope review

Round 1, 29 Nov 2026. Reviewer: a fresh agent, read-only on code. Re-run here: the stub workspace generated from the listings (31 crates plus the probe, 32 packages) and `RUSTFLAGS='-D warnings' cargo check -p <each> --all-targets --offline`: 0 errors, 0 warnings.

- S1 PASS: the owner's 28 Nov rip-and-replace ruling and gate-outcome.md's outcome are named. All 28 beads exist under ryo-fmx3.1.13.23.5 (`bd show`), and the BEADS line lists all 28. Nothing overlaps: the trunk stays frozen and build 139 is only the reference.
- S2 FAIL: (a) The scope prints no before/after Structure tree, no Interfaces and contracts block, and no Logical flow with each step's nu-hex primitive. Add all three. The tree goes from build 139's `cli, crates/{benchmark,benchmark_contracts,core,executor,execution,execution_domain,language,matching,query_language,relations,sdk,values}, languages/*` to `crates/{domain,outbound,application,inbound,edges,languages}/<package>` plus `tools/` (PLAN.md section 4, tm-entries.md section 1). The Interfaces block names each api.txt and the cross-crate seams (`Instruments`, `Tables`, `StoreFactory`, ...). The flow uses dataflow.md sections 2-4. (b) Three concepts have no home bead. First, the shared Tastemaker assets in C/tm-assets/tastemaker (domain 0.1.0, nu-hex 0.4.0, concept 0.2.0, no-public-options, static-domain-interfaces, test-only-features, ...) are "ready to copy" (tm-entries.md section 7). No bead and no moves.tsv row copies them, and section 2 forbids builders from touching Tastemaker. Second, crates/tastemaker/Cargo.toml:249-262 at 2a207464c names `idiomatic-sh-ryo-core`, `-query_language`, `../ryo/crates/language` and `../ryo/languages/*`, which the new tree removes or moves, and Tastemaker calls Ryo in 47 files. "Tastemaker stays pinned" (edges/sdk/brief.md item 8) states no way to pin it. Third, 3 `.github` files name `crates/ryo/` paths. Fix: give each a bead and a touch list. Recommended: bead .1 copies tm-assets into `tastemaker/` and pins Tastemaker's Ryo dependencies to 2a207464c as a git dependency (no old crate stays in the tree); bead .26 re-points the CI paths.
- S3 PASS: the surface is written as signatures in each api.txt, with NO LONGER PUBLIC / SURFACE private lines. The stubs compile together under -D warnings (`private_interfaces`, E0603/E0446; re-run here). tm-assets/proof/stubs-rules.txt gives 0 findings, and plants.txt catches 28 planted violations. There is no Option in a contract (no-public-options is among the assets).
- S4 FAIL: the scope never says what is deleted or who deletes it. Build 139's core, execution, execution_domain, executor, matching, query_language and values crates (and describe) go, with their workspace members. Builders touch only their own crate, and the integrator touches only the manifest, the lock and merges. Nothing states that no second engine stays. Fix: add "deleted: <the list>, by bead .26 as the domain layer joins; Tastemaker pinned to 2a207464c outside the tree (S2b), so no old crate is kept for it".
- S5 FAIL: neither file list is given. Fix: list the files for replacing one implementation (example: the store is `crates/outbound/idiomatic-sh-ryo-store/**` and nothing else). List the files for adding the next concept (example: a tenth language is one crate under `crates/languages/`, its tastemaker.toml lines, the workspace member and the SDK's `Languages` composition). Compare each with build 139's list for the same area.
- S6 FAIL: there is no Behaviour (BDD) block. The change is not a pure move for users. It adds the `ryo-profile` binary with `--tool <name>` and `Linter::instrumented`. It removes the SDK's `operator`/`relation` resources and `query::describe`. The readers now read the clock keys from `InstrumentsRunCountersAdapter`' `CHECK_SESSION clocks` line. Fix: write Gherkin scenarios for each, each mapped to its existing cli or sdk tests.tsv row. For the moved part, name the tests that stay green: findings identical on short-check.sh's 12 workloads, every tests.tsv row, and the old-to-new test name map (PLAN.md section 9).
- S7 PASS: the boundaries are held by the compiler (separate crates, -D warnings, private_interfaces), listing-diff.py, and Tastemaker's internal-package-allowlist, domain, nu-hex 0.4.0, no-cell-copies and test-only-features, each with planted violations (tm-assets/proof/plants.txt). These hold only once S2b lands the assets. The builder's touch scope is held by reviewers only (see notes).
- S8 PASS: each crate's contract was reviewed against REVIEW-CHECKLIST.md (review.md and recheck/ per crate). The scope adds no new concept of its own beyond the build plan. Say so in the scope (note).
- S9 FAIL: (1) The per-crate DONE WHEN cannot pass in a builder's stub worktree. trial.md:885 records that `tm check`, `cargo bench`, `cargo tree`, the allocation figures, the image and price lines and the profile commands "need real dependencies, the integrator or images". Tests that reach a stub `todo!()` panic (trial.md:788-790, STUB-GAP). Every brief's DONE WHEN also runs `benchmark-collector profile crate:<lib> --by-crate --observers all`. That command does not exist at 2a207464c (no `--by-crate` in crates/ryo/crates/benchmark), and benchmarks (.25, launched last) builds it. BUILD.md section 2 still says all 24 run at once and finish when every DONE WHEN command passes. Fix: split each brief's DONE WHEN in two. BUILDER, run against stubs: `cargo check -D warnings --all-targets`, `cargo public-api` + listing-diff, and the tests.tsv rows that touch no stub body. INTEGRATOR: the full `cargo test`, `tm check`, `cargo tree`, the benches, the `benchmark-collector profile` lines (after benchmarks joins), nm, price and the images. Move the INTEGRATOR set into the .26 row, run per layer. (2) `tm check crates/ryo passes crate-<x> ...` needs the tm-assets and the rewritten crates/ryo/tastemaker.toml. That rewrite is edges/cli moves.tsv (bead .24, 23rd in launch order), so no earlier builder has the entries. Land them in .1, or move the tm check to .26. (3) `tm` cannot build on the new tree (S2b), so short-check.sh (.26) and G5 on `tm` (.27) cannot run. (4) BUILD.md never says how a builder's crate resolves its dependencies. The trial made the crate its own `[workspace]` root with absolute path dependencies on the stubs (trial.md:880-881), and no one is given the job of rewriting those manifests to workspace dependencies at the join. Write this into BUILD.md section 2 and the .26 touch list.
- S10 PASS: three spot-checks hold. The stub compile was re-run here with 0 errors and 0 warnings. Main has 5 commits beyond 2a207464c (`git log 2a207464c..main`). trial-sweep.md lists 24 FIX lines, matching trial.md's 24. `measure_corpus` exists at 2a207464c, and short-check.sh now uses build 139's images (REFERENCE_IMAGES). "Not checked" honestly says no DONE WHEN has run. The false claim that every DONE WHEN can run against stubs is graded under S9.

Notes for the builder (fix in the first commit):
1. The .26 row passes `C/<folder>/<crate>/api.txt` as listing-diff.py's third argument, but that argument is CONTRACTS_DIR (listing-diff.py:43). Write `python3 C/checks/listing-diff.py <lib> <built>`.
2. builds/ has no launch brief for bead .27; 26-integrate.txt runs the gate under `BEAD: ...5.26`. Add builds/27-gate.txt (`BEAD: ryo-fmx3.1.13.23.5.27`), or state that the .26 agent closes .27.
3. BUILD.md section 2 says "31 packages ... and the probe". The generator writes 31 crates plus the probe, so 32 packages. stub-workspace.py's docstring still says 30.
4. PLAN.md section 9 names four failing trunk tests, including the Tastemaker scaffold test. Bead .2 fixes three, so state what happens to the fourth.
5. domain/measure/brief.md DONE WHEN item 7 still lists `every-tool-has-off (retired ...)` among the rules `tm check` must pass. Drop it.
6. "Re-run in this pass: 0 errors, 0 warnings" is not recorded in stub-compile.md, whose last record is NOCOPY 28 Nov with 30 crates. This review's re-run confirms it (32 packages, 0/0). Record it there.
7. gate-outcome.md "The rule" still describes G6 as the command line's `profile` feature being off. The header marks that text as the record, but a builder reads it. Rewrite it to "the `ryo` binary links no ryo_profile code".
8. The builder's touch scope (section 2) is held by reviewers and the integrator only. State that, and why (no hook can tell crate folders apart within one worktree).

VERDICT: FAIL

## Scope review (round 2)

Round 2, 29 Nov 2026. Reviewer: a fresh agent, read-only on code. The whole report was re-graded against BUILD.md, builds/ and the crate briefs. No api.txt has changed since round 1 (`find -newer scope-review-build.json`: only benchmarks/ and edges/cli/ moves.tsv and the 24 briefs), so round 1's stub compile (32 packages, 0/0) still stands, and stub-compile.md now records it. `checks/check-workorders.py` exits 0.

- S1 PASS: the owner's 28 Nov rip-and-replace ruling and his 29 Nov Tastemaker ruling are named. All 29 beads are on the BEADS line, and `bd show` finds .29 and .2. Folding .29 into .1 is stated in the scope, BUILD.md section 1 and builds/29. Nothing overlaps: the trunk stays frozen.
- S2 PASS: the Structure tree, the Interfaces and contracts block and the Logical flow with each step's primitive are all printed. The package names match each api.txt header (`idiomatic-sh-ryo-cross_file` is application/project's, PICKS 29 Nov). The seams match the listings: SchedulerPort is scheduler api.txt:46-48, Linter::new/instrumented are sdk api.txt:48-49, and KeptRunPort/SessionReportPort are lint api.txt:182-187. The three homeless concepts now have homes. The assets and tastemaker.toml go to .1 (cli moves.tsv:272-273 re-tagged). Tastemaker's Ryo is pinned to the git rev by .1/.29: crates/tastemaker/Cargo.toml:249-262 at 2a207464c are exactly the 14 patch lines, and every product dependency is a crates-io version, so the patch covers them. `.github` goes to .26: release.yml:232 on main holds. The replay image is benchmarks' (moves.tsv:1078-1085): tastemaker_cli, tastemaker_core, tastemaker_values and the patch table are removed from it. A text error in the Interfaces block is listed in note 2.
- S3 PASS: carried from round 1. No listing changed. The surface is written as signatures, SURFACE private holds, the stubs compile under -D warnings, and stubs-rules.txt and plants.txt hold.
- S4 PASS: the deletions, their owner (.26 at the domain join), the members, the `git ls-files ... | wc -l` = 0 check and "no second engine/lowering/store/cache/scheduler/SDK" are all stated. The other build-139 folders leave through their builders' `git mv`. One sentence is too wide; note 5 corrects it, and the S9 fix makes it true.
- S5 PASS: replace lists for store, cache and scheduler are each one folder, against two to four places at build 139. Adding a tenth language takes one crate plus the tastemaker.toml lines and one generated list, against build 139's four lists (cli moves.tsv:26 holds). The member glob `crates/languages/*` makes the workspace line free. Neither list is longer than today's.
- S6 PASS: there are Gherkin scenarios for ryo-profile, the ryo binary without profile code, Linter::instrumented, the SDK/cli removals and the clocks line. Each maps to an existing tests.tsv row, and the cited rows hold: cli tests.tsv:94/155/156, sdk tests.tsv:70-71, profile tests.tsv:12, benchmarks tests.tsv:405. The moved part names its green set: findings on 12 workloads, every tests.tsv row, PLAN.md section 9's map, and the four reds after .2. No BDD runner is added. The proof of the removal scenario is refined in note 3.
- S7 PASS: the boundaries are held by the compiler (crates, -D warnings, private_interfaces/E0603/E0446), listing-diff.py, the Tastemaker assets with planted violations (plants.txt) and check-workorders.py for the DONE WHEN split. The touch scope is reviewer-held, and the scope says why (BUILD.md section 2).
- S8 PASS: the scope adds no concept beyond the reviewed sheets (REVIEW-CHECKLIST.md, review.md and recheck/ per crate), and now says so.
- S9 FAIL: the Tastemaker product still reads the live `crates/ryo` tree in one CI-run test, and no bead owns it. After .26 that test is red. At 2a207464c, crates/tastemaker/cli/tests/replay/scaffold.rs:143 copies `root()/crates/ryo` and scaffolds `languages/zz` into it. At :189-204 it runs `cargo check -p idiomatic-sh-ryo-zz` there. After .26, `crates/ryo` is the new tree, whose members are `crates/<layer>/*`, so `languages/zz` is no member and the package is not found. Even if it were found, the scaffolded crate targets build 139's language contract (`assert_contract`, `src/domain/language/...`). check.yml runs the tastemaker product matrix, so the squashed PR would be red. BUILD.md section 1 says "No other Tastemaker file changes", .2 checks the test only at build 139, and risk 6 leaves it "unverified, read at .2". The pin keeps the product's code on build 139 but does not cover this test. Also, crates/tastemaker/asymptote.toml:178, 187, 196 and 213 name `../ryo/crates` and `../ryo/languages` as inputs, and nobody is given them. Fix, in BUILD.md section 1 and the plan's .2 row: give .2 (or .1) the scaffold test, and make it copy build 139's `crates/ryo` (`git archive 2a207464c crates/ryo`, the same rev as the pin), not the live tree, since the product is on build 139's Ryo. Add `cargo test --manifest-path crates/tastemaker/Cargo.toml -p idiomatic-sh-tastemaker a_fresh_language_compiles_and_lacks_no_part` (and the product's test suite) to .26's per-layer check and to .27's done-when. Give the asymptote.toml input paths to .26, either re-pointed to `../ryo/crates` only or checked unchanged. Then drop risk 6. The rest holds: the DONE WHEN split (BUILDER/INTEGRATOR in all 24 briefs), the harness, the assets in .1, the tm pin, the replay image, and the .26 manifest rewrite.
- S10 PASS: three spot-checks hold. First, Cargo.toml:249-262 at 2a207464c is the patch table as BUILD.md describes it. Second, tm-assets/proof/validate.txt was taken with build 139's tm (2a207464c), and 220 versions hold. Third, release.yml:232 on main is `crates/ryo/cli`, and main is 5 commits past 2a207464c. Also, 2a207464c is on github.com/idiomatic-sh/idiomatic's branches (origin/claude/tm-one-path), which partly answers risk 5. One claim is false: "Nothing old is kept for Tastemaker". It is graded under S9.

Notes for the builder (fix in the first commit):
1. builds/29-pin-tastemaker.txt says "BUILD.md section 1 step 3". The pin is step 2. Fix it to say step 2.
2. The scope's Interfaces block lists `CachePort::keeps(&self) -> CacheKeeping`, but outbound/cache/api.txt:118 removes it (FLAGS 29 Nov F4). Drop it from the block.
3. The removal scenario maps to dropped test rows, which prove nothing once deleted. Name the live proof instead: edges/sdk's `cargo public-api` + listing-diff (BUILDER half) and cli tests.tsv:94.
4. The Structure tree puts `+ tastemaker/` and `+ benchmarks/lint_images/` in the before column. Move them to the after column.
5. "Nothing old is kept for Tastemaker: the product resolves build 139's Ryo from git" (One path, and BUILD.md section 3's last sentence) is true of the product's code only. After the S9 fix, say "the product's code and its scaffold test".

VERDICT: FAIL

## Scope review (round 3)

Round 3, 29 Nov 2026 (ROUND=3; BROKEN=the Tastemaker scaffold test would go red once .26 replaces crates/ryo). Reviewer: a fresh agent, read-only on code. Under the two-round rule only something still straight broken can fail. Graded: S9, plus the rows whose text the round 2 fixes touched (S2, S4, S6). The other rows carry round 2's result.

- S1 PASS: carried from round 2.
- S2 PASS: re-checked. The Structure tree's after column now holds `+ tastemaker/`, `+ benchmarks/lint_images/`, the scaffold.rs row (.2) and the asymptote.toml row (.26). The Interfaces block no longer lists `CachePort::keeps`. Section 2 "Tastemaker in this build" names the scaffold test's and asymptote.toml's owners.
- S3 PASS: carried from round 2 (no listing changed).
- S4 PASS: re-checked. One path now says "Tastemaker's code or its scaffold test". BUILD.md section 3 says the same: the code resolves 2a207464c from git, and the test copies `git archive 2a207464c crates/ryo`.
- S5 PASS: carried from round 2.
- S6 PASS: re-checked. The removal scenario names edges/sdk `cargo public-api` + listing-diff and cli tests.tsv:94 (scope :231).
- S7 PASS: carried from round 2.
- S8 PASS: carried from round 2.
- S9 PASS: the red is closed. At 2a207464c, scaffold.rs:143 is `copy(&root().join("crates/ryo"), ..)` and :189-204 run `cargo check -p idiomatic-sh-ryo-zz` in the copy, as cited. BUILD.md section 1 and the plan's .2 row give .2 the re-point to `git archive 2a207464c crates/ryo`, with a grep done-when. The archive is buildable: 2a207464c tracks `crates/ryo/Cargo.lock`. The product suite (`cargo test --manifest-path crates/tastemaker/Cargo.toml --workspace`) is in .26's per-layer check (BUILD.md section 3, plan row) and in the gate (BUILD.md section 4, plan .27 row), so any other reader of the live tree turns red during the build, not after it. A `git grep` of tastemaker cli/crates at 2a207464c finds no other test that reads the live `crates/ryo`: benchmark_fixture.rs:95 uses a tempdir, and the globset string is data. `crates/tastemaker/benchmarks/project/live` is not a member of the tastemaker workspace (members = cli, crates/core, crates/values), so `--workspace` does not build the replay image. asymptote.toml at 2a207464c: lines 178, 187, 196 and 213 hold `../ryo/crates` and `../ryo/languages`, and line 205 holds `../ryo`, as BUILD.md says. CI can resolve the rev. 2a207464c is an ancestor of `origin/claude/tm-one-path` (the PR's base, builds/27) and of the branch itself, and check.yml's product job checks out with fetch-depth 0 (check.yml:242-244).
- S10 PASS: three spot-checks hold. First, scaffold.rs:143/:189-204 at 2a207464c are as cited. Second, asymptote.toml's input lines are as cited. Third, `git merge-base --is-ancestor 2a207464c origin/claude/tm-one-path` succeeds.

Notes for the builder (fix in the first commit):
1. builds/2-prep-tests.txt still ends "Done when the four pass by name; no other change." BUILD.md section 1 adds the scaffold re-point and its grep. Reword the brief to "the four pass by name, and the scaffold test copies `git archive 2a207464c crates/ryo` (BUILD.md section 1); no other change".
2. In scaffold.rs, unpack the archive after `crate::locks::copy_locks`, as the live-tree copy was. That way build 139's `crates/ryo/Cargo.lock` (tracked at 2a207464c) wins over the live tree's new lock, which the test's `cargo fetch` + `--offline` check need.
3. 2a207464c is not an ancestor of `main` (merge-base f4a32acb5). It is reachable through `claude/tm-one-path` and the `origin/claude/s2-*` branches. When tm-one-path is later squashed into main, keep the rev reachable, for example with a tag. Both the pin and the scaffold test fetch it.

VERDICT: PASS
