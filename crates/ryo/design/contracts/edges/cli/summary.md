# cli: one page
DATAFLOW 29 Nov (bead ryo-fmx3.1.13.23.4.132; dataflow.md D16-D19; sheet 5df): the composition's `globs` is lint's `path_globs::factory::globset()` (the path globs moved there from corpus).
DESCRIBE DROPPED 29 Nov (owner: "crate? delete both."; bead ryo-fmx3.1.13.23.4.131): `ryo operator list|describe` and `ryo relation list|describe` go, with their benches (`benches/performance/{operator,relation}`), tests, the two describe remedy tests and the four describe `Remedy` impls; `describe` leaves IMPORTS; two commands remain, `query run|validate`. There was no `query describe` command at the tip. Sections below that name them are the record.
REVIEW 29 Nov (bead ryo-fmx3.1.13.23.4.160; review.md beside the sheet): `query run` builds lint's rows use case and the scheduler's workers-to-start use case, as those crates now offer them; two test-support functions are public again for the crate's own replay suite, behind the test-only `fixtures` feature; decision 9 is new and open.

**What it does.** The `ryo` program. Turns one command line (`ryo query run ...`) into one call of a use case, prints
the answer in the chosen format and exits with the right code.

**Where that code is today.** `crates/ryo/cli`: 3,319 lines of Rust plus 2,272 lines of unit tests, six commands
(`operator list|describe`, `query run|validate`, `relation list|describe`). Five commands build their use cases
themselves; `query run` calls the SDK instead, which breaks the rule that the two edges share nothing. The new crate
keeps two commands, `query run` and `query validate` (the other four are dropped with describe), and builds both itself,
as the released version did.



**How it is measured.** It holds no point of its own: it composes the measuring kit and hands a clone to every service's `new`: `InstrumentsOff` (every tool off) in the product and gate images [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: was the gate kit, every tool off but build 139's run counters]; with the opt-in feature `profile` (off by default), the `ryo-profile` binary runs the command on the real tools of `ryo_profile` and prints their METER rows [changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that"]. It is measured out of process by crate and by its bench. [new: PROFILING 29 Nov] [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]

**No timings flag.** [changed: NO-TIMINGS-FLAG 30 Nov: owner "i dont want flags. i want different adapters"] The `ryo` binary has no `--timings`: it passes `InstrumentsOff` and prints no timings, and reads no clock (the old timing views, their `Instant` reads and `tracing` spans are gone, with their 14 tests). Timing a run is the second binary, `ryo-profile`: it passes the measuring adapter chosen once at its edge (every tool, or the one `--tool <name>` names, such as `--tool clock`) and prints that adapter's lines after the run. The progress line's subscriber, which the timings code used to install, is installed by the private `output::progress::install`. The crate is inside the `no-local-timing` rule again.

## The public API

Everything another crate can use. Simplified from `api.txt`, which is the exact form a builder must match.

Three kinds, shown apart (bead ryo-fmx3.1.13.23.4.115, owner 28 Nov: "the ONLY contracts that we should see are the use cases"): USE CASES is the contract this crate offers; PORTS the contract it needs or implements, with what an implementer must build; FACTORIES is not a contract, only the wiring an edge calls. Everything else is private (api.txt, NO LONGER PUBLIC, gives each reason).

### USE CASES

```rust
// Called by the binary's `main`, once per run.
/// Once per run: parse the arguments, run the one command, return the exit code.
pub fn run(here: RootPath, machine: WorkerCount) -> ExitCode;   // TM 28 Nov: no bare type anywhere in the command line
/// Once per run (and by the contract tests): the whole command tree.
pub fn command() -> clap::Command;
// SURFACE 28 Nov: the six commands, the edge, the outcome and the output formats are the command line's own, private.
```

### PORTS

```rust
// none
```

### FACTORIES (not a contract)

```rust
// No adapter factory. Test support only, behind the test-only `fixtures` feature (never in the release binary):
// the crate's own replay suite is a separate test program, so it needs these two public.
/// The languages this build links: the one list.
pub fn linked() -> Languages;
/// The directory, beneath a project's root, where `ryo` keeps its store.
pub fn store_directory() -> CacheDirectory;
```

Private now: 99 lines of api.txt (each with its reason under NO LONGER PUBLIC), among them those this page showed: `Edge`, `Encoded`, `Format`, `FormatSwitch::format`, `Next`, `Outcome`, `Outcome::code`, `ProgressLine`, `Remedy`, `Remedy::next`, `RemedyText`, `RunArguments`, `Timings`, `TimingsGuard`, `TimingsTree::print`, `edge`, `edge_at`, `fail`, `install`, `layer`, `outcome`, `present`, `progress`, `query`, `quiet`, `timings`, `written`. The operator and relation commands are gone (describe dropped). [changed: NO-TIMINGS-FLAG 30 Nov: owner "i dont want flags. i want different adapters"]: now 98 private lines; `Timings`, `TimingsGuard`, `TimingsTree::print`, `timings` and the timing `install` are removed, not private (no `--timings`); `install` is now `output::progress::install`.

No crate may import this one, so these items exist only for its own binary and its own tests. Their shape is written
by the shared Tastemaker spec for command lines, which Tastemaker's and Asymptote's command lines also follow.

## The contract: what it promises

1. **One command, one call.** Each run builds one use case, calls it once and prints its answer once; nothing here
   runs per file.
2. **It composes; it does not compute.** `query run` hands lint the request and prints the finished table lint
   answers; the table is shaped in one place, not here.
3. **It shares nothing with the SDK.** The SDK is used only by the tests, never by the program itself.
4. **Every error says what to do next**, and the exit code follows the outcome.
5. **The answers stay the same**: `query run` prints the 45 recorded answers byte for byte.

## How it's enforced

| Check | What it catches | When |
|---|---|---|
| Rust compiler and `Cargo.toml` | `cli` may depend on exactly these: `lint`, `validate`, `language`, `corpus`, `cache`, `scheduler`, `store`, `programs`, `ryoql`, `plan`, `operators`, `screen`, `execute`, `project` (package `idiomatic-sh-ryo-cross_file`), `relations`, `table` and the nine language crates; any other import fails to build. The SDK only for tests. | every build |
| The listing check | The built crate's generated public API (with the `fixtures` feature) must equal `api.txt` line for line. A new public item or a changed signature fails. | every gate |
| Tastemaker rules | `cli-crate` (the crate spec) and the shared command-line spec (`idiomatic.arch/cli`, a new version for Ryo, decision 9); `edges-apart` (no SDK crate in the program); `import-directions` (no crate imports `ryo_cli`); `library-surface`, `internal-package-allowlist`, `no-negated-feature-cfg`, `no-language-names`; `test-only-features` (the two test-support functions stay out of the release binary). | pre-commit and CI |
| Contract tests in the crate | 141 tests run by default (tests.tsv, 167 rows less 14 dropped, the 6 smoke rows that run at release and the 6 distribution rows kept where they are): the generated command-line (7) and command-tree (11) tests and the README test (1); unit tests carried as they are; tests restated for moved types: error remedies (6), `query run` (5, over the 45 recorded answers) and its arguments (3), `query validate` (4), the language list (2); the replay suite (61); 4 new tests that drive `query run` with fakes of lint's and validate's use cases and of the scheduler. | `cargo test` |
| The gate against build 139 | Same findings on all twelve workloads; no speed, memory or start-up figure worse than build 139 beyond its measured noise floor (gate-outcome.md). | once, at the end of the build |

## Your decisions (my pick in bold)

### Decided (owner, 29 Nov: "Accept all picks for now is good"; every pick below is accepted, the earlier made and settled ones as they were)

1. Should the command line build `query run` itself, or call the SDK as it does today? **Build it here**, as the
   released version did: the rule says the two edges share nothing. The cost: a change to lint's parts is made in
   both edges.
   Accepted 29 Nov (owner: accept all picks for now): the command line builds `query run` itself, as the released version did.
2. Where `query run`'s table is shaped. Settled by review B8: **lint's `rows` answers the finished report**; the command line prints.
3. Keep all 59 items the shared spec writes, or cut to the 3 the program needs (`run`, `command`, `edge_at`) with a
   new spec version for all three command lines? The review says cut; I said keep. **You decide.** The progress line's
   two named cases (above, in place of "maybe a layer") need that new spec version too.
   Accepted 29 Nov (owner: accept all picks for now): keep the surface the cli spec writes (the sheet's own pick: no new `idiomatic.arch/cli` version for this build).
   [changed: PICKS 29 Nov: pick 10 (cli 21.9): Ryo's command line is checked against `idiomatic.arch/cli` 0.14.0: superseded by decision 9 (cli spec 0.14.0)]
4. One language list in place of three generated ones. **One list.**
   Accepted 29 Nov (owner: accept all picks for now): one language list.
5. The replay suite (61 tests) proves lint through the SDK, not the command line. Made 28 Nov (owner: make it now): **keep it
   here**, restated only where it names `linked_sdk`; no later move.
6. Lint's error type stays open to new variants (for SDK users), so the command line keeps one catch-all "report it"
   arm. **Keep it open**; a test names every variant known today.
   Accepted 29 Nov (owner: accept all picks for now): `LintError` stays open (`#[non_exhaustive]`); one catch-all arm; a test names every variant known today.
7. Six distribution tests prove things the smoke test does not. **Keep them** until release work.
   Accepted 29 Nov (owner: sure.): kept.
8. The smoke tests run only at release, as the command line's spec places them. **Release-only.**
   Accepted 29 Nov (owner: sure.): release-only.
9. Which version of the shared command-line spec Ryo's command line is checked against. The spec's current version
   writes each file whole: a progress layer that is "maybe a layer" (`Option`), an exit code as a bare `u8`, a dry run
   as a bare `bool`, and every item public. This listing follows your later rules instead (no `Option`, no bare types
   even in the command line, only the use cases public), so under the current version Tastemaker fails it, and
   decision 3's accepted "no new spec version" cannot hold beside them. **Recommend: a new version (0.14.0) whose
   templates write this listing's shapes, used by Ryo alone; Tastemaker's and Asymptote's command lines keep theirs
   until they move. Decision 3 then reads "superseded by decision 9".**
   Accepted 29 Nov (owner: "sure whatever those look fine"): a new version, `idiomatic.arch/cli` 0.14.0, whose templates write this listing's shapes (`ProgressLine { Drawn, Silent }`, `ExitStatus`, `DryRun`, `RemedyText`, `EventName`, Ryo's typed `Edge`, every item but `resources::{command, run}` `pub(crate)`), locked by Ryo's `tastemaker.lock` alone (tm-entries.md section 4); Tastemaker's and Asymptote's command lines keep 0.13.0 until they move. Decision 3 now reads "superseded by decision 9".

## Callers to update

Applied 28 Nov (reconcile). lint: two named factories `disk_corpus`/`given_corpus` (this sheet's section 5 closure split; `query run` calls only `disk_corpus`). At the build: Tastemaker's cli spec `output-progress` template (0.13.0 `spec.toml:799`) and Tastemaker's and Asymptote's `output/progress.rs:23` take `ProgressLine { Drawn, Silent }` in the new spec version. [changed: REVIEW 29 Nov: decision 9: the new version (0.14.0) is locked by Ryo alone; Tastemaker's and Asymptote's command lines change only when they take it.]

REVIEW 29 Nov: the reconcile pass takes the list in review.md, "Needs other crates" (the probe's `query run` path and composition list in checks/dataflow_paths.py, the cli spec 0.14.0 and the `probe`/`languages` params in tm-entries.md, check-files.py's `resource` role).

Applied 28 Nov (domain reconcile): compositions name the domain `*Service`s (checked against the operators, relations, ryoql, plan and programs listings); `Cells::location`.

**Full detail for a builder:** `sheet.md` (about 670 lines; section 5r is the composition) and `api.txt` (238 lines). You don't need them to decide.
