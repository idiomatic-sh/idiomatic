# lint: one page

**What it does.** Takes a list of lint requests (rules plus the files to check), runs them all as one job, and hands
back one report, or one refusal, per request, in the order they were asked.

**Where that code is today.** Inside the SDK, not in a crate of its own: the SDK's lint folder is 2,523 lines, most of
it one 911-line file that keeps a hidden session per linter in a thread-local map and drives the executor directly.
Core's old `LintUseCase` trait (541 lines with its types) has no implementor; the new crate puts the call behind it.

## The public API

Everything another crate can use. Simplified from `api.txt`, which is the exact form a builder must match.

```rust
// What the crate offers. The SDK's `Linter` and the command line's `query run` call it.
pub trait LintUseCase: Send + Sync {
    /// Once per call: many requests in, one result per request out, in request order.
    fn lint(&self, requests: Vec<LintRequest>) -> Vec<Result<LintReport, LintError>>;
    /// Once per `query run`: run the queries over a folder and answer the finished table, held to a memory budget.
    fn rows(&self, request: RunRequest, memory: &dyn MemoryPort) -> Result<RunReport, LintError>;
}

// What it must be handed for `rows`: how much memory there is (its own port; `memory::sysinfo` is the real one).
pub trait MemoryPort: Send + Sync {
    fn budget(&self) -> Result<MemoryBytes, MemoryError>;
    fn resident_bytes(&self) -> Result<MemoryBytes, MemoryError>;
}

// How an edge builds it, once: every crate lint calls, named, in one struct.
// `disk_corpus(root, beside)` makes a corpus over a folder; `given_corpus(files)` one over files held in memory.
pub struct LintParts<..> { languages, load, screen, scan, cross_file, disk_corpus, given_corpus, globs, cache,
                           scheduler, workers, stores }
impl LintUseCaseImpl<..> { pub fn new(parts: LintParts<..>) -> Self; }

// What goes in.
pub struct LintRequest { source_language, root, rules: BTreeMap<RuleId, Rule>, files, hosted, corpus: Corpus, .. }
pub struct Rule { query: RyoQlQuery, parameters, include, exclude, .. }
pub enum Corpus { Given(Vec<CaseSource>), Disk(CorpusListing) }
pub struct RunRequest { root, queries: Vec<RyoQlQuery>, limit: RowLimit }   // RowLimit::DEFAULT is 20

// What comes out.
pub struct LintReport { findings: Vec<Finding>, unread, unknowns, skipped }
pub struct Finding { rule: RuleId, subject: Slot, key, place: Place, columns }
pub struct RunReport { columns: Vec<Heading>, rows: Vec<Row>, unread, total, shown }
pub enum LintError { Unrunnable { id, reason }, MissingParameter { id }, Rule { id, error }, TooLarge { .. }, .. } // 16
pub fn print_measurement();   // benchmark builds only: prints the `CHECK_SESSION live` line
```

The parts are type parameters fixed at build time (no indirect call per file); edges hold one `Box<dyn LintUseCase>`.

## The contract: what it promises

1. **N requests in, N results out, in order.** A refused request gets its own error; the others still answer.
2. **One preparation per call.** Every request's rules become one load, screens are prepared once per language, and
   the files are spread over the workers once, however many requests there are.
3. **The cache is asked first.** A request whose files and rules are all kept is answered without loading or running
   anything; whatever the cache should keep is on disk before `lint` returns.
4. **Each file is read once per call, inside its worker**, and no bytes are held between steps: memory follows the
   files being worked on, not the workspace. What crosses files goes to `project` during that one read.
5. **No hidden shared state.** No thread-local session, no "run on the owner thread"; two callers on one linter run
   side by side, and a call made from inside another scheduler job does not deadlock.
6. **Rules in `rows` are numbered by their query's place, from 1**, so an edge can find and word a refused rule.

## How it's enforced

| Check | What it catches | When |
|---|---|---|
| Rust compiler and `Cargo.toml` | `lint` may depend on exactly 14 crates (`table`, `symbols`, `relations`, `operators`, `ryoql`, `plan`, `programs`, `screen`, `execute`, `project`, `language`, `corpus`, `cache`, `scheduler`): no other inbound crate and no `store`. A compile-time check that `Box<dyn LintUseCase>` is `Send + Sync`. | every build |
| The listing check | The built crate's generated public API must equal `api.txt` line for line. A new public item or a changed signature fails. | every gate |
| Tastemaker rules | `crate-lint` and `nu-hex-lint`; the stale `pipeline` spec re-pointed at this crate; the stale lint allocation entry re-pointed or removed with a reason. | pre-commit and CI |
| Contract tests in the crate | The contract test every implementor runs (3 cases); main's 19 use-case tests (97 cases), 4 scenario examples and `open`'s 3 tests restated; the SDK's 42 lint tests carried; the whole-path allocation test restored. New seam tests: one load per call for N requests; one screen per language; a full cache hit calls neither load nor scan; `rows` checks memory before reading; a nested call at 1, 2 and 10 workers; files shared by requests with different host rows. The command line's 45 frozen `query run` answers prove `rows` byte for byte. | `cargo test` |
| The gate against build 139 | Same findings on all twelve workloads; no speed, memory or start-up figure more than 0.5% worse. | once, at the end of the build |

## Your decisions (my pick in bold)

1. Many request words (rule id, path, parameter name, language name) are defined twice today, once in the SDK and once
   in the crate that owns the idea. **One definition each, in its owner; lint keeps only lint's own words.**
2. `query run` needs the same run as lint but prints a table. **A second call, `rows`, that returns the finished
   table**, with the memory budget passed to that call only; the SDK's `Linter` still shows only `new` and `lint`.
3. Today an identical later call is answered from a short list of past answers: a second cache, whose hashing cost
   about 600 million instructions to reuse 205 of 46,831 calls. Made 28 Nov (owner: make it now): **drop it.** Measured
   at the gate: the Tastemaker check at one and ten workers no more than 0.5% slower than build 139.
4. What one call keeps for the next. **Kept answers live in the cache; lint privately keeps the last prepared rules
   and glob matchers behind a short lock.** No thread-local session, and nothing of it public.
5. Contracts lint no longer calls: `OpenUseCase` folds into lint, the row writer goes to the command line, the
   line/column helper to `execute`. **As listed; `OpenUseCase` needs your yes**, since a designed use case is folded.
6. Warm reruns: build 139 answers a Django rerun in 32 ms; the drafted cache measured 87 ms. Measured at the gate: **Django warm rerun no more than 32 ms and one edit no more than 177 ms against build 139 (+0.5%)**,
   with the cache replaying cross-file answers; if either is slower, the sheets change, not the bar.

## Callers to update

Applied 28 Nov (reconcile). sdk 5 and 5s: `disk_corpus`/`given_corpus` (lint's names kept); cli 5: `disk_corpus` over `factory::ignore`, `given_corpus` over `factory::memory`, no `Some`/`None` arms.

**Full detail for a builder:** `sheet.md` (643 lines) and `api.txt` (221 lines). You don't need them to decide.
