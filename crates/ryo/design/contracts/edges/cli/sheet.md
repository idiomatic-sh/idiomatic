# edges/cli

Two commands remain, `query run` and `query validate`: `ryo operator list|describe` and `ryo relation list|describe` are
dropped (owner: "crate? delete both."), with their benches (`benches/performance/{operator,relation}`), tests, the two
describe remedy tests and the four describe `Remedy` impls; `describe` is not in IMPORTS. There is no `query describe`
command at the tip. Sections below that name them are evidence of build 139, not the build. The compositions (section
5r) are written from the listings as they are and compile in this crate's `tests/fit.rs`: private markers generic over
the kit, lint's `RowsUseCase`, scheduler's `WorkersToStartUseCase`, one shared scheduler and one `Stores`. `query run`
prints lint’s finished report. Lowering MissingParameter and UnknownKind return directly; for other lowering failures
lint asks CliRefusal once. The mapping in section 5r preserves the original span and root-attribution rules;
`query validate` hands validate the language port. `query run` is one call per process and hands lint its one
keep-nothing adapter `kept_run::factory::off(kit.clone())` (owner D4); its failures are lint's `RunError` and wording
(ledger L54);
`LintError` is exhaustive and the remedy names all 16 variants (decision 6, ledger L58).

Folder today `crates/ryo/cli`; package `idiomatic-sh-ryo`; library `ryo_cli`; one binary `ryo`. `ryo-profile` is not in
this package (owner D5: "agreed shouldbnt be part of ryo"): it is the tools package `tools/profiler`, which calls
`ryo_cli::resources::run(here, machine, CommandLine(rest), adapter)` (ledger L48, L77; outbound/profile's pages).
Revisions: MAIN = f4ae3bd802 (release 0.2.0), TIP = 2a207464c (build 139), B133 = f0219b3b3 (not needed on this sheet).
Every read was `git -C /workspaces/idiomatic-public-benchmark show|grep|ls-tree|log` at a fixed revision.

No flags (spec.md section 9): F8: no global `QUIET` AtomicBool; `layer` takes the render. F9: one private
`Render` adapter (`TerminalRender`, `JsonRender`, `MarkdownRender`, `QuietRender`) picked once from `--format` by
`output::render::factory::render`; nothing else matches `Format`; the render prints an answer's JSON through
`Encoded::json` and answers `Document::Whole` for JSON, which `written` and `RowsSchema` read. F10: no `--timings` and
no `TimingsView` (next paragraph). F17: no per-language cargo features: the `ryo` composition passes all nine
languages' `linked(kit)` connections (owner: "For now let's just include all the languages"); a per-registry build is
its own binary passing its own language set, never a feature.

No timings flag (owner: "i dont want flags. i want different adapters"). The `ryo` binary has no `--timings`:
`src/timings.rs`, `src/timings/phases.rs`, `Timings`, `TimingsArgs`, `TimingsTree`, `TimingsView` and its four adapters,
`EventName`, `resources.rs`'s `Instant::now()` and the `tracing-chrome` dependency go (api.txt: removed; moves.tsv: left
behind or to the tools package; tests.tsv: the 14 timings tests dropped). `ryo` passes `InstrumentsOff` and prints no
timings. Build 139's `Timings::Off` branch also installed the progress line's subscriber (timings.rs:92-99); that moves
to the private `output::progress::install(&dyn Render)`, which reads no clock. Build 139's `static PROGRESS` becomes the
run's `ProgressSlot`, made by `run`, handed to the render and settled by `run` when the command ends. Timing a run is
the tools package's `ryo-profile`: it passes a `ryo_profile` adapter to `resources::run` and prints that adapter's
`lines()`; build 139's views map to its tools: `tree` to `--tool clock`, `chrome` to `--tool trace`, `phases` to
`--tool run_counters`; no view behaviour is kept in the command line (spec.md section 9). The crate is inside
`no-local-timing` (tm-entries.md 10b).

## 1. Owns

One `ryo` command line turned into one call of an inbound use case, its answer printed in the format the line chose.
One thing: the shell. Composition (building the ports and use cases a command calls) is part of it because the agreed
rule puts composition at the edges (the plan's first draft: "the worker pool, the memory probe, the file walker, the
store
and the cache are built in the SDK and again in the command line, and handed in"). Printing (`output`) and exit codes
(`outcome`) are the shell's own parts, placed by the shared Tastemaker spec `idiomatic.arch/cli`; neither
is a concept another crate needs.

## 2. On main (f4ae3bd802)

**Where.** `crates/ryo/cli`: 3,441 Rust lines in `src` without tests, 2,316 lines of unit tests beside them (counted
with `git show` over `ls-tree` of `src/**.rs`, split on `_test.rs`). Six commands, `<resource> <verb>`: `operator
list|describe`, `query run|validate`, `relation list|describe`; global `--root`, `--timings`, `--format`/`--json`/`-q`,
`--no-color`. No bench (`benches/performance/` was deleted by f4ae3bd802 itself, see section 4); `[[test]] smoke`
installs from crates.io and runs `query run`:

```text
name = "smoke"  @f4ae3bd802:crates/ryo/cli/Cargo.toml:92
```

**Its public items: 58, plus 24 public modules** (grep of `^\s*pub (fn|struct|enum|trait|const|...)` in `src`, tests
excluded): `cases` 7 (test support), `edge::Edge` 1, `linked_connections` 1 (feature `fixtures`), `outcome` 4,
`output` 12, `output::dry_run` 3, `output::progress` 2, `resources` 3, each resource 6 (x3 = 18), `timings` 7. The ones
the binary and the tests name:

```text
/// Builds the whole `ryo` command tree; the binary and the generated contract tests call it once per run.
pub fn command() -> clap::Command {  @f4ae3bd802:crates/ryo/cli/src/resources.rs:43
/// Builds the `Edge` (roots, store directory, skips, format, workers) every command takes.
pub fn edge_at(  @f4ae3bd802:crates/ryo/cli/src/resources.rs:73
/// Parses one command line, runs its command and returns the exit code: the binary's one entry.
pub fn run(  @f4ae3bd802:crates/ryo/cli/src/resources.rs:96
/// Where and how a command runs; main also carried the lint store's build identity here.
pub struct Edge {  @f4ae3bd802:crates/ryo/cli/src/edge.rs:7
pub build: ryo_core::outbound::lint_store::types::BuildIdentity,  @f4ae3bd802:crates/ryo/cli/src/edge.rs:17
/// Lists the linked languages' connections for the replay suite; one of the lists decision 4 folds into `linked`.
pub fn linked_connections() -> Vec<LanguageConnection> {  @f4ae3bd802:crates/ryo/cli/src/languages.rs:40
```

**Its two public traits** (both in the ledger's count; both implemented only inside the crate):

```text
/// Gives each error the next step it prints, so no error reaches the user without one.
pub trait Remedy {  @f4ae3bd802:crates/ryo/cli/src/outcome/remedy.rs:40
/// Writes an answer as JSON as well as text, so every format prints the same answer.
pub trait Encoded: std::fmt::Display {  @f4ae3bd802:crates/ryo/cli/src/output.rs:87
```

No crate-internal (`pub(crate)`) trait.

**What it calls.** All six commands compose `core` use cases themselves; none goes through the SDK (the SDK is a
dev-dependency only, below `[dev-dependencies]`). `query run` builds core's lint use case with fourteen ports and
streams rows to a sink the command owns:

```text
ryo_sdk = { package = "idiomatic-sh-ryo-sdk", path = "../crates/sdk" }  @f4ae3bd802:crates/ryo/cli/Cargo.toml:56
use ryo_core::inbound::use_cases::lint::interface::LintUseCase as _;  @f4ae3bd802:crates/ryo/cli/src/resources/query/run/command.rs:3
/// Main's `query run` composition: the shape this crate restores on the new crates (decision 1).
pub(crate) fn build(  @f4ae3bd802:crates/ryo/cli/src/resources/query/run/composition.rs:23
service: LintUseCaseImpl::new(  @f4ae3bd802:crates/ryo/cli/src/resources/query/run/composition.rs:68
Arc::new(crate::output::schemas::rows(out, edge.format)),  @f4ae3bd802:crates/ryo/cli/src/resources/query/run/composition.rs:86
impl TryFrom<RunArgumentsSchema> for LintRequest {  @f4ae3bd802:crates/ryo/cli/src/resources/query/run/schemas.rs:74
answer: AnswerShape::Rows(RowTotal(schema.limit)),  @f4ae3bd802:crates/ryo/cli/src/resources/query/run/schemas.rs:108
/// Core's lint use case, which main's command composed itself; lint's `RowsUseCase` replaces it.
pub trait LintUseCase: Send + Sync {  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/lint/interface.rs:7
```

So on main the command itself turned each `--text` into a rule ("1", "2", ...) and the lint use case answered rows of
the rules' own columns, written row by row as produced.

**Who calls it.** Its own binary (`main.rs`), its integration tests and nothing else: no `Cargo.toml` in the repository
depends on `idiomatic-sh-ryo` (grep of every `Cargo.toml`: only the crate itself and a TOML fixture), and `ryo_cli::`
appears outside the crate only in the test text of a Tastemaker rule that forbids importing it.

**Proof.** 73 `#[test]` in `src`, 81 in `tests/` (the generated command-line and command-tree contracts, the README test
and the replay suite, whose modules lint through `ryo_core` and `ryo_sdk`: 72 and 66 paths).

**Tastemaker entries on it** (`crates/ryo/tastemaker.toml`): `library-surface` (line 16), `internal-package-allowlist`
for `cli/Cargo.toml` (20), `edges-apart` (39), `no-negated-feature-cfg` (45), `no-language-names` (47), `cli-crate`
(124) and the `idiomatic.arch/cli` spec at version 0.13.0 (125):

```text
{ alias = "edges-apart", rule = "idiomatic.arch/layer-order", include = ["cli/Cargo.toml"], params = { layers = [["sdk"], ["cli"]] }, description = "The command line, the top layer, depends on no crate of the SDK: the two edges share nothing, so for the command line the SDK is a layer above." },  @f4ae3bd802:crates/ryo/tastemaker.toml:39
```

## 3. On the perf branch (2a207464c)

**Where.** Same folder: 3,319 Rust lines in `src` without tests, 2,272 lines of unit tests, plus `benches/performance/`
(12 files, the `commands` bench, still placed by cli spec 0.12.3) and the frozen answers of `query run`
(`src/resources/query/run/command_test/frozen/00.txt` to `44.txt` and `index.txt`).

**Its public items: 59, plus 24 public modules**: main's 58 and

```text
/// Lists the languages as SDK values for `query run`; a second list that decision 4 removes.
pub fn linked_sdk() -> ryo_sdk::linter::Languages {  @2a207464c:crates/ryo/cli/src/languages.rs:72
```

The same two public traits, and no crate-internal trait. `Edge` lost `build` and keeps the machine's thread count as
values' type:

```text
/// Gives each error the next step it prints; kept unchanged, with one catch-all arm for lint's open error.
pub trait Remedy {  @2a207464c:crates/ryo/cli/src/outcome/remedy.rs:40
/// Writes an answer as JSON as well as text; it becomes private, used only by the renders.
pub trait Encoded: std::fmt::Display {  @2a207464c:crates/ryo/cli/src/output.rs:87
/// Where and how a command runs; its types move to their owning crates (`RootPath`, `WorkerCount`, `CacheDirectory`).
pub struct Edge {  @2a207464c:crates/ryo/cli/src/edge.rs:7
pub machine: ryo_values::domain::runs::types::MachineWorkers,  @2a207464c:crates/ryo/cli/src/edge.rs:19
```

**What it calls.** `query run` now goes through the SDK as a normal dependency; the other five still build `core` use
cases:

```text
ryo_sdk = { package = "idiomatic-sh-ryo-sdk", path = "../crates/sdk" }  @2a207464c:crates/ryo/cli/Cargo.toml:22
let report = ryo_sdk::query::run(  @2a207464c:crates/ryo/cli/src/resources/query/run/command.rs:50
/// Copies the SDK's report into core's row sink to print it; the copy goes because lint answers the table.
pub(super) fn write(report: &RunReport, sink: &dyn RowSinkPort) -> Result<(), RunSchemaError> {  @2a207464c:crates/ryo/cli/src/resources/query/run/rendering.rs:33
impl RowSinkPort for RowsSchema {  @2a207464c:crates/ryo/cli/src/output/schemas.rs:202
/// Composes `query validate`'s use case in the command line itself, as this crate keeps doing.
pub(crate) fn build() -> impl ValidateUseCase {  @2a207464c:crates/ryo/cli/src/resources/query/validate/composition.rs:22
service: ValidateUseCaseImpl::new(  @2a207464c:crates/ryo/cli/src/resources/query/validate/composition.rs:33
service: ListOperatorsUseCaseImpl,  @2a207464c:crates/ryo/cli/src/resources/operator/list/composition.rs:24
service: DescribeRelationUseCaseImpl::new(Arc::new(crate::languages::linked())),  @2a207464c:crates/ryo/cli/src/resources/relation/describe/composition.rs:27
#[arg(long, default_value_t = ryo_core::inbound::use_cases::lint::constants::DEFAULT_LIMIT)]  @2a207464c:crates/ryo/cli/src/resources/query/run/command.rs:24

```

The SDK's `query::run` does the shaping that main's command did: each text a rule, the headings checked once more
through ryoql, one lint call, the findings turned back into rows with `rule`, `line` and `column` columns:

```text
/// The SDK's `query run` that shaped the table at build 139; lint's `rows` takes that shaping over (decision 2).
pub fn run(  @2a207464c:crates/ryo/crates/sdk/src/resources/query/run/entry.rs:20
let report = sdk::lint::rows::answer(&linter, lint, usize::try_from(request.limit.0).unwrap_or(usize::MAX), memory)  @2a207464c:crates/ryo/crates/sdk/src/resources/query/run/entry.rs:70
```

The command then copies the SDK's report into core's `LentCell` only to hand it to its own `RowSinkPort`. The error
classes carry both families, core's dead one (its `LintUseCase` has no implementor and no caller at the tip) beside the
SDK's:

```text
impl Remedy for ryo_core::inbound::use_cases::lint::errors::LintError {  @2a207464c:crates/ryo/cli/src/outcome/remedy.rs:71
impl Remedy for ryo_sdk::query::RunError {  @2a207464c:crates/ryo/cli/src/outcome/remedy.rs:87
```

**Three language lists** (generated by `build.rs` from the directories of `languages/`):

```text
/// The language port the commands compose from; decision 4 makes it the one list.
pub(crate) fn linked() -> impl LanguagePort {  @2a207464c:crates/ryo/cli/src/languages.rs:25
/// Lists the linked languages' connections for tests; folded into `linked` (decision 4).
pub fn linked_connections() -> Vec<LanguageConnection> {  @2a207464c:crates/ryo/cli/src/languages.rs:40
/// The directories the walk skips; read from each connection's walk engine instead (decision 4).
pub(crate) fn skipped() -> SkippedDirectories {  @2a207464c:crates/ryo/cli/src/languages.rs:97
```

plus `linked_sdk` above: one list of `LanguageConnection` for core, one of the SDK's `Language` for `query run`, one of
skipped directories.

**Who calls it.** The binary, the contract tests, the replay suite (also `edge_at`) and the `commands` bench (also the
six `command::run` and their argument types: 13 distinct `ryo_cli::` paths). No other crate (same grep as on main).

```text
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

```text
{ alias = "edges-apart", rule = "idiomatic.arch/layer-order", include = ["cli/Cargo.toml"], params = { layers = [["sdk"], ["cli"]] }, description = "The command line, the top layer, depends on no crate of the SDK: the two edges share nothing, so for the command line the SDK is a layer above." },  @2a207464c:crates/ryo/tastemaker.toml:36
{ spec = "idiomatic.arch/cli", include = ["cli"], params = { library = "ryo_cli", markdown = "offered", product = "ryo", writes = [] }, description = "The command line's shell in that crate: main, the command tree, the output module and the command benches." },  @2a207464c:crates/ryo/tastemaker.toml:115
```

FINDING: the tip's normal dependency on the SDK (`Cargo.toml:22`) is what `edges-apart` refuses ("depends on no crate of
the SDK"), and the allowlist at line 18 says "the SDK only for its tests". I did not run Tastemaker; either the check
fails at the tip or it is not run there.

## 4. What changed between them

- **Added at the tip**: `query run` through `ryo_sdk::query::run` (2bde413a94: "query run is the SDK's resource
  alone ... the command line calls the SDK entry and renders"; before it 7360de99c4 and ac485fd204: "6 of 54
  lines differ: the executor keeps one row per key"); `linked_sdk` (one more list); `rendering.rs`; the 45 frozen
  answers
  (3b38eaa45b: "query run's old path is deleted ... the 45-case test reads the frozen answers alone").
- **Removed at the tip**: `query/run/composition.rs` (main's fourteen-port composition, 3b38eaa45b); `Edge.build`
  (f2d1845a4f: "the lint store port is deleted ... the cli keeps its store directory name as a plain string"); the
  dependencies on `ryo_execution_runtime` and `ryo_operators` (6f29f71647).
- **On main and not on the tip**: f4ae3bd802 moved the crates.io smoke test into the crate and deleted the `commands`
  bench, under cli spec 0.13.0 ("(owner, option 1)" further on the same line). The tip branched before (merge base
  f4a32acb56) and still has the bench.

  ```text
  The never-run `commands` bench is gone: `performance-main`, `performance-measure`, `performance-fixtures`, `performance-use-case`, `resource-performance`, `command-bench-module` and `command-bench` are no longer placed, so a file under `benches/performance/` is a stray of the closed spec, and the scenarios that proved those templates (`bench-at-old-path`, `missing-performance-measure`, `missing-command-bench`, `unregistered-command-bench`) go with them (owner, option 1). The crates.io smoke test moves into the crate: `crates-io-smoke` places `tests/smoke.rs`, count 1, with two new params, `probe` (the real command it runs) and `languages` (`linked` or `none`). Crate 0.14.0 renders its `[[test]] smoke` and no `[[bench]] commands`. With no bench template capturing `{command}`, a command whose module file is missing is held by `orphan-rust-files` on its files (`missing-command-module`), no longer by `command-module#missing`. The fixtures' crate placements drop the crate spec's `distribution` param.  @f4ae3bd802:tastemaker/specs/cli/0.13.0/CHANGELOG.md:5
  ```

- **Changed in kind**: on main `query run` wrote each row as the engine produced it; at the tip the SDK collects at most
  `--limit` decoded rows (default 20) and the command writes them after the run. The answer is the same shape; every row
  is still counted.
- **Lost that should not have been**: nothing of the command line's own. What is lost is a boundary: `edges-apart`, and
  "each command composes its own service" for `query run`; the draft restores both.
- 52 commits touch `crates/ryo/cli` between main and the tip (`git log --oneline f4ae3bd802..2a207464c --
  crates/ryo/cli`).

## 5. The drafted public interface

The listing is `edges/cli/api.txt`: 4 public lines (section 5j, Surface), every other item `pub(crate)` with its reason.
Its paths are the real module paths, because they are fixed by the shared spec (decision 3).

The CLI and command templates generate the module paths that the command-tree tests use. Production exposes only
resources, command, run and CommandLine. Replay owns its helpers.

- `resources::edge_at`, `resources::run`, `edge::Edge`: the types in them move to their owners. The roots become the
  language contract's `ryo_language::RootPath` (outbound/language api.txt), the skipped directories the corpus'
  `ryo_corpus::SkippedDirectories` (outbound/corpus api.txt), the machine's thread count the scheduler's
  `ryo_scheduler::WorkerCount` (outbound/scheduler api.txt maps values' `MachineWorkers` to it).
  edge_at also borrows the linked set; the dispatcher and both leaves take its ownership and the caller’s kit.
  Build 139 entry points:

  ```text
  /// Builds the `Edge` every command takes; private after the build, its types from their owners.
  pub fn edge_at(  @2a207464c:crates/ryo/cli/src/resources.rs:68
  /// The binary's one entry: parse, run one command, return the exit code; it gains the instruments adapter.
  pub fn run(  @2a207464c:crates/ryo/cli/src/resources.rs:87
  /// The entry's body over given arguments; stays private, since nothing outside needs it.
  fn run_from(  @2a207464c:crates/ryo/cli/src/resources.rs:100
  ```

  (`run_from` stays private; it is listed only to say that it is NOT made public: with the bench gone nothing outside
  needs it.)
- `resources::query::run::command::run`: takes the parsed arguments, &Edge, the owned Registered<I> bundle and the kit.
  Its rows call is:

  ```text
  let report = rows.rows(ryo_lint::RunRequest { root, queries, limit })?;  @new
  ```

  where `rows` is lint's `RowsUseCaseImpl`, built field by field in the command's own `composition.rs` (section 5r: the
  `LintPorts<CliLint<I, B, D, G>>` fields, the environment markers, one scheduler, one `Stores`). `query run` is one
  call per
  process, so it hands lint the one keep-nothing adapter `ryo_lint::outbound::kept_run::factory::off(kit.clone())`
  (owner D4;
  inbound/lint decision 4).

  The scheduler is built ONCE, `Arc<dyn SchedulerPort>`, and shared by `Arc::clone` with lint's spread and the
  cross-file spread (scheduler has no `impl for Arc<P>`, no-sync-in-public-api; two `rayon(..)` calls would start two
  pools; main built one, the tip one `WorkerPool`):

  ```text
  Arc::new(scheduler::factory::rayon(started)),  @f4ae3bd802:crates/ryo/cli/src/resources/query/run/composition.rs:84
  &ryo_sdk::linter::WorkerPool::from(ryo_sdk::linter::Workers(workers)),  @2a207464c:crates/ryo/cli/src/resources/query/run/command.rs:52
  ```

  This is main's shape (main composition.rs:23-91) on the new crates. The command builds nothing of the table: `rows`
  answers the finished `RunReport` (columns, rows, unread, total, shown; review B8). `query run` is always walked, so
  lint's `given_corpus` is never called, though `LintPorts` names both corpus factories; the skips are `edge.skipped`,
  only language directories and repository ignores apply. After the two early exits, lint asks `CliRefusal(validate)`,
  lint's `RefusalPort`: its id is the query's place from 1, as the tip numbers rules; validate's `Refused`,
  `Uncompilable` and `UnknownKind` each answer `Refusal::Spanned`, so lint answers `LintError::Rule { id, error }`, and
  only a text validate accepts answers `Unspanned`, leaving `Unrunnable { id, reason }` (ledger L87, as build 139's
  edge words it, sdk lint/session/entry.rs:200-203):

  ```text
  let id = (place + 1).to_string();  @2a207464c:crates/ryo/crates/sdk/src/resources/query/run/entry.rs:33
  ```

  Rows returns lint's RunError. Forward the error for its remedy. At the printing boundary use
  `map_err(|error| error.to_string())`; lint supplies the wording for one or several query texts.
  `--limit`'s default is lint's `RowLimit::DEFAULT`, the value unchanged (20), defined once with the table it limits;
  parse u64 and saturate to usize only at request construction (section 5r):

  ```text
  pub const DEFAULT_LIMIT: u64 = 20;  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/lint/constants.rs:4
  ```

- The `impl Remedy` lines: `ryo_lint::LintError` in place of core's dead `LintError`, naming all 16 variants with no
  wildcard arm (lint lists `LintError` exhaustive; decision 6, ledger L58); `ryo_lint::RunError` in place of the SDK's
  `RunError`, the error `query run` prints, keeping its one `_ => Next::Report` arm because `RunError` is
  `#[non_exhaustive]`, as at the tip; `ryo_validate::ValidateError` in place of core's; `ryo_language::FixedNamesError`
  (`Next::Report`, ledger L53); the describe errors' impls are dropped. No remedy text names a dropped command: the
  tip's "`ryo operator list` shows the operations it may call" (remedy.rs:60), `Next::Run("ryo relation list")` (:61)
  and "`ryo operator describe <name>` shows them" (:80, :94) are rewritten (moves.tsv row 31):

  ```text
  _ => Next::Report,  @2a207464c:crates/ryo/cli/src/outcome/remedy.rs:96
  #[non_exhaustive]  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/errors.rs:10
  ```

- Generate the provider registrar once for the CLI composition.
- `resources::run` takes the `CommandLine` it parses (`ryo`'s `main` hands `std::env::args_os()`), so the tools
  package's `ryo-profile` hands it the arguments less its own `--tool <name>` (ledger L48).

**What the other commands call** (private compositions, against the inbound/validate listing): `query validate` ->
`ryo_validate::ValidateUseCaseImpl::new(ValidatePorts { check, judge, language, instruments })` (validate keeps the
language port, review B), the same private `validate(port, kit)` `CliRefusal` holds: ryoql's
`CheckService::<CliCheck<I>>::new(SyntaxService::new(kit), CatalogService, OperatorCatalogService::new(kit), kit)`
behind validate's `ryoql(check, kit.clone())` adapter, plan's
`LowerService::<CliLower<I>>::new(CompareService::new(kit), CatalogService,
DescriptionService, TermsService, OperatorCatalogService::new(kit), PassesService::new(kit),
PartitionService::new(kit), kit)` behind its `plan(lower, kit.clone())` adapter.
The `relation` and `operator` commands are dropped. At the tip the operator commands call core's unit structs and
validate takes core's typecheck and `LanguagePort`.

**Printing `query run`.** The command writes a `ryo_lint::RunReport` straight to its writer, as one JSON document
when the render answers `Document::Whole` and row by row otherwise (build 139's `rows(out, format)` with `json: format
== Format::Json`, output/schemas.rs:147). Core's `RowSinkPort` (one
production implementor, this crate's `RowsSchema`) leaves core and is not lint's (lint sheet, decision 5); here it
becomes private code, not a port, and the copy in `rendering.rs` goes. `UNLOCATED` and `Cells::location` (on
`CellsService`) still decide how an absent span prints.

**No Option.** The one `Option` in the listing was the progress line's layer: present when stderr is a
terminal and `--quiet` was not asked, absent when stderr is a file or a pipe or `--quiet` was asked:

```text
/// The progress line's layer as an `Option`; it becomes `ProgressLine { Drawn, Silent }` (no Option).
pub fn layer<S>() -> Option<impl tracing_subscriber::Layer<S>>  @2a207464c:crates/ryo/cli/src/output/progress.rs:23
if !targets.is_empty() || progress.is_some() {  @2a207464c:crates/ryo/cli/src/timings.rs:93
```

The signature is `layer<S>(&dyn Render) -> ProgressLine<impl Layer<S> + use<S>>`. The two cases are `Drawn(layer)` and
`Silent`. The private `output::progress::install` matches them: `Drawn` installs the layer, `Silent` installs nothing.
The absent case comes from a flag and the terminal, read once per process; it is the shell reading its own input, not a
contract between crates (no crate imports `ryo_cli`), but it is named all the same. The shape is written by the cli
spec's `output-progress` template, which Tastemaker's and Asymptote's command lines share, so it lands with the
`idiomatic.arch/cli` 0.14.1 version of decision 9 (the 0.13.0 `output-progress` template is at `spec.toml:799`;
Tastemaker's and Asymptote's `output/progress.rs:23` take `ProgressLine` only when they move to 0.14.1). Not in this
listing but composed here: lint's two corpus factories `disk_corpus` and `given_corpus` (inbound/lint api.txt, in place
of one `Cf` over an optional root); `query run` only ever walks a root, so only `disk_corpus` runs. At the build,
outside this listing, the test `outcome/remedy_test.rs:52` writes `origin: Attribution::Unlocated` for `origin: None`.

**What stops being public**: `linked_connections` and `linked_sdk` (api.txt, NO LONGER PUBLIC).

### 5t. Tastemaker

Every line obeys the rules of tm-entries.md section 5.14 that reach this crate (`crate-cli`, `cli`, `command`,
`edges-apart`,
`distribution-wiring`, `idiomatic-rust`; tm-entries.md re-points them to the command line's new folder), with the
owner's rule over Tastemaker's: the command line keeps no bare primitive either (the `allowed-paths` entry for
`cli/src/**` goes, tm-entries.md), so the 9 lines Tastemaker allowed are typed, and V67's flat factories are gone from
its compositions.

- `resources::run(RootPath, WorkerCount, CommandLine, I)`;
  `Edge.render: Box<dyn Render>`.
- `Outcome::code -> ExitStatus`; `Next::Fix(RemedyText)` and `Next::Report`; writes = [] emits no dry-run items.
- **Compositions** (`factory-calls`, `import-directions` "directions-composition"): each resource's `composition.rs`
  builds its use case from the full paths, every service handed the kit through `new` (section 5r), e.g.
  RowsPorts owns headings, disk, instruments, memory and a boxed factory taking the resolved byte budget.
  Section 5r lists the concrete services that the factory returns in LintPorts.

**Files**, per the `cli` and `command` specs (the crate's src folder; tests, benches and the build script are in the
brief):

```text
src/
├── main.rs                         # cli-main: `ryo`; jemalloc (mimalloc on Windows); InstrumentsOff, args_os()
├── lib.rs                          # `pub mod resources;`, the private modules
├── edge.rs                         # Edge: where and how a command runs, with the render it prints through
├── cases.rs                        # the case-table harness
├── languages.rs                    # includes the generated provider registration calls
├── resources.rs                    # `command`, `run`, `CommandLine`, `edge_at`
├── resources/                      # one file and folder per resource (cli spec `resource`)
│   ├── query.rs                    # the `resource` template: two mod lines, QueryCommand and its run
│   └── query/                      # the two query commands
│       ├── run.rs                  # command-module: mod lines only
│       ├── validate.rs             # command-module: mod lines only
│       ├── run/                    # `query run`
│       │   ├── command.rs          # RunArguments, run and the private `answered` seam
│       │   ├── composition.rs      # pool, build, CliRefusal, the CLI environment markers: names the factories
│       │   └── schemas.rs          # checks the texts; RunSchemaError over RunError; prints the report
│       └── validate/               # `query validate`
│           ├── command.rs          # ValidateArguments and run
│           ├── composition.rs      # ValidateUseCaseImpl over CliSyntax, CliLower, CliCheck
│           └── schemas.rs          # the request and the printed verdict
├── outcome.rs                      # Outcome and ExitStatus: the exit code
├── outcome/                        # the remedies
│   └── remedy.rs                   # Next, RemedyText, Remedy and its impls
├── output.rs                       # Format, FormatSwitch, Spacing, Encoded, fail, panicked, present, stream, unwritten, written
└── output/                         # how answers are printed
    ├── pager.rs                    # the terminal pager
    ├── progress.rs                 # ProgressLine, ProgressSlot, layer, and the private install of its subscriber
    ├── render.rs                   # mod lines only
    ├── render/                     # the private Render adapters (F9)
    │   ├── interface.rs            # Render: answer, write_with, progress_shown, document, settle
    │   ├── types.rs                # ProgressShown, Document
    │   ├── factory.rs              # render(Format, ProgressSlot): the one match of the format
    │   ├── adapters.rs             # mod lines only
    │   └── adapters/               # one folder per format, each `adapter.rs` and its module file
    │       ├── terminal.rs              # mod adapter;
    │       ├── terminal/adapter.rs # TerminalRender: the pager, styles, the progress line
    │       ├── json.rs              # mod adapter;
    │       ├── json/adapter.rs     # JsonRender: `Encoded::json`, `Document::Whole`
    │       ├── markdown.rs              # mod adapter;
    │       ├── markdown/adapter.rs # MarkdownRender: the text with styles dropped
    │       ├── quiet.rs              # mod adapter;
    │       └── quiet/adapter.rs    # QuietRender: nothing, `ProgressShown::Silent`
    └── schemas.rs                  # RowsSchema: writes lint's RunReport to the writer
```

Each file above has its test file beside it where tests.tsv names one. There is no timings module (`ryo` has no
`--timings`), no `src/bin/` (`ryo-profile` is the tools package's) and no operator or relation resource (describe
dropped).

### 5j. Injection (PATTERN.md rule 3)

Owner: dependency injection "makes testing so much easier"; the store must be swappable without contract changes.
PATTERN.md rule 3: long-lived collaborators go in at `new` as generic parameters (A), one environment trait once a
service holds another crate's service or more than three (B), `dyn` only at a boundary crossed once per call or file
(C); per-worker state (the worker's store, its dictionary layer) is made from an injected factory into the worker's
scratch; a method takes only the entity; only edges name concrete types.

`query run`'s `composition.rs` composes as the SDK does (SDK sheet 5j): one
`ryo_store::Stores::new(ColumnPoolService::new(kit.clone()), kit.clone())`, a clone to `ScanUseCaseImpl::new(..)`
(through the
command's private `CliScan<I>` marker), a clone to `ProjectPopulationUseCaseImpl::<PopEnv<I>>::new(port, stores.clone(),
catalog, description, kit.clone())`, the
original moved into `CrossFileUseCaseImpl::new(port, stores, run, LocateService::new(kit), SpreadService::new(scheduler,
workers, kit), budget, kit)`; `LintPorts` has no `stores` field and no closure over `stores.worker(active)`; the lint
use case is `LintUseCaseImpl<CliLint<I, B, D, G>>` inside `RowsUseCaseImpl`. Only the edges name `Stores`.

**Surface.** Owner: "the ONLY contracts that we should see are the use cases". api.txt has four public items.
The module resources and CommandLine expose the path and argument of run. The binary calls run (main.rs:41).
The command-line and command-tree test targets call command (command_line.rs:14 and command_tree.rs:31,70).
Profiling uses resources::run. Among independently named items, command is reached by the moved CLI contract tests.
CommandLine is the argument to run. Both removed replay helpers lack a CLI caller. There are no port or factory exports.
Every other item is private, each listed with its reason: the command modules, `Edge`, `edge_at`, `Outcome`, the output
formats, progress and the remedies. The profiler calls the public run entry.

### 5L. Leaks (checks/leaks.py)

Owner: "we also need to prove that language concepts and benchmark rules have no leaked into any of the ryo crates"; "we
dont want an engine built around rules we're benchmarking on". `checks/leaks.py` prints nothing over this crate's
listing, pages and every line its moves.tsv carries, read as the builder writes it (a row's `L<n> «old» -> «new»` and
`L<n> drop`).

- The replay files that read Tastemaker's rules as their queries (`fixtures/replay/rules.rs`, `replay/governing.rs`,
  `replay/manifests.rs`, `replay/rule_fixtures.rs`) move to the benchmark tool (benchmarks moves.tsv and tests.tsv;
  their rows here are `left-behind: to benchmarks`); the runner drops their `mod` lines (row 178). Comments name no
  linter or ecosystem (rows 29, 34, 162, 178, 189).

### 5df. Data flow (dataflow.md)

Owner: "we need to prove the data flow before we commit." `checks/dataflow.py` (the interface DAG) and the composition
probe (`idiomatic-sh-ryo-probe`, cold `cargo check -D warnings`) found what this section fixes. Build 139's mechanisms
are moved, not redesigned.

- **The composition's `globs`** is `Arc::new(ryo_lint::outbound::path_globs::factory::globset(kit.clone()))` (the path
  globs are
  lint's, dataflow.md D19).

### 5r. Composition

This section is build 139's wiring moved (the tip's `query run` through the SDK's entry, main's `composition.rs` shape),
written against the listings as they are (ledger L24, L29, L39, L45, L47, L51, L55, L66, L76) and compiled in this
crate's `tests/fit.rs` (`rows_ports`, `validate`, `CliRefusal`, `connections`, `run_query`). It is the same `LintPorts` the
SDK's rows composition builds (`checks/dataflow_paths.py`), with this crate's own marker names and its own language
list (decision 1: the two edges share nothing).

**`query run`** (`src/resources/query/run/composition.rs`, the one file of the command that names a factory; `I` is
the kit `run<I>` was handed):

1. `pool(edge, kit) -> Pool`: `workers = WorkersToStartUseCaseImpl::new(edge.machine,
   kit.clone()).workers_to_start(WorkersAsked::from(0_usize))` (the tip's
   `workers_to_start(WorkersAsked::from(0_usize), edge.machine)`,
   command.rs:41-44 at 2a207464c), then `scheduler: Arc<dyn SchedulerPort> =
   Arc::new(ryo_scheduler::outbound::scheduler::factory::rayon(workers, kit.clone()))`, once per process; `Pool {
   scheduler, workers }` is a private struct (no tuple).
2. `build(edge, registered: Registered<I>, memory: MemoryBudget, pool: Pool, kit: I) -> Box<dyn RowsUseCase>`: `port =
   Arc::new(ryo_language::outbound::language::factory::linked(languages, kit.clone()))` over the
   languages `run_from` built once (the metadata from registered pairs, decision 4 and U1), and `stores =
   ryo_store::Stores::new(ColumnPoolService::new(kit.clone()), kit.clone())`, once: a clone to the scan, a clone to the
   population, the original moved into the cross-file use case (row 54).
3. Private marker types, defined once in this file, each generic over `I` (a marker with no `I` cannot write
   `type Instruments = I`); `query validate` reaches the three it needs as
   `crate::resources::query::run::composition::{CliSyntax, CliLower, CliCheck}`:
   - `CliSyntax<I>: SyntaxEnv { Instruments = I }` (the parser reads no operator, ledger L29);
   - `CliCheck<I>: CheckEnv { Syntax = SyntaxService<CliSyntax<I>>, Catalog = CatalogService, Operators =
     OperatorCatalogService<I>, Instruments = I }`;
   - `CliLower<I>: LowerEnv { Compare = CompareService<I>, Catalog = CatalogService, Operators =
     OperatorCatalogService<I>, Passes = PassesService<I>, Partition = PartitionService<I>, Instruments = I }`;
   - `CliLoad<I>: LoadEnv { Parse = ParseService<SyntaxService<CliSyntax<I>>, I>, Lower = LowerService<CliLower<I>>,
     Prepare = PrepareService<CliKernels<I>, I>, Instruments = I }` (ledger L24);
   - `CliBind<I>: BindEnv { Catalog = CatalogService, Lower = LowerService<CliLower<I>>, Prepare =
     PrepareService<CliKernels<I>, I>, Instruments
     = I }`;
   - `PassEnv<I>` supplies CliScreen<I> and I. PopEnv<I> supplies CliStores<I>, CatalogService, DescriptionService and
     I.
   - `CliScan<I>: ScanEnv { Stores = Stores<ColumnPoolService<I>, I>, ScreeningPass = ScreeningPassService<PassEnv<I>>,
     Run = RunService<KernelsService<
     CompareService<I>, I>, StopsService<I>, I>, Bind = BindService<CliBind<I>>, PrepareScreens =
     PrepareScreensUseCaseImpl<CliScreens<I>>, Locate = LocateService<I>, Instruments = I }`;
   - `CliCrossFile<I, B>: CrossFileEnv { Stores = Stores<ColumnPoolService<I>, I>, Locate = LocateService<I>, Run = (as
     the scan's), Spread = SpreadService<I>, Budget = B, Instruments = I }`, `B` the per-rule budget
     `ryo_lint::outbound::budget::factory::resident_memory(sysinfo(memory, kit.clone()), bytes, kit.clone())` answers
     (an `impl RuleBudget`, so
     the
     marker names it by a parameter; the rows edge's budget, application/project decision 5);
   - `CliLint<I, B, D, G>: LintEnv { Compiled = PathGlobs, Scan = ScanUseCaseImpl<CliScan<I>>, Receive =
     ReceiveUseCaseImpl<I>, CrossFile =
     CrossFileUseCaseImpl<CliCrossFile<I, B>>, Spread = SpreadUseCaseImpl<I>, Instruments = I }`.
   - `CliScreens<I>: PrepareScreensEnv` supplies Price, Compare, Catalog, Description and Instruments.
     CliLower also supplies Description and Terms; CliLoad supplies Terms; CliScan supplies Catalog and Terms.
     CliLint supplies concrete DiskCorpus = D and GivenCorpus = G.
4. `LintPorts<CliLint<I, B, D, G>>`, each field built once, every service `new(.., kit.clone())`:
   - `languages: port.clone()`;
   - For load, wrap `LoadService::<CliLoad<I>>::new(parse, lower(kit), prepare, TermsService, kit)` with
     `ryo_lint::outbound::load::factory::programs(load, kit.clone())` and `Arc::new`. Build parse with SyntaxService and
     the kit.
     Build prepare with `PrepareService::new(kernels.clone(), kit)`. The shared `lower(kit)`
     is `LowerService::<CliLower<I>>::new(CompareService::new(kit), CatalogService, DescriptionService, TermsService,
     OperatorCatalogService::new(kit),
     PassesService::new(kit), PartitionService::new(kit), kit)`;
   - `population: Arc::new(ProjectPopulationUseCaseImpl::<PopEnv<I>>::new(port.clone(), stores.clone(), catalog,
     description, kit.clone()))` (held directly);
   - `scan: ScanUseCaseImpl::<CliScan<I>>::new(ScreeningPassService::<PassEnv<I>>::new(ScreenUseCaseImpl::new(
     ClausesService::new(kit), WitnessRunService::new(kit), kit), kit), run(kit), stores.clone(),
     BindService::<CliBind<I>>::new(lower(kit), PrepareService::new(kernels.clone(), kit), catalog, kit),
     screens, LocateService::new(kit), CatalogService, TermsService, openers.clone(), kit)`. Build screens with
     `PrepareScreensUseCaseImpl::new(PriceService::new(kit), CompareService::new(kit), CatalogService,
     DescriptionService, kit)`. Here `run(kit)` is `RunService::new(kernels.clone(),
     StopsService::new(kit), kit)` (ledger L47, L66);
   - `receive: ReceiveUseCaseImpl::new(kit)`;
   - `cross_file: CrossFileUseCaseImpl::<CliCrossFile<I, B>>::new(port.clone(), stores, run(kit),
     LocateService::new(kit), SpreadService::new(Arc::clone(&pool.scheduler), pool.workers, kit), budget, kit)`
     (ledger L39: the same `WorkerCount` lint's spread takes), `budget = resident_memory(sysinfo(memory, kit.clone()),
     bytes, kit.clone())`;
   - Capture edge.skipped.clone() and separate kit clones by value before boxing either factory. Build skips from
     Languages::skipped().into_keys() in directory order with <&'static str>::from(key).
     disk_corpus returns ignore(root.clone(), given, skipped.clone(), disk_kit.clone()) directly. An unignored source
     under .ryo_cache participates. given_corpus returns memory(given, inventory, given_kit.clone()) directly.
   - Keep a concrete Arc for ValidatePorts and coerce clones for LintPorts and cross-file.
   - Collect scope_languages in registration order from connection.name() and build() and
     walk().configuration_identity() before moving languages. Own its spelling with ScopeConfiguration::from(String).
     Borrow the exact bytes via AsRef<str> for framing.
   - `globs: Arc::new(ryo_lint::outbound::path_globs::factory::globset(kit.clone()))`;
   - `kept_run: Arc::new(ryo_lint::outbound::kept_run::factory::off(kit.clone()))` (one call per process; owner D4);
   - `session_report: Arc::new(ryo_lint::outbound::session_report::factory::off(kit.clone()))`;
   - `refusal: Arc::new(CliRefusal { validate: validate(Arc::clone(&port), kit) })`;
   - `spread: SpreadUseCaseImpl::new(Arc::clone(&pool.scheduler), pool.workers, kit)` (ledger L51);
   - `scheduler: pool.scheduler`, `workers: pool.workers` and `instruments: kit`.
5. The private rows_ports builder fills RowsPorts with headings, an empty disk overlay and a clone of the kit.
   For memory, share sysinfo(memory, kit.clone()) in an Arc. For lint, box the budget factory described below.
   Headings<I> converts CheckError with RefusedQuery::from(error).to_string(); rows adds the ordinal once.
   The headings adapter owns shared references to the edge's Check and Lower. Check root and modules with linked
   named declarations, empty host and observation inputs; judge with empty kind vocabularies. Return every
   JudgedQuery heading in order, including non-key columns. Rows checks headings before walking or reading the budget.
   Resolve memory.budget() once; build LintPorts inside the closure with resident_memory(sysinfo(memory, kit.clone()),
   bytes, kit.clone()).
   Production build moves rows_ports(..) into RowsUseCaseImpl::new and boxes the result.

**Language registration.** Generate register calls from the same provider list. Pass the concrete NumberedWalk
to CliRegistration before erasure. Share the checked walk with the metadata adapter and typed worker opener.
Unzip each registered pair in provider order so both vectors use the same LanguageNumber.
Split Registered<I> into languages and Entries<CliScan<I>>. Share the opener vector through an Arc.
The budget factory clones Entries for each scan constructor immediately before the kit. Open only the selected
LanguageNumber. Its worker holds the typed reader and calls WorkerFile::visit_with on each file.

**Refusal.** CliRefusal<V: ValidateUseCase> owns V. Production passes validate(port, kit), tests a counting fake.
MissingParameter and UnknownKind from lowering return immediately. For other refusals (including pack planning),
ask once with this query, its hosted declarations, empty observations and named: Vec::new() for the linked set.
Ok preserves the original reason. Refused keeps the typed span. For UnknownKind or Uncompilable keep the origin
only when its source differs from <query> or its trace is nonempty. For UnknownKind use the returned effective span,
preserving its independent origin.
Otherwise use Invalid over 0..root.len() with the inner reason. Keep QuerySpan offsets at usize width.

**Entry and dispatch.** Keep the cleanup ProgressSlot outside catch_unwind. Wrap only the one-shot run_from invocation
in AssertUnwindSafe, discard its state on unwind and settle the slot on both returns. Parse arguments, select render,
install progress, then register all nine providers with kit.clone(). A link failure reaches fail through a private
startup error implementing Error, Display (`language: {error}`) and Remedy (Report). Display includes the cause, so
Error::source uses its empty default. Print it once on stderr
as `error: language: {error}`, exit 2. On success resolve start from here, then borrow &languages for edge_at(start,
machine, &languages,
render), pass the registered pair through query::run. Run takes both halves. Validate takes the metadata and the kit.

**Query run.** Parse each text by RyoQlQuery::try_from(QueryView::from(text)); map conversion failure to
RunSchemaError::BlankText (“the query text is empty”)
and the --text remedy before constructing the pool or rows service. Startup errors take precedence. Parse --limit
as u64. For omitted input use RowLimit::DEFAULT, otherwise RowLimit::from(usize::try_from(limit).unwrap_or(usize::MAX)).
Use MemoryBudget::Machine for zero and Bytes(n) otherwise. Enter write_with and open output. Inside its callback build
the pool and rows service. Use FromCorpus for both
repository and inventory. Call rows once and forward its typed result. At printing use
`map_err(|error| error.to_string())`. Lint includes the rule ID when the query count calls for it.
Write the report inside that callback. Apply delivered/Outcome only after close and wait. Terminal write_with runs the
body, closes its pipe and waits;
BrokenPipe succeeds, missing pager uses stdout, other spawn/wait errors take the unwritten path.

**Query validate.** Check blank input first (Failure, exit 1). Use validate(port, kit) for a full check with the
linked languages and empty explicit named/hosted/observation vectors. On service refusal print the inner diagnostic
and remedy (Error, exit 2). On success print ok then relations and operators, each label followed by colon and space,
names comma-space joined, all three lines newline-terminated. JSON has only relations and operators arrays.

**The tests' seam (C7).** `answered` is what the command's tests drive: `query_run_crosses_lint_once` hands it a fake
`RowsUseCase` with a call counter. Exercise a fixed RunReport and a returned RunError in separate runs.
Assert one call and one print per run and compare the printed failure to the returned error’s Display text;
`the_refusal_port_spans_every_validate_refusal` hands `CliRefusal` a fake `ValidateUseCase` answering `Refused`,
`Uncompilable`, `UnknownKind` (located and unlocated) and a report, and asserts `Spanned` for the first four and
`Unspanned` for the last; `query_run_composes_one_scheduler` calls `rows_ports(edge, registered, MemoryBudget::Machine,
Pool
{ scheduler: Arc::clone(&recording), workers }, point_counter)` with a CLI-local recording
`SchedulerPort`. Invoke the lint factory and compare its scheduler with the injected handle using Arc::ptr_eq.
For registration dispatch, open ordinal 1 with two CLI-local recording entries. Check their open counts are 0 and 1.
The product gate runs the 45 frozen answers through the real composition.

**CLI tests (D8).** Test the refusal mapper, scheduler wiring, command dispatch and writer directly.
Use local implementations of ValidateUseCase, SchedulerPort, RowsUseCase and Instruments. Mock each remaining
imported trait at the seam under test. The package exports no test code and enables no dependency test features.
The README test stages its own packages example. The process benchmark calls the binary.

**Files.** As section 5t lists them.

**Other crates' parts:** programs' `BindService` goes into execute's `ScanEnv` and the kit into every service's `new`
(RECONCILE below); there is no operators' `ProfileService`.

## 6. Proof it brings

- **Command tests** check ExitStatus.0, the two reachable remedies, selected render adapters and pager completion.
- **Frozen fixtures** compare recorded(steady(result)); process stdout, stderr, remedies and status are separate.
- **SDK replay** is excluded under D8.
- **From main**: `tests/smoke.rs` (main's crates.io smoke, `test = false`) replaces the tip's `../distribution` test and
  bench entries, as cli spec 0.13.0 places it:

  ```text
  name = "distribution"  @2a207464c:crates/ryo/cli/Cargo.toml:103
  ```

- **Source isolation**: verify that the CLI manifest contains no SDK dependency and the command uses only its listed imports.
- **Not carried**: the 14 `timings` tests (no `--timings`) and the 12 operator and relation tests (describe dropped).
- **Counts** (tests.tsv): 152 rows: carried 30, restated 51, new 4, dropped 67. Run by default in this crate: 73 (146
  rows here less the 67 dropped and the 6 smoke rows, which are main's 3 tests of `tests/smoke.rs`, `test = false`, run
  at release, decision 8); the 6 distribution rows stay under `crates/ryo/distribution` (decision 7). The 4 new `query
  run` tests drive the command through the seam of section 5r (fakes of `RowsUseCase`, `ValidateUseCase` and
  `SchedulerPort`). The `ryo-profile` test is the tools package's (outbound/profile tests.tsv); `ryo` linking no profile
  code is held by the manifest (no profile dependency) and the gate's `nm` line (brief I6).

## 7. Perf gains it carries

Rows of `perf-gains.tsv` whose crate column names edges/cli: 37 and 54 (perf-gains.tsv lines 38 and 55); row 52's names
edges/sdk and inbound/lint, so it is room here, not a gain carried. Row 54 (per-worker memory budget,
`PoolBudget::for_workers`) is KEPT BY the composition of section 5r: one
`ryo_store::Stores::new(ColumnPoolService::new(kit.clone()), kit.clone())`: a clone to `ScanUseCaseImpl::new`, a clone
to
`ProjectPopulationUseCaseImpl::new`, the original moved into `CrossFileUseCaseImpl::new`, and lint hands each job's
active worker count as the `WorkerShare` (store review S3; lint's
`LintPorts.workers`); there is no closure over `stores.worker(active)`; `LocateService::new(kit.clone())` goes into
execute and cross-file (N49).

- **Row 37** (allocator swap; jemalloc -14 to -17% whole process, `engine/STATE.md:3366`). The command-line part is that
  the binary picks the allocator and no library does:

  ```text
  static GLOBAL: tikv_jemallocator::Jemalloc = tikv_jemallocator::Jemalloc;  @2a207464c:crates/ryo/cli/src/main.rs:22
  static GLOBAL: tikv_jemallocator::Jemalloc = tikv_jemallocator::Jemalloc;  @f4ae3bd802:crates/ryo/cli/src/main.rs:22
  static GLOBAL: tikv_jemallocator::Jemalloc = tikv_jemallocator::Jemalloc;  @2a207464c:crates/ryo/cli/tests/replay/main.rs:34
  ```

  KEPT BY: `main.rs` moves path-only; the cli spec's `cli-main` template requires these statics on both sides (a main
  without them is a `cli-main#template` finding, cli spec 0.13.0 CHANGELOG line 49). The pools (columns, tables,
  per-file buffers) are the store's: the command line hands one `Stores` to the scan and the cross-file use case, and
  lint opens each store on the job's own thread with that job's active worker count (store review S3), so tables are
  released on the worker that made them and the share is the tip's ("one `Stores` per call with the call's worker count"
  would divide by the wrong count, row 54).
- **Row 52** (Tastemaker's check: teardown skipped by forgetting the composed services after the output; CPU 52.4 ->
  29.7 s). Its files are Tastemaker's command line and adapter, not Ryo's: Ryo's command line has no `mem::forget` or
  `process::exit` today (grep of `crates/ryo/cli` at the tip). KEPT BY / ROOM: each command composes its own use case
  inside its own `composition.rs` and drops it when `run` returns, so forgetting it after the answer is written would
  land in this crate alone. `query run` is one call per process and hands lint the one keep-nothing adapter
  `kept_run::factory::off(kit.clone())` (owner D4), so nothing waits on a teardown to reach disk. Not proposed: not
  measured for
  `ryo`.
- **Aim 3.** The changes of section 10.3 that land inside the command line alone: the binary's allocator (row 37's
  `main.rs` part), and a teardown skip like row 52's. The move of `query run` onto the executor (7360de99c4, 2bde413a94;
  no figure of its own) crossed the command line and the SDK; with decision 2 it lands in inbound/lint alone. Still
  crossing into this crate: any change that adds or changes a part of `ryo_lint::LintPorts` (row 54's per-worker stores,
  row 13's parked frozen plan shared by every worker, a cache mode as in rows 2, 14 and 53): the command line composes,
  so it edits its `composition.rs`, as the SDK edits its own. That is the agreed price of composing at both edges; it
  touches no other crate.

The scan in this composition implements upgrades.md section 4. Execute binds and prepares admitted screens once per
target and compatible load, including unclaimed. Homogeneous jobs borrow the matching FrozenScan at worker open.
Measure fastapi bindings at six shards (412), prep at ten workers
(0.351 CPU-s), and the eight workloads’ ten-worker wall, CPU and heap. Section 4.6 qualifies the TypeScript, Rust
and cross-file evidence. G1 and G3 also price root. G1 judges every total and each non-std share of at least 1%.

## 8. Benchmarks that cover it

- **The three linter benchmarks** (Python Ruff, TypeScript Oxlint, Rust Clippy) and `benchmark-collector`: they call
  nothing in this crate today (no manifest depends on `idiomatic-sh-ryo`; they lint through the SDK) and nothing after.
  The allocator they run under is the collector's own, not this binary's.
- **The `commands` bench** (tip only): six workloads, one per command, CPU per round in Bencher format, run by
  Asymptote's `performance` tool:

  ```text
  run = ["cargo", "bench", "--locked", "--workspace", "--bench", "commands"]  @2a207464c:crates/ryo/asymptote.toml:211
  ```

  It reaches for `ryo_cli::resources::edge_at`, `ryo_cli::output::Format::Quiet`, `ryo_cli::outcome::Outcome::Success`,
  the six `command::run` and their argument types, and, outside the crate, `ryo_language::...::RootPath` and
  `ryo_values::...::MachineWorkers(1)`. Main deleted it (cli spec 0.13.0, "owner, option 1"). Since the new branch takes
  main's five commits, the build has no `commands` bench and keeps no public item for it. Four lock files under
  `crates/ryo/.asymptote/operations/` name `query/run` or `operator/list`; they go with the bench (section 11). The
  crate's own `performance` bench replaces it (PROFILING below).
- **Release smoke.** installs_and_runs uses smoke.rs. links_its_languages runs the installed comment query over the
  replay/sdk.rs:15-47 fixtures, including JSONC and both TypeScript extensions. Check every expected path and comment.

## 9. Checks

IMPORTS: lint, validate, language, corpus, cache, scheduler, store, programs, ryoql, plan, operators, tree, screen,
  execute, project, relations, table, languages, instrumentation

No profile: the package has no dependency on idiomatic-sh-ryo-profile (owner D5). Measure: `ryo`'s `main` passes
`instrumentation::Off`, and the composition hands a clone of whatever kit `run<I>` was given to every service's
`new`.

CROSSED: per request

- The direction table lets an edge import inbound and the factories of what it composes. The use cases called are lint's
  `RowsUseCase`, validate's `ValidateUseCase` and scheduler's `WorkersToStartUseCase` (section 5r); the rest are named
  in compositions (`query run` composes lint's parts) and, for `relations` and `table`, in printing an absent span.
  `languages` is the nine language crates, always linked (F17). `project` is the package `idiomatic-sh-ryo-cross_file`.
  No other edge: the CLI has no SDK dependency.
- No layout word in a signature: no public item names a table, column, row slot or store type.
- Crossed once per command run: one composition, one use-case call, one print. Nothing in this crate runs per file.
- check-graph.py: 21 sheets, 0 failures.

## 10. Decisions for the owner

1. **The command line composes `query run` itself, or calls the SDK.** Example: at the tip
   `let report = ryo_sdk::query::run(` (command.rs:50) with the SDK as a normal dependency (Cargo.toml:22), against
   `edges-apart` (tastemaker.toml:36); on main the command built core's lint use case with fourteen ports
   (composition.rs:23-91). Why: two edges that share nothing is the existing rule, and "built in the SDK and again in
   the command line" is the plan's first draft. What we get: the command line names 15 Ryo crates in its composition
   instead of one, and a constructor change in `LintPorts` is made in both edges. My pick: compose here, as main did.
   Accepted (owner: accept all picks for now): the command line builds `query run` itself, as the released version did.
2. **Where `query run`'s table is shaped.** Example: the tip's SDK `query::run` (entry.rs:20-106) turns texts into
   rules, checks the headings a second time, runs the lint and turns findings back into rows with `rule`, `line` and
   `column`; main did the same split between the command (texts to rules, schemas.rs:74-110) and core's lint (rows of
   the rules' columns). The lint draft's `rows` (its decision 2) answers a `LintReport` and a total, and the SDK draft
   keeps the shaping as "the edge's own" (`ryo::query::RunReport`, edges/sdk api.txt line 113). Why: with decision 1,
   that shaping (about 85 lines) would be written twice, in the SDK and here, and a change to how `query run` answers
   would cross both edges. What we get: one place; both edges only print. My pick: ask the lint sheet to answer the
   finished table from `rows` (columns, rows of `Slot`, total, shown, unread), taking the root and the query texts; this
   crate then prints only. If the owner keeps the SDK draft as it is, this crate carries its own private copy of the
   shaping (main's split: texts to rules here, as schemas.rs:74-110 did) and nothing in api.txt changes. **Settled by
   review B8:** lint's `rows` takes `RunRequest { root, queries, limit }` and answers the finished `RunReport`; the SDK
   re-exports it under the names users write; this crate prints.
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
   `edge_at` and the test support, and Tastemaker's and Asymptote's command lines take the same version. Accepted
   (owner: accept all picks for now): keep the surface the cli spec writes (the sheet's own pick: no new
   `idiomatic.arch/cli` version for this build). Superseded by decision 9 (cli spec 0.14.1).
4. **One language list.** Example: `linked()` (languages.rs:25), `linked_connections()` (:40), `linked_sdk()` (:72) and
   `skipped()` (:97), all written by `build.rs`. Why: three lists of one thing, two of them public for tests. What we
   get: one `connections()` building `ryo_language::Languages`, the skips read from each connection's walk engine
   (`WalkEngine::skips`, outbound/language api.txt line 95).
   `build.rs`'s generated text changes with it. `LanguagePort` is implemented for `Languages` only, and `query run`
   hands a port to lint (`LintPorts.languages`), project and validate; the language listing has `impl LanguagePort for
   &L`, and holders call through `Arc<dyn LanguagePort>` by deref, so each command builds one set and shares the port.
   The scan obtains metadata and worker entries from the same registrations. Accepted (owner:
   accept all picks for now): one language list.
5. **Scope of CLI tests.** Accepted under D8. Omit the 39 SDK replay cases and their dev-dependency.
6. **`ryo_lint::LintError` exhaustive or not.** Example: the tip's `impl Remedy for ryo_sdk::query::RunError` ends in
   `_ => Next::Report` (remedy.rs:96) because `RunError` is `#[non_exhaustive]` (sdk query/run/errors.rs:7), while
   `remedy.rs` denies `clippy::wildcard_enum_match_arm` so a new variant does not compile until it has a next step.
   inbound/lint lists `LintError` with no `#[non_exhaustive]` (inbound/lint api.txt); against an exhaustive enum, a
   wildcard after the named arms is unreachable (`-D warnings` refuses it). Made (structure, ledger L58):
   `LintError` is exhaustive; `remedy.rs` names all 16 variants with no wildcard arm; `RunError`, which lint marks
   `#[non_exhaustive]` as at the tip, keeps its one `_ => Next::Report` arm.
7. **The tip's distribution proof.** Example: six tests of
   `crates/ryo/distribution/target_test.rs`, `proof/contract_test.rs` and `proof/summary_test.rs` prove what main's
   `tests/smoke.rs` does not (registries have targets and are declared, findings mismatches refused whatever the speed,
   dependencies isolated, symlinks cannot escape, a summary independent of order). **Recommend: keep it in place until
   release work (distribution last); it costs nothing at runtime.** Accepted (owner: sure.): kept in place (tests.tsv,
   the six rows carried) until release work.
8. **The three cargo smoke tests.** Example: `registries/cargo/smoke_test.rs` is restated onto
   main's `tests/smoke.rs`, which is `test = false`, so they stop running in the suite. **Recommend: release-only, as
   the cli spec places it.** Accepted (owner: sure.): release-only.
9. **Command-line templates.** Accepted. Ryo locks `idiomatic.arch/cli` 0.14.1 in its own `tastemaker.lock`.
   The generated crate exposes the resources module and its command, run and CommandLine items. CLI tests own their
   inputs. Internal helpers have crate visibility.
   The templates write ProgressLine, ExitStatus, RemedyText and the typed Edge. The read-only command tree
   omits dry-run output. See tm-entries.md section 4 and api.txt for the generated surface.
   Tastemaker and Asymptote use 0.13.0.

10. **Pager selection.** Accepted (U3, owner: "sure default you set"). Inject less -FRX for terminal stdout, direct
    output otherwise.
    Missing program falls back to stdout, other spawn and wait failures reach stream.
11. **How the compositions name the services' environments.** Example: every service takes the kit through `new`, so a
    marker must write `type Instruments = I` for the `I` of `run<I>`; lint's `resident_memory` answers an `impl
    RuleBudget`, which no marker can name. Made (structure): markers generic over `I`, the cross-file's and
    lint's also over `B`, the budget's type; `build` answers `Box<dyn RowsUseCase>`, crossed once per run.
12. **Where the progress line lives.** Example: `static PROGRESS: std::sync::Mutex<Option<indicatif::ProgressBar>>`
    (progress.rs:12 at 2a207464c), a process-wide value `settle()` reaches. Made (structure: a dependency handed in for
    a static): `run` makes a `ProgressSlot`, hands it to `render(format, slot)` (the layer draws into it) and settles it
    after `catch_unwind`; every print settles through `Render::settle` first, at the same points as the tip.
13. **How JSON reaches stdout.** Example: the tip prints JSON through `Encoded::json` (output.rs:268-270), holds the
    whole document only for JSON (`written`, output.rs:159-180) and builds `RowsSchema` with `json: format ==
    Format::Json` (output/schemas.rs:147); 19 of the 45 frozen answers use `--json`. Made (structure):
    `Render::answer(&dyn Encoded)` and `Render::document() -> Document { Whole, Lines }`, which `written` and
    `RowsSchema` read.
14. **Where `ryo-profile` lives (owner D5).** Accepted (owner decision D5: "5. agreed shouldbnt be part of ryo"): not
    in this package; `cargo install idiomatic-sh-ryo` builds and installs `ryo` only and compiles no profiling tool
    crate; the tools package `tools/profiler` calls `resources::run(here, machine, CommandLine(rest), adapter)`
    (ledger L48, L77).
15. **What `query run` hands lint to keep between calls (owner D4).** Accepted (owner decision D4: "4. you should do
what
    is best for ryo's perf profile and tm will figure it out after" / "we've worked hard to avoid ... many paths and
    just hve a single one"): the one keep-nothing adapter `kept_run::factory::off(kit.clone())`, since `query run` is
    one call per
    process; lint asks it on every call and never branches on it.
16. **Refusal mapping.** Made (reading of the code). Apply section 5r only after lint calls the port. Lowering
    MissingParameter and UnknownKind bypass it (sdk lint/session/entry.rs:181-203, validate/schemas.rs:229-268).
17. **How `query run`'s failure is printed.** Example: the tip printed the SDK's `RunError` through
    `RunSchemaError::Failed` (query/run/schemas.rs:11-12), its wording the SDK's mapping (sdk
    query/run/schemas.rs:39-69).
    Made (structure, M3.9 and M3.14). Rows returns lint's RunError directly. Print its Display text.

18. **CLI test inputs (D8).** Accepted. Owner: "crates should be self contained" / "you can just mock the fixutr".
    Export no test code or features. Test CLI implementations directly and mock dependencies locally.

## 11. Not checked

- The languages sheet was not read; each language's `linked() -> LanguageConnection` is the plan's first draft's claim.
  Of the lint and validate sheets only the parts named here were read (their listings, lint's decisions 2 and 5,
  validate's constructor).
- Whether Tastemaker passes at the tip (the `edges-apart` finding of section 3 is from reading, not from a run). No
  test, bench or check was run.
- Tastemaker's and Asymptote's command lines against the cli spec (decision 9): all three products' `tastemaker.toml`
  hold their command line to the same spec, `{ spec = "idiomatic.arch/cli", include = ["cli"] }` (asymptote line 32, ryo
  line 115, tastemaker line 34 at 2a207464c, each with its own library, product and `writes`); under decision 9 they
  keep 0.13.0 and Ryo's takes 0.14.1.
- The four `.asymptote/operations/*.lock` files that name `query/run` or `operator/list`, read at 2a207464c: each is a
  `[[perf]]` lock record of the `performance` tool, `benchmark = "query/run"` (2e893bfb.., febd5e64..) or
  `"operator/list"` (c7bc9615.., cc3a903d..), measure `cpu-ms` (e.g. `best = 1.899` for query/run): bench ratchets that
  go with those benches.
- `build.rs` (164 lines at 2a207464c), for decision 4: it writes `src/languages.rs` from four text constants, `HEAD`
  (`linked`, `linked_connections`, the start of `connections`), `TAIL` (the start of `linked_sdk`), `SDK_TAIL` (the
  start of `skipped`) and `END`, with three lines per language between them (a `handles!` push into `connections`, an
  SDK `Language` push into `linked_sdk`, a `skips!` extend into `skipped`). Under decision 4 `TAIL`, `SDK_TAIL` and two
  of the three per-language lines go: `connections()` builds `ryo_language::Languages`, the skips are read from each
  connection's walk engine, and the imports name `ryo_language`,
  not `ryo_core`.
- `timings.rs`, `output/pager.rs`, `output/progress.rs` bodies: read only for what they import (tracing, indicatif;
  no Ryo crate).
- tests.tsv identifies every omitted CLI replay case and its D8 rationale.
- Whether `ryo_store::Stores` does at run time what `LintPorts` needs: the composition type-checks in this crate's
  `tests/fit.rs` against the stubs (`Stores<ColumnPoolService<I>, I>` as both environments' `StoreFactory`); the bodies are
  proved by the table spike.
- The build gate compares recorded(steady(result)) for all 45 fixtures.
- Line counts exclude `benches/` and `tests/`; the plan's 3,344 for the tip differs from my 3,319 by method (not
  reconciled).

## Reconcile

Parts of the composition that come from the other crates' listings:

- The composition (sheet 5r) as the SDK composes its rows edge, plus the nine languages' `linked(kit)` (the command
  line links its languages), `WorkersToStartUseCaseImpl::new(machine, kit)` with `.workers_to_start(asked)`, and lint's
  `refusal` as `Arc::new(CliRefusal { validate })` over its `ValidateUseCaseImpl` (`answered` does no after-call
  wording). IMPORTS names `tree`. moves.tsv: scenarios.rs and the replay rule are left behind to benchmarks;
  governing.rs (35-81) and manifests.rs (6-11, 33-55, 108-141) carry the inline-query tests and `workspace()`; main.rs
  keeps `mod governing;`/`mod manifests;`; base.rs drops `mod rules` and `parameter`; the workspace members list the
  three linter-bench packages. tests.tsv: the 18 scenario rows go, the three inline-query tests are carried.
  tm-entries.md: the alias is `crate-cli`, the cli line takes main's `probe` and `languages`; the cli spec 0.14.1 is
  decided (decision 9). check-files.py admits the cli spec's `resource` and `command-module`.

## Profiling

Composes the kit (no point of its own); see the work order's PROFILE item and the locked profiling spec
in spec.md section 9.

No point here (one line per place: per cell, per row, per element or per token; measured out of process by crate):

- one cell rendered: none: per-cell

Swappable parts injected through `new`: the adapter `run<I>` is handed (`ryo`: `InstrumentsOff`; the tools package's
`ryo-profile`: a `ryo_profile` adapter, whose lines are the only timing output); the render picked from `--format`; the
global allocator. There is no `profile` build and no `--timings`.

The bench (O4, settlement 7): `benches/performance.rs` is the crate's `performance` bench (moves.tsv row), one bench per
command, run by the Asymptote template; the never-run `commands` bench stays deleted (cli spec 0.13.0, "owner, option
1"). No cargo features: no `metered` feature (settlement 6), no `profile` feature; the real tools are
`ryo_profile`'s, reached by the tools package's `ryo-profile`.
