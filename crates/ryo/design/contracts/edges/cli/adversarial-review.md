# Adversarial review: edges/cli (bead ryo-fmx3.1.13.23.4.71, 28 Nov)
Reviewer wrote nothing here. Read: COMMON.md, the cli sheet.md and api.txt, review.md, perf-gains.tsv,
domain/table/spike.md, and the listings the cli names: lint, validate, describe, language, corpus, scheduler, cache,
store (and its adversarial review), programs, ryoql, plan, operators, screen, execute, project, relations, sdk. Code
read with `git show` at f4ae3bd802 and 2a207464c only. Checks before: quotes 1,585/0, types 578/0, graph 21/0.

The cli's public surface (58 items, all for its own binary and tests) is viable as drafted: every path is the tip's,
the changed types exist on their owners' listings. The findings are in the private composition of `query run`, which
the sheet specifies and which is where every perf row touching this crate lives.

## Blocking
**C1. `query run` composes `ryo_cache::memory()`; the tip and the cache sheet compose `discard()` (perf row 52).**
sheet.md section 5 (old line 213), section 7 row 52, api.txt "named here" line. The tip's `query::run` builds
`Linter::new(languages, pool.clone(), sdk::Cache::None)` (sdk entry.rs:69), main's SDK maps `None` to
`lint_store::factory::discard()` (composition.rs:117), and the cache sheet (sheet.md:357) says "`query run` keeps
nothing: it composes `discard()`, not `memory()`". `memory()` keeps every record in the process: work and allocations
per file that nobody reads, in the one command a user times. Fix (applied): `ryo_cache::discard()`.

**C2. Two schedulers would start two pools.** The draft gives `LintParts.scheduler` a `ryo_scheduler::rayon(..)` and
lists `ryo_project::CrossFileUseCaseImpl` without its parts; project's `new(L, W)` takes a `SchedulerPort` too
(project api.txt:47). Two `rayon(WorkerCount)` calls make two pools of N threads; main built one
(`Arc::new(scheduler::factory::rayon(started))`, cli composition.rs:84), the tip one `WorkerPool` (command.rs:52).
Fix (applied): one `Arc::new(rayon(workers))`, cloned into both through scheduler's `impl SchedulerPort for Arc<P>`
(scheduler api.txt:21); crossed once per job, not per row.

**C3. The store is built with the wrong count (perf rows 54 and 37).** The draft: "one `ryo_store::Stores` per call
with the call's worker count" and, row 37, "hands the store the call's worker count through `LintParts`". The store
listing after its adversarial review (S3) is `Stores::new()` (no argument) and `Stores::worker(&self, WorkerCount)` per
job with the job's active workers, as the tip divides by `count.min(jobs.len())` (worker.rs:127, :194). Dividing once
by the call's count gives a one-file request a tenth of the pool on ten cores. Fix (applied): `Stores::new()` and the
closure `move |active| stores.worker(active)`. Lint's `St` is now `Fn(WorkerCount) -> S` (its own review).

**C4. `LintParts` has no `check`; the draft listed `ryo_ryoql::CheckUseCaseImpl` among lint's parts.** lint api.txt:39
`LintParts { languages, load, screen, scan, cross_file, corpus, globs, cache, scheduler, workers, stores }`. The check is
validate's (`ValidateUseCaseImpl::new(C, L, G)`, validate api.txt). Fix (applied): section 5 lists `LintParts` field by
field with each constructor as its listing writes it, and the check moves to the validate composition.

**C5. Wording an `Unrunnable` rule needs the query's text; nothing said how the command finds it.** lint answers
`Unrunnable { id: RuleId, reason }`; validate takes `ValidateRequest { observations, text: RyoQlQuery, hosted }`. `rows`
consumes `RunRequest.queries` and its listing does not say how ids are made. The tip numbers them by place from 1
(`let id = (place + 1).to_string();`, sdk entry.rs:33). Fix (applied): the command keeps a clone of its queries, maps
`id` to the place, asks validate; `Refused`/`Uncompilable` become `Rule { id, error }`, `UnknownKind` leaves
`Unrunnable` (as the SDK sheet 5c). Lint's `rows` line must state the numbering (Needs other sheets).

## Should fix
**C6. `--limit`'s default cannot be `RowLimit::DEFAULT`.** clap's `default_value_t` needs a `Display` + value-parsed
type; `RowLimit(pub usize)` has neither, and the tip's field is `u64` (command.rs:24-25). Fix (applied):
`default_value_t = ryo_lint::RowLimit::DEFAULT.0` over a `usize` field.

**C7. "The no-wildcard rule is unchanged" is not true for `LintError`.** The SDK's `LintError` is `#[non_exhaustive]`
(lint/errors.rs:10) and lint keeps the SDK's family; the tip's `RunError` impl already needs `_ => Next::Report`
(remedy.rs:96) because `RunError` is non-exhaustive too. Fix (applied): api.txt line says one wildcard arm; owner
decision 6 added (recommend: keep `#[non_exhaustive]` and the one arm).

**C8. One language list, three consumers.** `LanguagePort` is implemented for `Languages` only (language api.txt:91);
`query run` hands one to lint, project and validate. Fix (applied to decision 4): build `connections()` once per
consumer (three per process) until the language listing adds `impl LanguagePort for Arc<L>`.

## Compile-level, settled meanwhile by lint's own adversarial review (landed while this one ran)
- `LintUseCaseImpl` had two parameters (`Co`, `S`) `LintParts` did not carry, so `new` could not infer them (E0282);
  lint now has nine, `Co`/`S` named on the impl only (lint api.txt:40, :42).
- `S: TablePort + Send` against the not-`Send` `Store` (store S4): lint dropped `Send` (lint api.txt:42).
- `St: Fn() -> S` became `Fn(WorkerCount) -> S`; `Cf` became `Fn(Option<&RootPath>, Vec<CorpusFile>) -> Co`. The cli
  sheet's closures were restated to both.

## Performance trace (live perf-gains rows touching this crate)
- Row 37 (allocator, per-worker pools): survives. `#[global_allocator]` stays in `main.rs` and the replay `main.rs`;
  stores open per job on the job's thread (C3 fixed). Nothing is built or read per cell through this crate.
- Row 52 (edge picks the cache mode, teardown): survives with C1. `discard()` writes nothing, so a later
  `mem::forget` of the composed use case after printing lands in `composition.rs` alone; not proposed (not measured).
- Row 54 (via the stores the cli composes): survives with C3 and lint's `St` change.
- Rows 17, 50, 51 (lint batching, corpus): `query run` is one request over one walked corpus; the per-request corpus
  closure is called once. No loss.
- Spike lesson (per-cell cost): the cli reads at most `--limit` decoded rows (default 20) of `Slot`/`Cell` to print;
  `total` is counted inside lint without decoding. Per process, not per file. No loss against the tip, which also
  collected the shown rows before printing (main streamed them; no measured gain rests on streaming).
- Crossings per `query run`: one composition, one `rows` call, at most one validate call, one print; `dyn` only in
  ryoql's two ports (per parse) and the printer's `Box<dyn Write>`.

## Needs other sheets (not edited here)
- inbound/lint api.txt:30 (`rows`): state as a promise, not only in the tip's history, that the rules are numbered by
  query place from 1 ("1", "2", ..), the id an `Unrunnable` carries, so an edge can find the refused text (the SDK
  sheet relies on it as well).
- outbound/language: `impl<L: LanguagePort + ?Sized> LanguagePort for Arc<L>` (as scheduler api.txt:21), so one list
  serves lint, project, validate and describe in one composition.
- edges/sdk sheet.md:173, :188, :280: still `Stores::new(count)` and `move || stores.worker()` (store review S3).

## Not checked
No code was compiled; C2's "two pools" assumes `rayon(WorkerCount)` builds its own pool as main's factory did (not
re-read). The 45 frozen answers against lint's `rows` table: lint's question, not run. FACT 29 Nov: it does: main's `rayon(workers)` returns `SchedulerRayonAdapter::owning(workers)`, a pool of its own (`f4ae3bd802:crates/ryo/crates/core/src/outbound/scheduler/factory.rs:11-12`); `rayon_over` is the shared-pool form. [changed: FACT 29 Nov]
