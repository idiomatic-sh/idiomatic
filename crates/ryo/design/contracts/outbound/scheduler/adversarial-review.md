# Adversarial review: outbound/scheduler (bead ryo-fmx3.1.13.23.4.66, 28 Nov 2026)
Reviewer: fresh; wrote nothing here. Read COMMON.md, the sheet and api.txt in full, review.md, perf-gains.tsv,
domain/table/spike.md, and the sheets that name this crate (store, project, lint, sdk, cli, execute, benchmarks).
Code read at MAIN f4ae3bd802, TIP 2a207464c and the parked d2502dca4, by `git show` only.
Verdict: the port itself (main's `run`) is viable and cheap; nothing in it is read or built per row or cell (the
spike's lesson does not bite here). Three blocking gaps are in what the sheet promises around it.

## Blocking
**A1. The SDK cannot name the scheduler it holds** (api.txt:36-38 against edges/sdk/sheet.md:184-187, sdk api.txt:24).
The factories return `impl SchedulerPort`. The SDK's non-generic `Linter` holds `LintUseCaseImpl<.., Sd, ..>` and its
`WorkerPool` "one concrete scheduler, `rayon_over(..)`": an opaque return type cannot be a struct field's type on
stable Rust (that needs `type_alias_impl_trait`). Main and the tip avoid it with `Arc<dyn SchedulerPort>`
(`capacity/types.rs:11`, `lint/types.rs:135`), but no `impl SchedulerPort for Arc<P>` exists on either side (grep
`impl.*SchedulerPort for`: adapters and fakes only), so `Sd = Arc<dyn SchedulerPort>` does not satisfy lint's
`Sd: SchedulerPort` either. A builder must invent one or the other.
Fix (applied): api.txt gains `impl<P: SchedulerPort + ?Sized> SchedulerPort for Arc<P>` [new]; the SDK keeps
main's `WorkerPool(Arc<dyn SchedulerPort>, WorkerCount)` and binds `Sd = Arc<dyn SchedulerPort>`. Cost: one vtable
call per `run` (per set), on top of the per-job `dyn` the port already has. Supertraits hold (`Arc<P>` is Send +
Sync + Debug when P is). Alternative (a named `pub struct RayonScheduler`) recorded as sheet decision 7.

**A2. "Per-worker state lives in the closure" is false for thread-bound state** (sheet.md:35-36, :199-202, :254).
The rayon adapter (`adapters/rayon/adapter.rs:61-74` @f4ae3bd802) runs each worker as one `scope.spawn` loop, so a
worker's calls are on one thread within one `run` (true, as the sheet says). But the boxed closures live in the
caller's slice and are dropped by the caller, on the caller's thread, after `run` returns. A store share or table a
worker keeps between jobs is therefore dropped on the wrong thread: the tip's `PoolBudget` restores `POOL_LIMIT`
in `Drop` (`finish.rs:182` @2a207464c) and `Drop for Table` returns columns to the dropping thread's pool (store
sheet.md:166): both would land on the caller's thread (rows 37, 54 broken silently). The tip is safe only because it
makes and drops the budget inside one job (`worker.rs:193-195`). Also: the property holds within one `run`, not across
runs (worker k of the scan run and worker k of the cross-file run may be different threads), and while a job waits on
nested work on the same pool, rayon may run another worker's whole loop on that thread, so one thread can hold two
workers' thread-local state at once.
Fix (applied): `run`'s doc and section 5 state all three facts; thread-bound state is made and dropped inside one
job (the tip's shape: one job per worker share). Other sheets: see below (store, lint, project).

**A3. Row 54's divisor changes under the drafts** (sheet.md:254; store api.txt:24; sdk sheet.md:187).
The tip divides the pool by the set's active shard count, `shards.len()` = `count.min(jobs.len())`
(`worker.rs:127`, `:194`), set inside each job. The store and SDK drafts divide once by the edge's pool count
(`Stores::new(WorkerCount)` in `Linter::new`). A call with fewer files than workers (the Tastemaker check's small
rounds, row 17) gets 1/10 of the pool per worker instead of 1/k: more pool misses, i.e. the allocations row 37 removed.
Unmeasured either way, but it is not what was measured. Fix (applied here): section 7 says what the tip divides by and
`spread`'s doc fixes the active count (`min(workers, jobs)`, at least 1) so a caller can pass exactly that.
The store/SDK change is listed below.

## Not blocking
**N1. A dropped proof.** `workers_to_start` moves here but its 3 case rows (`values/src/domain/runs/service_test.rs`:
`none_asked_starts_the_machines`, `fewer_than_the_machine_starts_what_was_asked`,
`more_than_the_machine_starts_the_machines`) were not in section 6. Fix (applied): carried.
**N2. `spread` over `u32::MAX` jobs.** `run` takes `JobCount(u32)`; `spread` takes a `Vec`. d2502dca4 `expect`s
(`jobs.rs:34`); `SchedulerError` has no variant for it. Fix (applied): `spread` documents the panic (jobs are files or
shards; unreachable in practice) rather than a new error variant.
**N3. Borrowed jobs.** The tip passes `&shards` and `0..count` ranges; `spread(Vec<J>)` makes callers collect a
`Vec<&Shard>` or `Vec<usize>`: one allocation per set, nothing per job. Accepted; noted in section 5.
**N4. `worker_cpu` split shifts.** On the tip the session ran on pool thread 0 (by `on_owner`) and took jobs, so its
share of job CPU was session CPU. Without `on_owner`, a caller outside the pool takes no jobs (rayon's `scope` from a
foreign thread blocks it), so all job CPU becomes `worker_cpu`. Total CPU is unchanged; the printed split in the bench
images is not. Fix (applied): section 8 and 11 say so; the lint done-when should compare totals, not the split.
**N5. Clock in four callers.** Moving the CPU clock out of `spread` puts the same owner-thread check in four
`work` closures. Accepted as the sheet argues (timing is the profile's); recorded, not changed.
**N6. A third scheduling contract unnamed.** Tastemaker has its own `SchedulerPort::run(&self, job: &mut (dyn FnMut()
+ Send))` (`tastemaker/crates/core/src/outbound/scheduler/interface.rs:10`). Another product; added to decision 5 and
api.txt's "not this sheet's" so nothing is lost.
**N7. Nested `run` from a foreign pool.** The SDK's `rayon_over` shares the caller's pool, so the nested-run rows cover
the common case; a `run` on the scheduler's own pool from inside another rayon pool's job blocks that thread
(rayon's cross-registry wait). Not tested anywhere; noted in section 11.

## Performance trace (live rows)
| Row | Hot path through the draft | Survives? |
|---|---|---|
| 54 | budget set per worker inside the job; edge count vs active count | only if A2 and A3 are honoured by store/lint |
| 37 (related) | tables released on the thread that made them | only if thread-bound state is made and dropped inside one job (A2) |
| 17 | one `lint(Vec)` call, one `spread`/`run` per set | yes: one port call per set, one indirect call + one atomic + two short mutex locks per job (per shard), no per-file or per-row crossing |
| 13 (parked) | frozen shared state read by every worker | yes: closures borrow (`+ '_`), `work: Fn + Sync`, nothing forced `'static` or owned |
Crossings: `run` once per set; `dyn FnMut` once per job; with A1 one more vtable hop per set. No copies of job data
(moved out of one slot each); answers moved into one ordered `Vec`. Nothing per cell.

## Needs other sheets (not edited)
- **outbound/store**: `Store` (from `Stores::worker()`) must be made and dropped inside one scheduler job, never kept
  in a worker closure across jobs (A2); its share must be divided by the set's active count, not the edge's pool count
  (A3): `Stores::worker(active: WorkerCount)` or one `Stores` per set, matching the tip's `for_workers(shards.len())`.
- **inbound/lint** (section 6 step 6): say "one job per worker share; the store is opened and dropped inside that job"
  and pass the active shard count to the store (A2, A3).
- **application/project** (`run(.., &mut [S], ..)`, sheet.md:310): stores lent from the scan run were made on that
  run's threads; the cross-file run's workers may be other threads. Make each cross-file worker open its own store
  inside its job instead of being lent `&mut [S]` (A2).
- **edges/sdk** (sheet.md:184-187, api.txt:24, :33): keep `WorkerPool(Arc<dyn SchedulerPort>, WorkerCount)` and
  `Sd = Arc<dyn SchedulerPort>` using the new blanket impl (A1). The same naming problem applies to every factory that
  returns `impl Trait` and that `Linter` must hold (corpus, cache, store, the use cases): the SDK sheet must say how
  each is named.
