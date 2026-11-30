# edges/cli
DESCRIBE DROPPED 29 Nov (owner: "crate? delete both."; bead ryo-fmx3.1.13.23.4.131): `ryo operator list|describe` and `ryo relation list|describe` go, with their benches (`benches/performance/{operator,relation}`), tests, the two describe remedy tests and the four describe `Remedy` impls; `describe` leaves IMPORTS; two commands remain, `query run|validate`. There was no `query describe` command at the tip. Sections below that name them are the record.
STATUS: drafted (28 Nov; not reviewed, not agreed)
REVIEW 29 Nov (bead ryo-fmx3.1.13.23.4.160; REVIEW-CHECKLIST.md; review.md beside this sheet): re-reviewed against A1..M5. Section 5r holds where it and sections 5, 5t, 5j or 7 differ: the compositions follow the re-reviewed listings (lint's `RowsUseCase`, scheduler's `WorkersToStartUseCase`, programs' `LoadService::new(parse, lower, ProfileService)`), the tests' seam is named, rows 37 and 54 are the perf rows this crate carries, and decision 9 asks the owner for the `idiomatic.arch/cli` version the listing needs. [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]
Revised after review.md (28 Nov): `query run` prints the finished table inbound/lint answers and shapes nothing (B8), it
asks validate to word an `Unrunnable` rule (review B), `query validate` hands validate the language port, and decision 3
records the review's recommendation to cut the surface with a new cli spec version.
Adversarial review (28 Nov): `query run` composes `ryo_cache::discard()` not `memory()`, one shared scheduler, the
store's `Stores::new()` with per-job worker counts, validate (not lint) takes ryoql's check, an `Unrunnable` id is
the query's place from 1, and `LintError`'s `#[non_exhaustive]` keeps one wildcard arm (decision 6); lines marked ADV.
System review (28 Nov): no change of its own: it composes exactly as the SDK now does (one `Stores::new()` opener for scan and cross-file jobs, `Box<dyn PathGlobsUseCase>`, `ryo_cache::discard()` for `query run`), and `rows` relies on lint's promise that rule ids are query places from 1.

Folder today `crates/ryo/cli`; package `idiomatic-sh-ryo`; library `ryo_cli`; binary `ryo`. Bead ryo-fmx3.1.13.23.4.22.
Revisions: MAIN = f4ae3bd802 (release 0.2.0), TIP = 2a207464c (build 139), B133 = f0219b3b3 (not needed on this sheet).
Every read was `git -C /workspaces/idiomatic-public-benchmark show|grep|ls-tree|log` at a fixed revision.

FLAGS 29 Nov: F8: no global `QUIET` AtomicBool; `layer` and `planned` take the render. F9: one private `Render` adapter (`TerminalRender`, `JsonRender`, `MarkdownRender`, `QuietRender`) picked once from `--format` by `output::render::factory::render`; nothing else matches `Format`. F10: `--timings` picks one private `TimingsView` (`NoTimings`, `TreeTimings`, `ChromeTrace`, `PhaseTable`, always compiled; off Linux `PhaseTable` answers an error) by `timings::factory::view`; no `TimingsGuard`, no `phase-diagnostic` feature or cfg. F17: no per-language cargo features: the `ryo` composition passes all nine languages' `linked(..)` connections to the SDK (owner 2026-10-22: "For now let's just include all the languages"); a per-registry build later is its own binary passing its own language set, never a feature. [changed: FLAGS 29 Nov: F8] [changed: FLAGS 29 Nov: F9] [changed: FLAGS 29 Nov: F10] [changed: FLAGS 29 Nov: F17 cli language features] [changed: NO-TIMINGS-FLAG 30 Nov: owner "i dont want flags. i want different adapters"]: F10 as settled: no `--timings` and no `TimingsView`; see the NO-TIMINGS-FLAG paragraph below

NO-TIMINGS-FLAG 30 Nov [changed: NO-TIMINGS-FLAG 30 Nov: owner "i dont want flags. i want different adapters"]. Owner, 30 Nov: "i dont want flags. i want different adapters", on F10's `TimingsView`, which kept `--timings` on the default `ryo` binary, read `std::time::Instant` and installed `tracing` spans, and so left this crate outside `no-local-timing`. Where a line of this sheet says otherwise, this paragraph holds. The `ryo` binary has no `--timings`: `src/timings.rs`, `src/timings/phases.rs`, `Timings`, `TimingsArgs`, `TimingsTree`, `TimingsView` and its four adapters, `EventName`, `resources.rs`'s `Instant::now()` and the `tracing-chrome` dependency go (api.txt: removed; moves.tsv: left behind; tests.tsv: the 14 timings tests dropped). `ryo` passes `InstrumentsOff` and prints no timings. Build 139's `Timings::Off` branch also installed the progress line's subscriber (timings.rs:92-99); that moves to the private `output::progress::install(&dyn Render)`, which reads no clock. Timing a run is the `ryo-profile` binary: `src/bin/ryo_profile/entry.rs` passes the adapter chosen once at its edge (`ryo_profile::outbound::instruments::factory::on()` or the one `--tool <name>` adapter) to `resources::run`, and its output prints that adapter's `lines()`; it reads no clock of its own. Build 139's views map to adapters: `tree` to `--tool clock`, `chrome` to `--tool trace`, `phases` to `--tool run_counters`; no view behaviour is kept in the command line (flags-audit.md F10). The crate is inside `no-local-timing` again (tm-entries.md 10b); only `idiomatic-sh-ryo-profile` stays outside.

## 1. Owns

One `ryo` command line turned into one call of an inbound use case, its answer printed in the format the line chose.
One thing: the shell. Composition (building the ports and use cases a command calls) is part of it because the agreed
rule puts composition at the edges (Appendix A section 2: "the worker pool, the memory probe, the file walker, the store
and the cache are built in the SDK and again in the command line, and handed in"). Printing (`output`), exit codes
(`outcome`) and `--timings` are the shell's own parts, placed by the shared Tastemaker spec `idiomatic.arch/cli`; none [changed: NO-TIMINGS-FLAG 30 Nov: owner "i dont want flags. i want different adapters"]: no `--timings` any more: printing and exit codes are the shell's own parts
of them is a concept another crate needs.

## 2. On main (f4ae3bd802)

**Where.** `crates/ryo/cli`: 3,441 Rust lines in `src` without tests, 2,316 lines of unit tests beside them (counted with
`git show` over `ls-tree` of `src/**.rs`, split on `_test.rs`). Six commands, `<resource> <verb>`: `operator list|describe`,
`query run|validate`, `relation list|describe`; global `--root`, `--timings`, `--format`/`--json`/`-q`, `--no-color`.
No bench (`benches/performance/` was deleted by f4ae3bd802 itself, see section 4); `[[test]] smoke` installs from
crates.io and runs `query run`:
```
name = "smoke"  @f4ae3bd802:crates/ryo/cli/Cargo.toml:92
```

**Its public items: 58, plus 24 public modules** (grep of `^\s*pub (fn|struct|enum|trait|const|...)` in `src`, tests
excluded): `cases` 7 (test support), `edge::Edge` 1, `linked_connections` 1 (feature `fixtures`), `outcome` 4,
`output` 12, `output::dry_run` 3, `output::progress` 2, `resources` 3, each resource 6 (x3 = 18), `timings` 7. The ones
the binary and the tests name:
```
pub fn command() -> clap::Command {  @f4ae3bd802:crates/ryo/cli/src/resources.rs:43
pub fn edge_at(  @f4ae3bd802:crates/ryo/cli/src/resources.rs:73
pub fn run(  @f4ae3bd802:crates/ryo/cli/src/resources.rs:96
pub struct Edge {  @f4ae3bd802:crates/ryo/cli/src/edge.rs:7
pub build: ryo_core::outbound::lint_store::types::BuildIdentity,  @f4ae3bd802:crates/ryo/cli/src/edge.rs:17
pub fn linked_connections() -> Vec<LanguageConnection> {  @f4ae3bd802:crates/ryo/cli/src/languages.rs:40
```
**Its two public traits** (both in the ledger's count; both implemented only inside the crate):
```
pub trait Remedy {  @f4ae3bd802:crates/ryo/cli/src/outcome/remedy.rs:40
pub trait Encoded: std::fmt::Display {  @f4ae3bd802:crates/ryo/cli/src/output.rs:87
```
No crate-internal (`pub(crate)`) trait.

**What it calls.** All six commands compose `core` use cases themselves; none goes through the SDK (the SDK is a
dev-dependency only, below `[dev-dependencies]`). `query run` builds core's lint use case with fourteen ports and
streams rows to a sink the command owns:
```
ryo_sdk = { package = "idiomatic-sh-ryo-sdk", path = "../crates/sdk" }  @f4ae3bd802:crates/ryo/cli/Cargo.toml:56
use ryo_core::inbound::use_cases::lint::interface::LintUseCase as _;  @f4ae3bd802:crates/ryo/cli/src/resources/query/run/command.rs:3
pub(crate) fn build(  @f4ae3bd802:crates/ryo/cli/src/resources/query/run/composition.rs:23
service: LintUseCaseImpl::new(  @f4ae3bd802:crates/ryo/cli/src/resources/query/run/composition.rs:68
Arc::new(crate::output::schemas::rows(out, edge.format)),  @f4ae3bd802:crates/ryo/cli/src/resources/query/run/composition.rs:86
impl TryFrom<RunArgumentsSchema> for LintRequest {  @f4ae3bd802:crates/ryo/cli/src/resources/query/run/schemas.rs:74
answer: AnswerShape::Rows(RowTotal(schema.limit)),  @f4ae3bd802:crates/ryo/cli/src/resources/query/run/schemas.rs:108
pub trait LintUseCase: Send + Sync {  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/lint/interface.rs:7
```
So on main the command itself turned each `--text` into a rule ("1", "2", ...) and the lint use case answered rows of the
rules' own columns, written row by row as produced.

**Who calls it.** Its own binary (`main.rs`), its integration tests and nothing else: no `Cargo.toml` in the repository
depends on `idiomatic-sh-ryo` (grep of every `Cargo.toml`: only the crate itself and a TOML fixture), and `ryo_cli::`
appears outside the crate only in the test text of a Tastemaker rule that forbids importing it.

**Proof.** 73 `#[test]` in `src`, 81 in `tests/` (the generated command-line and command-tree contracts, the README test
and the replay suite, whose modules lint through `ryo_core` and `ryo_sdk`: 72 and 66 paths).

**Tastemaker entries on it** (`crates/ryo/tastemaker.toml`): `library-surface` (line 16), `internal-package-allowlist`
for `cli/Cargo.toml` (20), `edges-apart` (39), `no-negated-feature-cfg` (45), `no-language-names` (47), `cli-crate` (124)
and the `idiomatic.arch/cli` spec at version 0.13.0 (125):
```
{ alias = "edges-apart", rule = "idiomatic.arch/layer-order", include = ["cli/Cargo.toml"]  @f4ae3bd802:crates/ryo/tastemaker.toml:39
```

## 3. On the perf branch (2a207464c)

**Where.** Same folder: 3,319 Rust lines in `src` without tests, 2,272 lines of unit tests, plus `benches/performance/`
(12 files, the `commands` bench, still placed by cli spec 0.12.3) and the frozen answers of `query run`
(`src/resources/query/run/command_test/frozen/00.txt` to `44.txt` and `index.txt`).

**Its public items: 59, plus 24 public modules**: main's 58 and
```
pub fn linked_sdk() -> ryo_sdk::linter::Languages {  @2a207464c:crates/ryo/cli/src/languages.rs:72
```
The same two public traits, and no crate-internal trait. `Edge` lost `build` and keeps the machine's thread count as
values' type:
```
pub trait Remedy {  @2a207464c:crates/ryo/cli/src/outcome/remedy.rs:40
pub trait Encoded: std::fmt::Display {  @2a207464c:crates/ryo/cli/src/output.rs:87
pub struct Edge {  @2a207464c:crates/ryo/cli/src/edge.rs:7
pub machine: ryo_values::domain::runs::types::MachineWorkers,  @2a207464c:crates/ryo/cli/src/edge.rs:19
```

**What it calls.** `query run` now goes through the SDK as a normal dependency; the other five still build `core` use
cases:
```
ryo_sdk = { package = "idiomatic-sh-ryo-sdk", path = "../crates/sdk" }  @2a207464c:crates/ryo/cli/Cargo.toml:22
let report = ryo_sdk::query::run(  @2a207464c:crates/ryo/cli/src/resources/query/run/command.rs:50
pub(super) fn write(report: &RunReport, sink: &dyn RowSinkPort) -> Result<(), RunSchemaError> {  @2a207464c:crates/ryo/cli/src/resources/query/run/rendering.rs:33
impl RowSinkPort for RowsSchema {  @2a207464c:crates/ryo/cli/src/output/schemas.rs:202
pub(crate) fn build() -> impl ValidateUseCase {  @2a207464c:crates/ryo/cli/src/resources/query/validate/composition.rs:22
service: ValidateUseCaseImpl::new(  @2a207464c:crates/ryo/cli/src/resources/query/validate/composition.rs:33
service: ListOperatorsUseCaseImpl,  @2a207464c:crates/ryo/cli/src/resources/operator/list/composition.rs:24
service: DescribeRelationUseCaseImpl::new(Arc::new(crate::languages::linked())),  @2a207464c:crates/ryo/cli/src/resources/relation/describe/composition.rs:27
#[arg(long, default_value_t = ryo_core::inbound::use_cases::lint::constants::DEFAULT_LIMIT)]  @2a207464c:crates/ryo/cli/src/resources/query/run/command.rs:24
```
The SDK's `query::run` does the shaping that main's command did: each text a rule, the headings checked once more
through ryoql, a lint with no cache, the findings turned back into rows with `rule`, `line` and `column` columns:
```
pub fn run(  @2a207464c:crates/ryo/crates/sdk/src/resources/query/run/entry.rs:20
let linter = sdk::Linter::new(languages, pool.clone(), sdk::Cache::None);  @2a207464c:crates/ryo/crates/sdk/src/resources/query/run/entry.rs:69
let report = sdk::lint::rows::answer(&linter, lint, usize::try_from(request.limit.0).unwrap_or(usize::MAX), memory)  @2a207464c:crates/ryo/crates/sdk/src/resources/query/run/entry.rs:70
```
The command then copies the SDK's report into core's `LentCell` only to hand it to its own `RowSinkPort`. The error
classes carry both families, core's dead one (its `LintUseCase` has no implementor and no caller at the tip) beside the
SDK's:
```
impl Remedy for ryo_core::inbound::use_cases::lint::errors::LintError {  @2a207464c:crates/ryo/cli/src/outcome/remedy.rs:71
impl Remedy for ryo_sdk::query::RunError {  @2a207464c:crates/ryo/cli/src/outcome/remedy.rs:87
```

**Three language lists** (generated by `build.rs` from the directories of `languages/`):
```
pub(crate) fn linked() -> impl LanguagePort {  @2a207464c:crates/ryo/cli/src/languages.rs:25
pub fn linked_connections() -> Vec<LanguageConnection> {  @2a207464c:crates/ryo/cli/src/languages.rs:40
pub(crate) fn skipped() -> SkippedDirectories {  @2a207464c:crates/ryo/cli/src/languages.rs:97
```
plus `linked_sdk` above: one list of `LanguageConnection` for core, one of the SDK's `Language` for `query run`, one of
skipped directories.

**Who calls it.** The binary, the contract tests, the replay suite (also `edge_at`) and the `commands` bench (also the
six `command::run` and their argument types: 13 distinct `ryo_cli::` paths). No other crate (same grep as on main).
```
ryo_cli::resources::run(here, machine)  @2a207464c:crates/ryo/cli/src/main.rs:41
let mut tree = ryo_cli::resources::command();  @2a207464c:crates/ryo/cli/tests/command_line.rs:14
ryo_cli::linked_sdk()  @2a207464c:crates/ryo/cli/tests/fixtures/replay/base.rs:76
ryo_cli::resources::edge_at(  @2a207464c:crates/ryo/cli/benches/performance/measure.rs:15
```

**Proof.** 74 `#[test]` in `src`, 80 in `tests/`: `command_line.rs` 7, `command_tree.rs` 11, `readme.rs` 1, the replay
suite 60 in `tests/replay/` plus 1 in `tests/fixtures/replay/spans.rs`. The replay suite names `ryo_sdk::` 111 times and
`ryo_core::` 9 times. The 45 frozen answers back `query run`'s command test.

**Tastemaker entries on it**: lines 16, 18 (allowlist), 36 (`edges-apart`), 37 (`distribution-wiring`), 43, 45, 114
(`cli-crate`) and 115 (cli spec 0.12.3):
```
{ alias = "edges-apart", rule = "idiomatic.arch/layer-order", include = ["cli/Cargo.toml"]  @2a207464c:crates/ryo/tastemaker.toml:36
{ spec = "idiomatic.arch/cli", include = ["cli"], params = { library = "ryo_cli", markdown = "offered", product = "ryo", writes = [] }  @2a207464c:crates/ryo/tastemaker.toml:115
```
FINDING: the tip's normal dependency on the SDK (`Cargo.toml:22`) is what `edges-apart` refuses ("depends on no crate of
the SDK"), and the allowlist at line 18 says "the SDK only for its tests". I did not run Tastemaker; either the check
fails at the tip or it is not run there.

## 4. What changed between them

- **Added at the tip**: `query run` through `ryo_sdk::query::run` (2bde413a94, 26 Nov: "query run is the SDK's resource
  alone ... the command line calls the SDK entry and renders"; before it 7360de99c4 and ac485fd204: "6 of 54 lines
  differ: the executor keeps one row per key"); `linked_sdk` (one more list); `rendering.rs`; the 45 frozen answers
  (3b38eaa45b: "query run's old path is deleted ... the 45-case test reads the frozen answers alone").
- **Removed at the tip**: `query/run/composition.rs` (main's fourteen-port composition, 3b38eaa45b); `Edge.build`
  (f2d1845a4f: "the lint store port is deleted ... the cli keeps its store directory name as a plain string"); the
  dependencies on `ryo_execution_runtime` and `ryo_operators` (6f29f71647).
- **On main and not on the tip**: f4ae3bd802 moved the crates.io smoke test into the crate and deleted the `commands`
  bench, under cli spec 0.13.0 ("(owner, option 1)" further on the same line). The tip branched before (merge base
  f4a32acb56) and still has the bench.
  ```
  The never-run `commands` bench is gone:  @f4ae3bd802:tastemaker/specs/cli/0.13.0/CHANGELOG.md:5
  ```
- **Changed in kind**: on main `query run` wrote each row as the engine produced it; at the tip the SDK collects at most
  `--limit` decoded rows (default 20) and the command writes them after the run. The answer is the same shape; every row
  is still counted.
- **Lost that should not have been**: nothing of the command line's own. What is lost is a boundary: `edges-apart`, and
  "each command composes its own service" for `query run`; the draft restores both.
- 52 commits touch `crates/ryo/cli` between main and the tip (`git log --oneline f4ae3bd802..2a207464c -- crates/ryo/cli`).

## 5. The drafted public interface

The listing is `edges/cli/api.txt`: 59 public items and 24 public modules (58 before the owner's no-Option change below). Its paths are the real module paths, because
they are fixed by the shared spec (decision 3).

**What stays, and why it is not smaller.** Every public item the tip has except two. The shape (`resources`, `edge`,
`outcome`, `output`, `timings`, `cases`, one module per command, `run(arguments, edge: &Edge) -> Outcome`) is written by
the templates of `idiomatic.arch/cli` and `idiomatic.arch/command`, which Tastemaker's and Asymptote's command lines
follow too. The contract tests are generated and name the tree by path. Only the binary and the crate's own tests call
these items, and no crate may import `ryo_cli`, so the size of this surface costs no other crate anything (aim 3).

**What changes (the 7 `[changed]` lines and the 1 `[new]` line of api.txt).**
- `resources::edge_at`, `resources::run`, `edge::Edge`: the types in them move to their owners. The roots become the
  language contract's `ryo_language::RootPath` (outbound/language api.txt), the skipped directories the corpus'
  `ryo_corpus::SkippedDirectories` (outbound/corpus api.txt), the machine's thread count the scheduler's
  `ryo_scheduler::WorkerCount` (outbound/scheduler api.txt maps values' `MachineWorkers` to it). Signatures otherwise
  unchanged:
  ```
  pub fn edge_at(  @2a207464c:crates/ryo/cli/src/resources.rs:68
  pub fn run(  @2a207464c:crates/ryo/cli/src/resources.rs:87
  fn run_from(  @2a207464c:crates/ryo/cli/src/resources.rs:100
  ```
  (`run_from` stays private; it is listed only to say that it is NOT made public: with the bench gone nothing outside
  needs it.)
- `resources::query::run::command::run`: same signature; its body calls inbound/lint instead of the SDK:
  ```
  let report = lint.rows(ryo_lint::RunRequest { root, queries, limit }, &ryo_lint::memory::sysinfo(budget))?;  @new
  ```
  where `lint` is a `ryo_lint::LintUseCaseImpl` the command's own `composition.rs` builds from `ryo_lint::LintParts`,
  ADV: field by field (every type fixed at compile time, no `dyn` but ryoql's two ports, crossed per parse):
  `languages` the one list (decision 4); `load` = `ryo_programs::LoadService::new(ParseService::new(SyntaxService::new()),
  LowerService::new(CompareService::new(), ryo_relations::CatalogService, OperatorCatalogService::new()), PrepareService::new())`
  (DOMAIN 28 Nov: the domain crates' services, each collaborator a type parameter) [changed: REVIEW 29 Nov: C4, K1: the third
  part is operators' `ProfileService::new()` (programs' `LoadEnv::Profile`; `Prepare` left the load), and [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]
  `SyntaxService::new(OperatorCatalogService::new())`; section 5r]; `screen` = `ryo_screen::Screen::default()`;
  `scan` = `ryo_execute::ScanUseCaseImpl::new(Screen::default(), RunService::new(), stores.clone())`; `cross_file` =
  `ryo_cross_file::CrossFileUseCaseImpl::new(languages, Arc::clone(&scheduler), stores)` (DI 28 Nov, 5j: the factory at `new`); `disk_corpus` = the closure
  `move |root, given| ryo_corpus::factory::ignore(root.clone(), given, skipped.clone())` and `given_corpus` =
  `move |given| ryo_corpus::factory::memory(given, GivenProjectInventory::default())` (OWNER 28 Nov no Option,
  reconcile: lint's two named factories in place of one `corpus` closure over `Option<&RootPath>` with two match arms;
  the listing goes to `CorpusPort::inventory`; `query run` is always walked, so `given_corpus` is never called, but
  `LintParts` names both; the skips are `edge.skipped`, the store directory among them as today);
  `globs` = `ryo_lint::outbound::path_globs::factory::globset()` [changed: DATAFLOW 29 Nov: was `ryo_corpus::factory::globset()`; section 5df]; `cache` = `ryo_cache::discard()`, since `query run` keeps nothing (the
  tip's `Cache::None`; main's SDK maps it so, and the cache sheet says `query run` composes `discard()`):
  ```
  let linter = sdk::Linter::new(languages, pool.clone(), sdk::Cache::None);  @2a207464c:crates/ryo/crates/sdk/src/resources/query/run/entry.rs:69
  None => Arc::new(lint_store::factory::discard()),  @f4ae3bd802:crates/ryo/crates/sdk/src/resources/linter/lint/composition.rs:117
  ```
  `scheduler` = `Arc::clone(&scheduler)` where `scheduler = Arc::new(ryo_scheduler::rayon(workers))` is built ONCE and
  shared with `cross_file` through scheduler's `impl SchedulerPort for Arc<P>` (two `rayon(..)` calls would start two
  pools; main built one, the tip one `WorkerPool`) [changed: REVIEW 29 Nov: K1: scheduler has no `impl for Arc<P>` (TM 28 Nov
  no-sync-in-public-api); the one `Arc<dyn SchedulerPort>` is shared by `Arc::clone`; section 5r]:
  ```
  Arc::new(scheduler::factory::rayon(started)),  @f4ae3bd802:crates/ryo/cli/src/resources/query/run/composition.rs:84
  &ryo_sdk::linter::WorkerPool::from(ryo_sdk::linter::Workers(workers)),  @2a207464c:crates/ryo/cli/src/resources/query/run/command.rs:52
  ```
  `workers` = `workers_to_start(WorkersAsked(0), edge.machine)` [changed: REVIEW 29 Nov: K2: `WorkersToStartUseCaseImpl::new(edge.machine).workers_to_start(WorkersAsked(0))`, section 5r]; (DI 28 Nov, 5j: no `stores` field now) `stores` was `move |active| stores.worker(active)` over
  one `ryo_store::Stores::new()` (it takes nothing: lint hands each job's active worker count, store review S3, perf
  row 54; lint's `St: Fn(WorkerCount) -> S`, as its adversarial review left it). `composition.rs` returns
  `impl LintUseCase` built inside one function, so no closure type is named (lint review: edges may also box it;
  one `rows` call per process either way). This is main's shape (main composition.rs:23-91) on the new crates. The command builds nothing of the table: `rows` answers the finished
  `RunReport` (columns, rows, unread, total, shown; review B8). ADV: when `rows` answers `LintError::Unrunnable { id, .. }`,
  the command finds the query by `id`, the query's place from 1 (as the tip numbers them), and asks its composed
  `ryo_validate::ValidateUseCaseImpl::new(ValidatePorts { check: Arc::new(ryoql(CheckService::new(SyntaxService::new(),
  ryo_relations::CatalogService))), judge: Arc::new(plan(LowerService::new(..))), language: Arc::new(languages) })` (DOMAIN 28 Nov) with `ValidateRequest { observations: [], text: that query, hosted: [] }`; a `Refused` or `Uncompilable`
  answer becomes `LintError::Rule { id, error }`, an `UnknownKind` (no `RefusedQuery`) leaves `Unrunnable` as it is,
  as the SDK does (review B; validate decision 3). [changed: REVIEW 29 Nov: K1: only `Refused { error }` becomes `Rule { id, error }`;
  `Uncompilable` and `UnknownKind` leave `Unrunnable { id, reason }` (lint api.txt `LintError::Rule`, FACT 29 Nov, as build 139's
  edge answers); `SyntaxService::new(OperatorCatalogService::new())`; section 5r] So the command keeps a clone of the queries it moves into `RunRequest`.
  ```
  let id = (place + 1).to_string();  @2a207464c:crates/ryo/crates/sdk/src/resources/query/run/entry.rs:33
  ```
  `ryo_ryoql::CheckService` is validate's part, not `LintParts`' (the earlier draft listed it among lint's parts).
  `--limit`'s default is lint's `RowLimit::DEFAULT`, the value unchanged (20), defined once with the table it limits;
  ADV: written `default_value_t = ryo_lint::RowLimit::DEFAULT.0` over a `usize` field (clap needs a `Display` and
  value-parsed type; `RowLimit` is neither), the tip's `u64` field becoming `usize` as `RowLimit(pub usize)` is:
  ```
  pub const DEFAULT_LIMIT: u64 = 20;  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/lint/constants.rs:4
  ```
- Three `impl Remedy` lines: one for `ryo_lint::LintError` in place of core's dead `LintError` and the SDK's `RunError`;
  `ryo_validate::ValidateError` and the four `ryo_describe` errors in place of core's. The `Remedy` trait and its
  no-wildcard rule are unchanged. ADV: except for `LintError`: it is the SDK's `#[non_exhaustive]` enum, so a match
  outside lint needs one `_` arm, as the tip's `RunError` impl has (decision 6):
  ```
  _ => Next::Report,  @2a207464c:crates/ryo/cli/src/outcome/remedy.rs:96
  #[non_exhaustive]  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/errors.rs:10
  ```
- `linked` (`[new]`, feature `fixtures`): `pub fn linked() -> ryo_language::Languages  @new`, the one list of the
  languages this build links, replacing `linked_connections` and `linked_sdk` (decision 4).

**What the other commands call** (private compositions, against the drafted inbound/validate and inbound/describe
listings): `query validate` -> `ryo_validate::ValidateUseCaseImpl::new(ValidatePorts { check, judge, language })` [changed: RECONCILE 29 Nov (validate's REVIEW 29 Nov item 3): was `ryo_validate::ValidateUseCaseImpl::new(check, lower, languages)`] (validate keeps the
language port, review B)
with ryoql's `CheckService::new(SyntaxService::new(), ryo_relations::CatalogService)` and plan's
`LowerService::new(ryo_operators::CompareService::new(), ryo_relations::CatalogService, ryo_operators::OperatorCatalogService::new())`
(DOMAIN 28 Nov; each behind validate's `ryoql`/`plan` adapter);
`relation list|describe` -> `ryo_describe::{ListRelationsUseCaseImpl, DescribeRelationUseCaseImpl}::new(languages)`,
`languages` being the one `ryo_language::Languages` (it implements `LanguagePort`); `operator list|describe` ->
`ryo_describe::{ListOperatorsUseCaseImpl, DescribeOperatorUseCaseImpl}::new(ryo_operators::OperatorCatalogService::new())`.
At the tip the operator commands call core's unit structs and validate takes core's typecheck and `LanguagePort`.

**Printing `query run`.** The command writes a `ryo_lint::RunReport` straight to its writer. Core's `RowSinkPort` (one
production implementor, this crate's `RowsSchema`) leaves core and is not lint's (lint sheet, decision 5); here it becomes
private code, not a port, and the copy in `rendering.rs` goes. `UNLOCATED` and `Cells::location` (on `CellsService`;
DOMAIN 28 Nov, was the free `location`) still decide how an absent span prints.

**OWNER 28 Nov, no Option.** The one `Option` in the listing was the progress line's layer: present when stderr is a
terminal and `--quiet` was not asked, absent when stderr is a file or a pipe or `--quiet` was asked:
```
pub fn layer<S>() -> Option<impl tracing_subscriber::Layer<S>>  @2a207464c:crates/ryo/cli/src/output/progress.rs:23
if !targets.is_empty() || progress.is_some() {  @2a207464c:crates/ryo/cli/src/timings.rs:93
```
It becomes `layer<S>() -> ProgressLine<impl Layer<S>>`, an enum whose variants name the two cases: `Drawn(layer)` and
`Silent`. `timings::install_with_events` (private) matches them: `Silent` with no diagnostic events installs nothing, [changed: NO-TIMINGS-FLAG 30 Nov: owner "i dont want flags. i want different adapters"]: now the private `output::progress::install` matches them; `timings` is gone
as today. The absent case comes from a flag and the terminal, read once per process; it is the shell reading its own
input, not a contract between crates (no crate imports `ryo_cli`), but it is named all the same. The shape is written
by the cli spec's `output-progress` template, which Tastemaker's and Asymptote's command lines share, so it lands with
the new `idiomatic.arch/cli` version of decision 3. Not in this listing but composed here: lint's two corpus factories
`disk_corpus` and `given_corpus` (inbound/lint api.txt, in place of one `Cf` over an optional root); `query run` only
ever walks a root, so only `disk_corpus` runs (applied 28 Nov, reconcile). At the build, outside this listing: `relation
describe`'s output (tip `resources/relation/describe/schemas.rs:90-94`) reads the reason from describe's
`DoesNotRead(reason)` instead of `(!reads).then(|| reason)`, and the test `outcome/remedy_test.rs:52` writes
`origin: Attribution::Unlocated` for `origin: None`.

**What stops being public**: `linked_connections` and `linked_sdk` (api.txt, NO LONGER PUBLIC).

### 5t. Tastemaker (TM 28 Nov, bead ryo-fmx3.1.13.23.4.104)

Every line obeys the rules of tm-rules.md that reach this crate (`crate-cli` [RECONCILE 29 Nov: was `cli-crate`], `cli`, `command`, `edges-apart`, `distribution-wiring`,
`idiomatic-rust`; tm-entries.md re-points them to the command line's new folder), with the owner's rule over Tastemaker's: the
command line keeps no bare primitive either (the `allowed-paths` exemption for `cli/src/**` goes, tm-entries.md), so the 9 lines
Tastemaker allowed are typed, and V67's flat factories are gone from its compositions.

- `resources::run(RootPath, WorkerCount)` (was `here: String`); `Edge.store: ryo_cache::CacheDirectory` (was `Box<str>`).
- `Outcome::code -> ExitStatus`; `Next::{Fix, Run}(RemedyText)`; `DryRunSwitch::dry_run -> DryRun { Planned, Performed }`;
  `install_with_events(.., &'static [EventName])`; `cases::selects(bool)` goes (a case table writes `Selection` itself). [changed: NO-TIMINGS-FLAG 30 Nov: owner "i dont want flags. i want different adapters"]: no `install_with_events` and no `EventName`: `--timings` is gone
- **Compositions** (`factory-calls`, `import-directions` "directions-composition"): each resource's `composition.rs` builds its use case
  from the full paths, e.g. `ryo_lint::inbound::use_cases::lint::use_case::LintUseCaseImpl::new(LintPorts { load:
  Arc::new(ryo_lint::outbound::load::factory::programs(..)), globs: Arc::new(ryo_lint::outbound::path_globs::factory::globset()) [changed: DATAFLOW 29 Nov: lint's, 5df],
  languages: Arc::new(ryo_language::outbound::language::factory::linked(linked())), .. })`, and
  `ryo_describe::inbound::use_cases::list_operators::use_case::ListOperatorsUseCaseImpl::new(Arc::new(ryo_describe::outbound::operator_catalog::factory::operators(..)))`;
  the domain crates' structs are the pattern's `<Dir>Service`s (DOMAIN 28 Nov, PATTERN.md): `ryo_operators::{OperatorCatalogService, CompareService,
  PrepareService, RunService}` (each `new()`), `ryo_relations::CatalogService` (a unit value), `ryo_ryoql::{SyntaxService, ParseService, CheckService}`,
  `ryo_plan::LowerService`, `ryo_programs::LoadService`; and `operators(..)` takes the catalog as a generic `C: OperatorCatalog`, never `dyn`.

**Files (TM 28 Nov), per the `cli` and `command` specs.**
- `src/main.rs` (`cli-main`), `src/lib.rs`, `src/resources.rs` (`command`, `edge_at`, `run`, the store constant and `store_directory`), `src/edge.rs` (`Edge`).
- `src/resources/query.rs` (the cli spec's `resource` template, an edge spec role: the `QueryCommand` enum and its `run`) and
  `src/resources/query/{run,validate}/command.rs` (`*Arguments`, `run`) + `composition.rs` + `schemas.rs`; `src/resources/query/{run,validate}.rs`
  (`command-module`: mod lines only) [changed: REVIEW 29 Nov: D2: describe dropped (owner: "crate? delete both."): no
  `operator/` or `relation/` files; was "`src/resources/<resource>.rs` .. for `operator/{describe,list}`, `query/{run,validate}`, `relation/{describe,list}`"].
- `src/outcome.rs` (`Outcome`, `ExitStatus`), `src/outcome/remedy.rs` (`Next`, `RemedyText`, `Remedy` and its impls).
- `src/output.rs` (`Format`, `FormatSwitch`, `Spacing`, `Encoded`, `fail`, `panicked`, `present`, `quiet`, `stream`, `unwritten`, `written`),
  `src/output/dry_run.rs` (`DryRunSwitch`, `DryRun`, `planned`), `src/output/progress.rs`, `src/output/schemas.rs` (+ test).
- `src/timings.rs` (`Timings`, `TimingsArgs`, `TimingsGuard`, `TimingsTree`, `install`, `install_with_events`, `EventName`). [changed: NO-TIMINGS-FLAG 30 Nov: owner "i dont want flags. i want different adapters"]: no `src/timings.rs` and no `src/timings/phases.rs`: `--timings` is gone; `src/output/progress.rs` gains the private `install`
- `src/profile.rs` (mod lines, `#[cfg(feature = "profile")]`), `src/profile/service.rs` (the global the `ryo-profile` binary flag: composes `ryo_profile::outbound::instruments::factory::on()` and writes its METER rows after the command; private, so in no listing)  [changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]: superseded: `src/main.rs` (`ryo`, passes `InstrumentsOff`) and `src/bin/ryo_profile/entry.rs (`[[bin]] name = "ryo-profile"`, its path set; an edge `entry`)` (`ryo-profile`, passes `InstrumentsOnAdapter` or the `--tool` adapter); no `src/profile.rs`, no cfg [changed: ON-ADAPTER 29 Nov: owner "simplify it": was `InstrumentsOnService`, an application service over nine adapters]
- `src/languages.rs` (`linked`: the one file that names the nine languages, `no-language-names`' exception), `src/cases.rs` (the case harness).

### 5j. Injection (DI 28 Nov, bead ryo-fmx3.1.13.23.4.114; PATTERN.md rule 3)
Owner, 28 Nov: dependency injection "makes testing so much easier"; the store must be swappable without contract changes. PATTERN.md rule 3: long-lived collaborators go in at `new` as generic parameters (A), one environment trait once a service holds another crate's service or more than three (B), `dyn` only at a boundary crossed once per call or file (C); per-worker state (the worker's store, its dictionary layer) is made from an injected factory into the worker's scratch; a method takes only the entity; only edges name concrete types. Every changed api.txt line is tagged `[changed: DI 28 Nov: ..]` with its old text.

`query run`'s `composition.rs` composes as the SDK now does (SDK sheet 5j): one `ryo_store::Stores::new()` passed to
`ScanUseCaseImpl::new(ScreenUseCaseImpl::new(), RunService::new(), stores.clone())` (through the command's private
`ScanEnv` marker) and to `CrossFileUseCaseImpl::new(languages, Arc::clone(&scheduler), stores)`; `LintPorts` loses its
`stores` field and the closure `move |active| stores.worker(active)` goes; the lint use case is
`LintUseCaseImpl<CliLint>` over the command's private `LintEnv` marker. Only the edges name `Stores`.

**Surface (SURFACE 28 Nov, bead ryo-fmx3.1.13.23.4.115).** Owner, 28 Nov: "the ONLY contracts that we should see are the use cases". api.txt now has three sections. Public lines: 130 before, 3 after (3 USE CASES, 0 PORTS, 0 FACTORIES). 127 lines are listed private, each with its reason. USE CASES: only `resources::command()` and `resources::run(..)`, which the binary's `main` and the cli spec's contract tests call (plus `pub mod resources`). Every other item is private: the six command modules, `Edge`, `edge_at`, `Outcome`, the output formats, progress, timings and the remedies. No other crate imports ryo_cli (import-directions), and its binary and tests reach them in the crate. Its compositions change as the SDK's do.

### 5L. Leaks (LEAK 29 Nov, bead ryo-fmx3.1.13.23.4.134; leaks.md)

Owner, 29 Nov: "we also need to prove that language concepts and benchmark rules have no leaked into any of the ryo crates"; "we dont want an engine built around rules we're benchmarking on". `checks/leaks.py` prints nothing over this crate's listing, pages and every line its moves.tsv carries, read as the builder writes it (a row's `L<n> «old» -> «new»` and `L<n> drop`).
- The replay files that read Tastemaker's rules as their queries (`fixtures/replay/rules.rs`, `replay/governing.rs`,
  `replay/manifests.rs`, `replay/rule_fixtures.rs`) move to the benchmark tool (benchmarks moves.tsv and tests.tsv; their rows
  here are `left-behind: to benchmarks`); the runner drops their `mod` lines (row 178). Comments name no linter or ecosystem
  (rows 29, 34, 162, 178, 189).

### 5df. Data flow (DATAFLOW 29 Nov, bead ryo-fmx3.1.13.23.4.132; dataflow.md)

Owner, 29 Nov: "we need to prove the data flow before we commit." `checks/dataflow.py` (the interface DAG) and the composition probe (`idiomatic-sh-ryo-probe`, cold `cargo check -D warnings`) found what this section changes; each api.txt line is tagged `[changed: DATAFLOW 29 Nov: ..]`. Build 139's mechanisms are moved, not redesigned.

- **The composition's `globs`** is `Arc::new(ryo_lint::outbound::path_globs::factory::globset())` (the path globs moved from
  corpus to lint, dataflow.md D19); was `ryo_lint::outbound::path_globs::factory::path_globs(ryo_corpus::outbound::path_globs::factory::globset())`.

### 5r. Re-review (REVIEW 29 Nov, bead ryo-fmx3.1.13.23.4.160; review.md beside this sheet)

Where this section and sections 5, 5t, 5j, 6 or 7 differ, this section holds. It is build 139's wiring moved (the tip's
`query run` through the SDK's entry, main's `composition.rs` shape), written against the listings as they stand after
their own re-reviews: lint's `RowsUseCase` (lint api.txt `rows::interface`), scheduler's `WorkersToStartUseCase`,
programs' `LoadService::new(E::Parse, E::Lower, E::Profile)` [superseded: PROFILING 29 Nov: O2: now `LoadService::new(E::Parse, E::Lower, E::Instruments)`, the kit in the ledger's place] [changed: VERIFY 29 Nov: marked superseded], ryoql's `SyntaxService::new(E::Operators)`, and lint's
`LintError::Rule` (only validate's `Refused` becomes it). It is the same `LintPorts` the SDK's section 5r composes, with
this crate's own marker names, `discard()` for the cache and its own language list (decision 1: the two edges share nothing).

**`query run`** (`src/resources/query/run/composition.rs`, the one file of the command that names a factory):
1. `pool(edge) -> Pool`: `workers = WorkersToStartUseCaseImpl::new(edge.machine).workers_to_start(WorkersAsked(0))` (the
   tip's `workers_to_start(WorkersAsked(0), edge.machine)`, command.rs:41-44 at 2a207464c), then
   `scheduler: Arc<dyn SchedulerPort> = Arc::new(ryo_scheduler::outbound::scheduler::factory::rayon(workers))`, once per
   process; `Pool { scheduler, workers }` is a private struct (no tuple).
2. `build(edge, budget: MemoryBudget, pool: Pool) -> Composed`: `languages = crate::languages::linked()` (decision 4, the one
   list), `port: Arc<dyn LanguagePort> = Arc::new(ryo_language::outbound::language::factory::linked(languages))`, and
   `stores = ryo_store::Stores::new()`, once; a clone to the scan, the original to the cross-file (row 54).  [changed: RECHECK-SHARED 29 Nov: N52: now `ryo_store::Stores::new(ColumnPoolService::new(), kit.clone())`, the pool and the kit through `new`; `LocateService::new(kit.clone())` into execute and cross-file (N49)]
3. Six private marker types, defined once in this file and named by no library crate (PATTERN.md section 7); `query
   validate` reaches the three it needs as `crate::resources::query::run::composition::{CliSyntax, CliLower, CliCheck}`:
   `CliSyntax: SyntaxEnv { Operators = OperatorCatalogService }`;
   `CliLower: LowerEnv { Compare = CompareService, Catalog = CatalogService, Operators = OperatorCatalogService }`;
   `CliLoad: LoadEnv { Parse = ParseService<SyntaxService<CliSyntax>>, Lower = LowerService<CliLower>, Profile = ProfileService }`; [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]
   `CliCheck: CheckEnv { Syntax = SyntaxService<CliSyntax>, Catalog = CatalogService }`;
   `CliScan: ScanEnv { Stores = ryo_store::Stores, Screen = ScreenUseCaseImpl, Run = RunService }`;
   `CliLint: LintEnv { Scan = ScanUseCaseImpl<CliScan>, Receive = ReceiveUseCaseImpl, CrossFile = CrossFileUseCaseImpl<ryo_store::Stores> }`.
4. `LintPorts<CliLint>`, each field built once:
   - `languages: Arc::clone(&port)`;
   - `load: Arc::new(ryo_lint::outbound::load::factory::programs(LoadService::<CliLoad>::new(ParseService::new(SyntaxService::new(OperatorCatalogService::new())), LowerService::<CliLower>::new(CompareService::new(), CatalogService, OperatorCatalogService::new()), ProfileService::new())))`; [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]
   - `screens: Arc::new(ryo_lint::outbound::screens::factory::screen(Box::new(PrepareScreensUseCaseImpl::new())))`;
   - `population: Arc::new(ryo_lint::outbound::population::factory::project(Box::new(ProjectPopulationUseCaseImpl::new(Arc::clone(&port)))))`;
   - `scan: ScanUseCaseImpl::<CliScan>::new(ScreenUseCaseImpl::new(), RunService::new(), stores.clone())`; `receive: ReceiveUseCaseImpl::new()`;
     `cross_file: CrossFileUseCaseImpl::new(Arc::clone(&port), Arc::clone(&pool.scheduler), stores)`;
   - `disk_corpus: Box::new(move |root, given| Box::new(ryo_corpus::outbound::corpus::factory::ignore(RootPath(root.0.clone()), given, edge.skipped.clone())))` [changed: FIXES 29 Nov: pick 5's fix applied to corpus: the corpus's own `CorpusPort`, boxed with no wrapper; was wrapped by `ryo_lint::outbound::corpus::factory::corpus`]
     (`edge.skipped`: the linked languages' skipped directories, `Languages::skipped`'s keys, and the store directory, as `edge_at` builds them today);
   - `given_corpus: Box::new(|given| Box::new(ryo_corpus::outbound::corpus::factory::memory(given, GivenProjectInventory::default())))` [changed: FIXES 29 Nov: pick 5's fix applied to corpus: the corpus's own `CorpusPort`, boxed with no wrapper; was wrapped by `ryo_lint::outbound::corpus::factory::corpus`]
     (never called: `query run` always walks a root; `LintPorts` names both);
   - `globs: Arc::new(ryo_lint::outbound::path_globs::factory::globset())`;
   - `cache: Arc::new(ryo_cache::outbound::cache::factory::discard())` (`query run` keeps nothing) [changed: PICKS 29 Nov: pick 5: was wrapped by `ryo_lint::outbound::cache::factory::cache`];
   - `scheduler: pool.scheduler` and `workers: pool.workers`.
5. `rows = RowsUseCaseImpl::new(RowsPorts { lint: ports, memory: Arc::new(ryo_lint::outbound::memory::factory::sysinfo(budget)) })`;
   `budget` is `MemoryBudget::Machine` for `--memory-budget 0` and `MemoryBudget::Bytes(n)` otherwise (the tip's
   `schemas::memory`). `validate = ValidateUseCaseImpl::new(ValidatePorts { check: Arc::new(ryoql(CheckService::<CliCheck>::new(SyntaxService::new(OperatorCatalogService::new()), CatalogService))), judge: Arc::new(plan(LowerService::<CliLower>::new(CompareService::new(), CatalogService, OperatorCatalogService::new()))), language: Arc::clone(&port) })`.
   `Composed { rows, validate }` is a private struct holding both as `impl RowsUseCase` and `impl ValidateUseCase`.

**The command** (`src/resources/query/run/command.rs`): `run(arguments, edge)` checks the texts through its schemas (each
`--text` a `RyoQlQuery::try_from(QueryText(..))`, refused before anything is built, as the tip's `schemas::request`),
builds `pool(edge)` and `build(edge, budget, pool)`, and calls the private
`answered(rows: &impl RowsUseCase, validate: &impl ValidateUseCase, texts: &[String], request: RunRequest, edge: &Edge, out: Box<dyn Write + Send>) -> Result<(), RunSchemaError>`.
`answered` calls `rows.rows(request)` once, `RunRequest { root: PathBuf::from(&*edge.start.0), queries, limit: RowLimit(arguments.limit) }`.
On `Err(LintError::Unrunnable { id, reason })` it reads the query's place from `id` (the place from 1, as the tip numbers
rules: `(place + 1).to_string()`, sdk query/run/entry.rs:33), asks `validate.validate(ValidateRequest { observations: Vec::new(),
text: <that text as a RyoQlQuery>, hosted: Vec::new() })`, and answers `LintError::Rule { id, error }` for `Err(Refused { error })`;
every other answer (`Uncompilable`, `UnknownKind`, `Ok`) leaves `Unrunnable { id, reason }` (lint api.txt `LintError::Rule`,
FACT 29 Nov). The texts are the command's own arguments, so nothing is copied for this. On `Ok(report)` it prints the
`RunReport` as the edge's format prints it (`output/schemas.rs`, the private writer that replaced core's `RowSinkPort`).
`query run` hosts no relations, so the request's declarations are empty; if lint's listing takes the SDK's requested
`RefusalPort` (edges/sdk sheet 5r), this crate composes the same port and the after-call wording goes (review.md, "Needs other crates").

**`query validate`** (`src/resources/query/validate/composition.rs`): `linked()`, `port`, and the same `ValidateUseCaseImpl`
as step 5, over `CliSyntax`, `CliLower`, `CliCheck` from the run composition; `validate(request)` once.

**The tests' seam (C7).** `answered` is what the command's tests drive: `query_run_crosses_lint_once` hands it a fake
`RowsUseCase` (an `AtomicU32` call counter and a fixed `RunReport`, a few lines) and asserts one call and one print;
`an_unrunnable_query_is_worded_by_validate` hands it a fake answering `Unrunnable { id: "2", .. }` over two texts and a fake
`ValidateUseCase` that records the text it is asked and answers `Refused { error }` (then `UnknownKind`), and asserts
`Rule { id: "2", error }` (then `Unrunnable`) and that the second text was asked; `query_run_composes_one_scheduler` calls
`build(edge, MemoryBudget::Machine, Pool { scheduler: Arc::clone(&recording), workers })` with a recording `SchedulerPort` and
asserts `Arc::strong_count(&recording) == 3` (the test's own, `LintPorts.scheduler`, the cross-file use case's); the 45
frozen answers run the real composition.

**The crate's own integration tests (A4, A5).** The replay suite's `tests/fixtures/replay/base.rs` and `tests/replay/languages.rs`
(an integration-test target, outside the library) call `ryo_cli::linked()` in place of `linked_sdk()`, and base.rs's `store_at`
read `ryo_cli::resources::edge_at(..).store`, `ryo_cli::output::Format::Quiet` and values' `MachineWorkers` at the tip (base.rs:79-88).
A `pub(crate)` item is out of their reach, so two items are public, behind the test-only `fixtures` feature (the tip's own gate
on `linked_connections`; `test-only-features` keeps it out of release, G4): `ryo_cli::linked() -> ryo_language::Languages`, and
`ryo_cli::resources::store_directory() -> ryo_cache::CacheDirectory` (the store directory `edge_at` puts in `Edge.store`, from the one
private constant), `linked` from `src/languages.rs` and `store_directory` from `src/resources.rs`, each named at its own path in api.txt. base.rs's `store_at(root)` becomes `sdk::Cache::At(root.join(&*ryo_cli::resources::store_directory().0))`; `edge_at`,
`Edge` and `Format` stay private. Owner, 28 Nov: "except anything that might need to be public".

**Files (5t, revised: describe dropped).** `src/main.rs` (`cli-main`), `src/lib.rs` (`pub mod resources;`, the private modules,
and `#[cfg(feature = "fixtures")] pub use languages::linked;`; `store_directory` sits in the public `resources` module under the same `cfg`), `src/resources.rs` (`commands`:
`command`, `run`, `edge_at` and the private store constant), `src/edge.rs`; `src/resources/query.rs` (the cli spec's `resource`
template: its two `mod` lines, `QueryCommand` and its `run`, an edge spec role, checklist D2); `src/resources/query/run.rs`
and `src/resources/query/validate.rs` (`command-module`: `mod` lines only); `src/resources/query/run/{command,composition,schemas}.rs`
and `src/resources/query/validate/{command,composition,schemas}.rs` with their `*_test.rs`; `src/outcome.rs`, `src/outcome/remedy.rs`,
`src/output.rs`, `src/output/{dry_run,pager,progress,schemas}.rs`, `src/timings.rs`, `src/timings/phases.rs`, `src/languages.rs` [changed: NO-TIMINGS-FLAG 30 Nov: owner "i dont want flags. i want different adapters"]: no `src/timings.rs` or `src/timings/phases.rs`
(`linked`), `src/cases.rs`; no `src/resources/{operator,relation}*`.

**Waiting on other crates (listed in review.md):** operators' `ProfileService` is to go into execute, project and lint through [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]
their `new` and programs' `BindService` into execute's `ScanEnv` (operators and programs REVIEW 29 Nov); neither listing takes
them yet, so this composition passes `ProfileService::new()` to the load only. The reconcile pass adds them here in the [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]
same edit that adds them to those listings and to the SDK's composition.

## 6. Proof it brings

- **Carried as they are** (path changes only): the unit tests of `outcome` (4), `output` and its parts (22),
  `timings` (14), the command and schema tests of operator and relation (12); `tests/command_line.rs` (7), [changed: NO-TIMINGS-FLAG 30 Nov: owner "i dont want flags. i want different adapters"]: the 14 `timings` tests are dropped (tests.tsv): `--timings` is gone
  `tests/command_tree.rs` (11) with `surface.txt`, `tests/readme.rs` (1); these are generated or placed by the cli spec.
- **Restated** (they name a type that moves): `outcome/remedy_test.rs` (8: core's and the SDK's errors become lint's,
  validate's, describe's); `query/run/command_test.rs` (5, with the 45 frozen answers, which must still match byte for
  byte; they are now the byte gate of `LintUseCase::rows`'s table, review B8) and `query/run/schemas_test.rs` (3); `query/validate/*_test.rs` (4); `languages_test.rs` (2: one list).
- **The replay suite** (61 tests): restated only in `base.rs` and `languages.rs`, which call `linked` in place of
  `linked_sdk`. It keeps linting through the SDK's `Linter::new`/`lint` as a dev-dependency, which the allowlist permits
  (decision 5).
- **From main**: `tests/smoke.rs` (main's crates.io smoke, `test = false`) replaces the tip's `../distribution` test and
  bench entries, as cli spec 0.13.0 places it:
  ```
  name = "distribution"  @2a207464c:crates/ryo/cli/Cargo.toml:103
  ```
- **Missing**: a test that `query run` builds no SDK type (the `edges-apart` rule covers the manifest; nothing covers a
  dev-dependency leaking into `src`; `fixtures-only-in-tests` is the nearest).
- [changed: REVIEW 29 Nov: I3, I4, C7: tests.tsv holds 167 rows: 117 carried, 32 restated, 4 new, 14 dropped (describe). Run
  by default in this crate: 141 (167 less the 14 dropped, the 6 smoke rows, which are main's 3 tests of `tests/smoke.rs`,
  `test = false`, run at release, decision 8, and the 6 distribution rows kept in place under `crates/ryo/distribution`,
  decision 7). The 4 new tests drive the command through the seam of section 5r (fakes of `RowsUseCase`, `ValidateUseCase`
  and `SchedulerPort`); the query run tests restated name `RowsUseCase::rows`, not `LintUseCase::rows`.]

## 7. Perf gains it carries

Rows of `perf-gains.tsv` whose crate column names cli: 37 and 52. [changed: REVIEW 29 Nov: F1: the crate column names
edges/cli in rows 37 and 54 (perf-gains.tsv lines 38 and 55); row 52's names edges/sdk and inbound/lint, so it is room here, not
a gain carried. Row 54 (per-worker memory budget, `PoolBudget::for_workers`) is KEPT BY the composition of section 5r: one
`ryo_store::Stores::new()` handed to `ScanUseCaseImpl::new` (a clone) and `CrossFileUseCaseImpl::new`, and lint hands each job's  [changed: RECHECK-SHARED 29 Nov: N52: now `ryo_store::Stores::new(ColumnPoolService::new(), kit.clone())`, the pool and the kit through `new`; `LocateService::new(kit.clone())` into execute and cross-file (N49)]
active worker count as the `WorkerShare` (store review S3; lint's `LintPorts.workers`); no closure over `stores.worker(active)`
(DI 28 Nov). The paragraphs below that name that closure are the record.]

- **Row 37** (allocator swap; jemalloc -14 to -17% whole process, `engine/STATE.md:3366`). The command-line part is that
  the binary picks the allocator and no library does:
  ```
  static GLOBAL: tikv_jemallocator::Jemalloc = tikv_jemallocator::Jemalloc;  @2a207464c:crates/ryo/cli/src/main.rs:22
  static GLOBAL: tikv_jemallocator::Jemalloc = tikv_jemallocator::Jemalloc;  @f4ae3bd802:crates/ryo/cli/src/main.rs:22
  static GLOBAL: tikv_jemallocator::Jemalloc = tikv_jemallocator::Jemalloc;  @2a207464c:crates/ryo/cli/tests/replay/main.rs:34
  ```
  KEPT BY: `main.rs` moves path-only; the cli spec's `cli-main` template requires these statics on both sides (a main
  without them is a `cli-main#template` finding, cli spec 0.13.0 CHANGELOG line 49). The pools (columns, tables,
  per-file buffers) are the store's; ADV: the command line hands lint one `Stores::new()` and the closure
  `move |active| stores.worker(active)`, and lint opens each store on the job's own thread with that job's active
  worker count (store review S3), so tables are released on the worker that made them and the share is the tip's. The
  earlier draft's "one `Stores` per call with the call's worker count" divided by the wrong count (row 54).
- **Row 52** (Tastemaker's check: teardown skipped by forgetting the composed services after the output; CPU 52.4 ->
  29.7 s). Its files are Tastemaker's command line and adapter, not Ryo's: Ryo's command line has no `mem::forget` or
  `process::exit` today (grep of `crates/ryo/cli` at the tip). KEPT BY / ROOM: each command composes its own use case
  inside its own `composition.rs` and drops it when `run` returns, so forgetting it after the answer is written would
  land in this crate alone. ADV: `query run` composes `ryo_cache::discard()` (the earlier draft's `memory()` would keep
  every record in the process for nothing), so nothing waits on a teardown to reach disk
  (lint's contract: every record on disk before `lint` returns). Not proposed now: not measured for `ryo`.
- **Aim 3, the history.** Under this draft the changes of section 10.3 that would have landed inside the command line
  alone: the binary's allocator (row 37's `main.rs` part), and a teardown skip like row 52's. The 26 Nov move of
  `query run` onto the executor (7360de99c4, 2bde413a94; no figure of its own) crossed the command line and the SDK; with
  decision 2 it lands in inbound/lint alone. Still crossing into this crate: any change that adds or changes a part of
  `ryo_lint::LintParts` (row 54's per-worker stores, row 13's parked frozen plan shared by every worker, a cache mode as
  in rows 2, 14 and 53): the command line composes, so it edits its `composition.rs`, as the SDK edits its own. That is
  the agreed price of composing at both edges; it touches no other crate.

## 8. Benchmarks that cover it

- **The three linter benchmarks** (Python Ruff, TypeScript Oxlint, Rust Clippy) and `benchmark-collector`: they call
  nothing in this crate today (no manifest depends on `idiomatic-sh-ryo`; they lint through the SDK) and nothing after.
  The allocator they run under is the collector's own, not this binary's.
- **The `commands` bench** (tip only): six workloads, one per command, CPU per round in Bencher format, run by Asymptote's
  `performance` tool:
  ```
  run = ["cargo", "bench", "--locked", "--workspace", "--bench", "commands"]  @2a207464c:crates/ryo/asymptote.toml:211
  ```
  It reaches for `ryo_cli::resources::edge_at`, `ryo_cli::output::Format::Quiet`, `ryo_cli::outcome::Outcome::Success`,
  the six `command::run` and their argument types, and, outside the crate, `ryo_language::...::RootPath` and
  `ryo_values::...::MachineWorkers(1)`. Main deleted it (cli spec 0.13.0, "owner, option 1"). Since the new branch takes
  main's five commits, the draft has no `commands` bench and keeps no public item for it. Four lock files under
  `crates/ryo/.asymptote/operations/` name `query/run` or `operator/list` (not read); they go with the bench. If the
  owner wants it back, every path it calls is still public under this draft, with `RootPath` and `WorkerCount` from
  their new crates.
- **The smoke test** (main's `tests/smoke.rs`, run when named): it runs the installed binary, `query run` of a comment
  query over one `smoke.rs`; it calls no item of the library.
- **The replay suite**: correctness, not speed; it lints through the SDK and links what the command line links.

## 9. Checks

IMPORTS: lint, validate, language, corpus, cache, scheduler, store, programs, ryoql, plan, operators, tree, screen, execute, project, relations, table, languages, measure, profile (profile: used only by the package's second binary `ryo-profile`, never by the library or the `ryo` binary, [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]; was: optional, behind the feature `profile` only, off by default; OPT-IN 29 Nov, owner: "they can turn it on if they want sure but the default must not be that"; describe dropped 29 Nov, owner: "crate? delete both."; measure: the edge composes `ryo_measure::InstrumentsOff` for every build and has no metered build by settlement 6; [changed: SIMPLER 29 Nov: owner "simplify it"])
[changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: was `ryo_scheduler::GateKit` (every slot Off but RunCounters, O8); now `AllOff` in the product and every gate image, build 139's clock keys read in the measuring images (profiling.md 1.7)] (on the IMPORTS line above: the edge composes `InstrumentsOff`) [changed: SIMPLER 29 Nov: owner "simplify it"]
[changed: RECHECK 29 Nov: N57, N58: the line above said the edge composes `MeterOff` and `MeterClock`, the withdrawn meter design's names]
[changed: PROFILING 29 Nov: IMPORTS + measure: the edge composes the meter every service takes through `new` (domain/measure)]
CROSSED: per request

- The direction table lets an edge import inbound and the factories of what it composes. Of the list, only `lint`,
  `validate` and `describe` are called; the rest are named in compositions (`query run` composes lint's parts) and, for
  `relations` and `table`, in printing an absent span. `languages` is the nine language crates, each optional behind its
  feature, as today. No other edge: the SDK is a dev-dependency only, for the replay suite. [changed: REVIEW 29 Nov: D5:
  describe is dropped; the use cases called are lint's `RowsUseCase`, validate's `ValidateUseCase` and scheduler's
  `WorkersToStartUseCase` (section 5r); `project` is the package `idiomatic-sh-ryo-cross_file`; check-graph.py, 29 Nov: 21 sheets, 0 failures]
- No layout word in a signature: none of the 58 items names a table, column, row slot or store type.
- Crossed once per command run: one composition, one use-case call, one print. Nothing in this crate runs per file.
- check-graph.py, run on 28 Nov once the languages sheet appeared: 21 sheets, 0 failures.

## 10. Decisions for the owner

1. **The command line composes `query run` itself, or calls the SDK.** Example: at the tip
   `let report = ryo_sdk::query::run(` (command.rs:50) with the SDK as a normal dependency (Cargo.toml:22), against
   `edges-apart` (tastemaker.toml:36); on main the command built core's lint use case with fourteen ports
   (composition.rs:23-91). Why: two edges that share nothing is the existing rule, and "built in the SDK and again in
   the command line" is Appendix A section 2. What we get: the command line names 15 Ryo crates in its composition
   instead of one, and a constructor change in `LintParts` is made in both edges. My pick: compose here, as main did.
   Accepted 29 Nov (owner: accept all picks for now): the command line builds `query run` itself, as the released version did.
2. **Where `query run`'s table is shaped.** Example: the tip's SDK `query::run` (entry.rs:20-106) turns texts into rules,
   checks the headings a second time, runs the lint and turns findings back into rows with `rule`, `line` and `column`;
   main did the same split between the command (texts to rules, schemas.rs:74-110) and core's lint (rows of the rules'
   columns). The lint draft's `rows` (its decision 2) answers a `LintReport` and a total, and the SDK draft keeps the
   shaping as "the edge's own" (`ryo::query::RunReport`, edges/sdk api.txt line 113). Why: with decision 1, that
   shaping (about 85 lines) would be written twice, in the SDK and here, and a change to how `query run` answers would
   cross both edges. What we get: one place; both edges only print. My pick: ask the lint sheet to answer the finished
   table from `rows` (columns, rows of `Slot`, total, shown, unread), taking the root and the query texts; this crate
   then prints only. If the owner keeps the SDK draft as it is, this crate carries its own private copy of the shaping
   (main's split: texts to rules here, as schemas.rs:74-110 did) and nothing in api.txt changes. **Settled by review B8:**
   lint's `rows` takes `RunRequest { root, queries, limit }` and answers the finished `RunReport`; the SDK re-exports it
   under the names users write; this crate prints.
3. **Keep the surface the cli spec writes (58 items), or cut it with a new spec version.** Example: `output::present`,
   `timings::install`, `outcome::remedy::Remedy` and the six `command::run` are `pub` because the spec's templates write
   them so, and the generated contract tests name `ryo_cli::resources::command()` (command_line.rs:14). The smallest
   surface the callers need is 3 items (`resources::run`, `resources::command`, `edge_at`) plus test support. Why: the
   spec is shared by Ryo's, Tastemaker's and Asymptote's command lines; changing it is a new version of a shared
   definition for all three. What we get by keeping: no Tastemaker work, and no cost to modularity, since no crate may
   import `ryo_cli`. My pick was: keep it; do not cut a spec version for this build. **The review recommends the
   opposite** (section C, cli row: "smallest need is 3 items; the spec templates force the rest: cut with a new spec
   version"). You decide. The listing stays at 58 items until a new `idiomatic.arch/cli` version exists, because the
   generated contract tests name the tree by path; with that version it cuts to `resources::run`, `resources::command`,
   `edge_at` and the test support, and Tastemaker's and Asymptote's command lines take the same version.
   Accepted 29 Nov (owner: accept all picks for now): keep the surface the cli spec writes (the sheet's own pick: no new `idiomatic.arch/cli` version for this build).
   [changed: PICKS 29 Nov: pick 10 (cli 21.9): superseded by decision 9 (cli spec 0.14.0)]
4. **One language list.** Example: `linked()` (languages.rs:25), `linked_connections()` (:40), `linked_sdk()` (:72) and
   `skipped()` (:97), all written by `build.rs`. Why: three lists of one thing, two of them public for tests. What we get:
   one `connections()` building `ryo_language::Languages`, the skips read from each connection's walk engine
   (`WalkEngine::skips`, outbound/language api.txt line 95), one test-support function `linked()`. My pick: one list;
   `build.rs`'s generated text changes with it. ADV: `LanguagePort` is implemented for `Languages` only, and `query run`
   hands a port to lint (`LintParts.languages`), project and validate; the language listing has
   `impl LanguagePort for Arc<L>` and `for &L` (SYS 28 Nov), so the composition calls `connections()` once per process
   and shares the list.
   Accepted 29 Nov (owner: accept all picks for now): one language list.
5. **Where the replay suite lives.** Example: 61 tests in `tests/replay/` that lint through `ryo_sdk::Linter` (111 SDK
   paths), placed in the command line by the cli spec's `replay-suite` template (the same entry at 0.13.0 not checked): FACT 29 Nov: checked: main's `tastemaker/specs/cli/0.13.0/spec.toml:25` (f4ae3bd802) has the same entry, template, file, exclude and count, plus a description.
   ```
   { template = "replay-suite", file = "tests/replay/{suite}.rs", exclude = ["tests/replay/main.rs"], count = { min = 0 }  @2a207464c:tastemaker/specs/cli/0.12.3/spec.toml:24
   ```
   Why: what they prove is lint's behaviour through the SDK's call, not the command line's ("tests live in the owning
   crate"). What we get by keeping: no spec change, no move during the build; the cost is a dev-dependency on the SDK.
   My pick: keep them here, restated only where they name `linked_sdk`. Made 28 Nov (owner: make it now): they stay in
   the command line (no spec change, no move); nothing is moved afterwards.
6. **ADV: `ryo_lint::LintError` keeps the SDK's `#[non_exhaustive]`, or not.** Example: the tip's
   `impl Remedy for ryo_sdk::query::RunError` ends in `_ => Next::Report` (remedy.rs:96) because `RunError` is
   `#[non_exhaustive]` (sdk query/run/errors.rs:7); the SDK's `LintError` is too (lint/errors.rs:10), and the SDK
   re-exports lint's. Why: `remedy.rs` denies `clippy::wildcard_enum_match_arm` so a new variant does not compile until it
   has a next step; a non-exhaustive foreign enum cannot be matched without a wildcard, so that guarantee is lost for the
   one error `query run` ends with. What we get: exhaustive, the command line names all 17 variants and a new one fails
   its build, but SDK users lose additive variants; non-exhaustive, SDK users keep them and the command line keeps one
   `_ => Next::Report` arm. My pick: keep `#[non_exhaustive]` (a published SDK type) and the one arm, as at the tip;
   `remedy_test.rs` names every variant known today so a new one shows as `Report` in review.
   Accepted 29 Nov (owner: accept all picks for now): `LintError` stays open (`#[non_exhaustive]`); one catch-all arm; a test names every variant known today.
7. **The tip's distribution proof (UNKNOWNS.md U11-01).** Example: six tests of `crates/ryo/distribution/target_test.rs`,
   `proof/contract_test.rs` and `proof/summary_test.rs` prove what main's `tests/smoke.rs` does not (registries have targets
   and are declared, findings mismatches refused whatever the speed, dependencies isolated, symlinks cannot escape, a summary
   independent of order). **Recommend: keep it in place until release work (distribution last); it costs nothing at runtime.**
   Accepted 29 Nov (owner: sure.): kept in place (tests.tsv, the six rows carried) until release work.
8. **The three cargo smoke tests (UNKNOWNS.md U11-02).** Example: `registries/cargo/smoke_test.rs` is restated onto main's
   `tests/smoke.rs`, which is `test = false`, so they stop running in the suite. **Recommend: release-only, as the cli spec
   places it.**
   Accepted 29 Nov (owner: sure.): release-only.
9. **REVIEW 29 Nov: the `idiomatic.arch/cli` version the listing needs.** Example: the cli spec 0.13.0 templates write the
   files whole, `pub fn layer<S>() -> Option<impl tracing_subscriber::Layer<S>>` (`output-progress`), `pub const fn code(self) -> u8`
   (`outcome`), `pub const fn dry_run(self) -> bool` (`output-dry-run`), `pub enum Outcome`, `pub mod remedy`
   (f4ae3bd802:tastemaker/specs/cli/0.13.0/templates/). This listing, by the owner's later rules, has `ProgressLine { Drawn, Silent }`
   (OWNER 28 Nov no Option), `ExitStatus`, `DryRun`, `RemedyText`, `EventName` (TM 28 Nov, "no exemption for the command line")
   and everything but `resources::{command, run}` `pub(crate)` (SURFACE 28 Nov, "the ONLY contracts that we should see are the
   use cases"). Decision 3's accepted pick ("keep the surface the cli spec writes; no new `idiomatic.arch/cli` version for this
   build") cannot hold beside them: under 0.13.0 the DONE WHEN `tm check` line fails on every one of those files. Why: the
   owner's rules are the later and the general ones; the spec is a Tastemaker asset, which agents change without an owner gate.
   What we get: a new `idiomatic.arch/cli` 0.14.0 whose templates write this listing's shapes, locked by Ryo's `tastemaker.lock`
   alone; Tastemaker's and Asymptote's command lines keep 0.13.0 until they move (no work order edits `crates/tastemaker`,
   gate-outcome.md). **Recommend: 0.14.0 for Ryo's command line only, drafted in tm-entries.md section 4 by the reconcile pass;
   decision 3 reads "superseded by decision 9".**
   Accepted 29 Nov (owner: "sure whatever those look fine"): a new version, `idiomatic.arch/cli` 0.14.0, whose templates write this listing's shapes (`ProgressLine { Drawn, Silent }`, `ExitStatus`, `DryRun`, `RemedyText`, `EventName`, Ryo's typed `Edge`, every item but `resources::{command, run}` `pub(crate)`), locked by Ryo's `tastemaker.lock` alone (tm-entries.md section 4); Tastemaker's and Asymptote's command lines keep 0.13.0 until they move. Decision 3 now reads "superseded by decision 9".

## 11. Not checked

- The languages sheet appeared at the end and was not read; each language's `linked() -> LanguageConnection` is
  Appendix A 3.21's claim. The scheduler has an api.txt (read) and no sheet. The SDK has an api.txt and no sheet. Of the lint,
  validate and describe sheets only the parts named here were read (their listings, lint's decisions 2 and 5,
  validate's constructor); they appeared while this sheet was being written.
- Whether Tastemaker passes at the tip (the `edges-apart` finding of section 3 is from reading, not from a run). No test,
  bench or check was run.
- Tastemaker's and Asymptote's command lines against the cli spec (decision 3 assumes they follow it; not read). FACT 29 Nov: read: all three products' `tastemaker.toml` hold their command line to the same spec, `{ spec = "idiomatic.arch/cli", include = ["cli"] }` (asymptote line 32, ryo line 115, tastemaker line 34 at 2a207464c, each with its own library, product and `writes`); decision 3 was accepted as "keep the surface, no new spec version", so neither command line changes. [changed: FACT 29 Nov: was "not read"]
- The four `.asymptote/operations/*.lock` files that name `query/run` or `operator/list`: not opened. FACT 29 Nov: opened at 2a207464c: each is a `[[perf]]` lock record of the `performance` tool, `benchmark = "query/run"` (2e893bfb.., febd5e64..) or `"operator/list"` (c7bc9615.., cc3a903d..), measure `cpu-ms` (e.g. `best = 1.899` for query/run): bench ratchets that go with those benches. [changed: FACT 29 Nov]
- `build.rs` in detail (only its doc comments): how its generated text changes for decision 4. FACT 29 Nov: read (164 lines at 2a207464c): it writes `src/languages.rs` from four text constants, `HEAD` (`linked`, `linked_connections`, the start of `connections`), `TAIL` (the start of `linked_sdk`), `SDK_TAIL` (the start of `skipped`) and `END`, with three lines per language between them (a `handles!` push into `connections`, an SDK `Language` push into `linked_sdk`, a `skips!` extend into `skipped`). Under decision 4 `TAIL`, `SDK_TAIL` and two of the three per-language lines go: `connections()` builds `ryo_language::Languages`, `linked()` is the one test support, the skips are read from each connection's walk engine, and the imports name `ryo_language`, not `ryo_core`. [changed: FACT 29 Nov: was "only its doc comments"]
- `timings.rs`, `output/pager.rs`, `output/progress.rs` bodies: read only for what they import (tracing, indicatif;
  no Ryo crate).
- The replay suite's 61 tests one by one: counted, and their crate paths counted, not read. FACT 29 Nov: the 61 are `#[test]` of `crates/ryo/cli/tests/replay/*.rs` (60) and `tests/fixtures/replay/spans.rs` (1) at 2a207464c; each has one row in edges/cli/tests.tsv: 57 carried and 3 restated (tests-coverage.tsv), and the fixture's `composed_span_witness_checks_both_boundaries_and_nonempty_extent` restated (tests.tsv:95; tests-coverage.py skips `tests/fixtures/`). [changed: FACT 29 Nov: was "not read"]
- Whether `ryo_store::Stores` implements `ryo_table::Tables` as `LintParts` needs: the store sheet's claim; UNPROVEN
  until the table spike passes. ADV: the store's `Store` is not `Send` by design (store review S4); lint's adversarial
  review dropped the `Send` bound, so the composition type-checks on paper; not compiled.
- The review's count for this crate is 122 (its `pub`/`impl` lines above `# NO LONGER PUBLIC`, which include the 24
  modules and enum variants); this sheet counts 58 items and 24 modules. Not reconciled line by line.
- Whether `LintUseCase::rows`'s table, built from `Programs::emit` rather than the SDK's second heading check, matches
  the 45 frozen answers byte for byte: not run (lint sheet section 11).
- Line counts exclude `benches/` and `tests/`; the plan's 3,344 for the tip differs from my 3,319 by method (not
  reconciled).

## RECONCILE 29 Nov (bead ryo-fmx3.1.13.23.4.164; the other crates' re-reviews, reconcile.md)

Applied to this crate from the other crates' "Needs other crates" lists. Where a line above says otherwise, this section holds; the listing (api.txt) carries each change in a `[changed: RECONCILE 29 Nov: ..]` tag.

- The composition (sheet 5r) as the SDK's above, plus `ryo_python::linked` (the command line links its languages), `WorkersToStartUseCaseImpl::new(machine)` with `.workers_to_start(asked)` where it called the free `workers_to_start`, and lint's `refusal` as `Arc::new(CliRefusal(validate))` over its `ValidateUseCaseImpl` (`answered` drops its after-call wording of `Unrunnable`). IMPORTS gains `tree`. moves.tsv: scenarios.rs and the replay rule are left behind to benchmarks; governing.rs (35-81) and manifests.rs (6-11, 33-55, 108-141) carry the inline-query tests and `workspace()`; main.rs keeps `mod governing;`/`mod manifests;`; base.rs drops `mod rules` and `parameter`; the workspace members list the three linter-bench packages. tests.tsv: the 18 scenario rows go, the three inline-query tests are carried. tm-entries.md: the alias is `crate-cli`, the cli line takes main's `probe` and `languages`; the cli spec 0.14.0 draft is DECIDED (PICKS 29 Nov, owner: "sure whatever those look fine"; was WAITING) 21.9. check-files.py admits the cli spec's `resource` and `command-module`.

## PROFILING 29 Nov (bead ryo-fmx3.1.13.23.4.166.21; locked spec profiling-beads/21-cli.md; PATTERN.md section 9)

Composes the kit (no point of its own); see the work order's PROFILE item.

No point here (one line per place: per cell, per row, per element or per token; measured out of process by crate):
- one cell rendered: none: per-cell

Swappable parts injected through `new`: the kit the command line composes (`InstrumentsOff` by default; `ryo_profile::outbound::instruments::factory::on()` under the `ryo-profile` binary in the `profile` build, [changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that"]); `--timings` tree (the user's own timing view, a tracing subscriber); the global allocator. [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]: superseded: the binary's `main` picks the adapter (`ryo`: `InstrumentsOff`; `ryo-profile`: `InstrumentsOnAdapter` or one tool's adapter); no `profile` build [changed: ON-ADAPTER 29 Nov: owner "simplify it": was `InstrumentsOnService`, an application service over nine adapters] [changed: NO-TIMINGS-FLAG 30 Nov: owner "i dont want flags. i want different adapters"]: no `--timings` tree: the `ryo` binary prints no timings; timing a run is `ryo-profile` passing a `ryo_profile` adapter, whose lines it prints

The bench (O4, settlement 7): `benches/performance.rs` is restored as the cli's `performance` bench (moves.tsv row), one bench per command, run by the Asymptote template; the never-run `commands` bench stays deleted (cli spec 0.13.0, "owner, option 1"). The cli composes `ryo_measure::InstrumentsOff` and has no `metered` feature (settlement 6). [changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that": one cargo feature `profile`, off by default (`default` names the languages only, never `profile`), adding the optional dependency idiomatic-sh-ryo-profile and the global `--profile` flag (src/profile.rs, src/profile/service.rs): with `--profile` the command composes `ryo_profile::instruments::service::metered()` instead of `AllOff` and, after the command, writes the kit's `lines()` (the METER rows) to stderr; without the feature the flag, the dependency and every real-tool symbol are absent (G5, G6)]  [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: was `ryo_scheduler::GateKit` (every slot Off but RunCounters, O8); now `AllOff` in the product and every gate image, build 139's clock keys read in the measuring images (profiling.md 1.7)] [changed: SIMPLER 29 Nov: owner "simplify it"]
