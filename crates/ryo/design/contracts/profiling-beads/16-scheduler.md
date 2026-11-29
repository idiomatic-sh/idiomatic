# ryo-fmx3.1.13.23.4.166.16: outbound/scheduler

SIMPLER and ADAPTERS 29 Nov (owner: "yes you've amde it too comoplex simplify it"; "the "feature flags" should be different adapters passed in"): this locked spec reads with the one-trait design (profiling.md, top): "the kit" is the injected `I: Instruments` adapter, `Kit::all_off()`/`AllOff` is `InstrumentsOff`, a real tool is a `ryo_profile` adapter passed by an edge (no `profile` feature, no `with_<tool>`, no `RunCounters` slot, no `thread_cpu` read in an engine crate). [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]


[superseded: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: the product and gate images compose `AllOff` (every slot Off, RunCounters included); `GateKit` is withdrawn; `ThreadCpuClock` and every real tool live in the published crate `ryo_profile` (outbound/profile, OPT-IN 29 Nov: "they can turn it on if they want sure but the default must not be that"); profiling.md O9, O10 and section 1.7 govern where this page says otherwise; this page is kept as the record]

OWNS: "Runs a set of numbered jobs on a fixed number of worker threads. The edge decides how many workers once; the caller
decides how jobs are cut (by file, by shard); each worker keeps its own state between jobs." (scheduler/summary.md:3-4)

INJECTED TODAY:
- `pub fn ryo_scheduler::inbound::use_cases::spread::use_case::SpreadUseCaseImpl::new(std::sync::Arc<dyn ryo_scheduler::SchedulerPort>, ryo_scheduler::WorkerCount) -> Self` (api.txt:97): the edge's one scheduler and its started worker count.
- `pub fn ryo_scheduler::inbound::use_cases::workers_to_start::use_case::WorkersToStartUseCaseImpl::new(ryo_scheduler::WorkerCount) -> Self` (api.txt:100): the machine's count.
- `pub fn ryo_scheduler::outbound::scheduler::factory::rayon(ryo_scheduler::WorkerCount) -> impl ryo_scheduler::SchedulerPort` (api.txt:102); `rayon_over<P: AsRef<rayon_core::thread_pool::ThreadPool> + Send + Sync + 'static>(P)` (api.txt:103): a pool the edge owns; `sequential()` (api.txt:104).
- Built privately: the rayon pool in `rayon(WorkerCount)` (crates/ryo/crates/core/src/outbound/scheduler/adapters/rayon/adapter.rs:98-108); and, in `spread`, the thread-CPU clock (`cpu_time::ThreadTime`, build 139's `thread_cpu`, crates/ryo/crates/executor/src/bench_support.rs:3-6).

## Parts (one row each; every candidate considered, including the ones that stay private)

| Point or part | Today's code (TIP path:line) | Crossed per | Decision | Point name / trait | Rows counted | Lever ids (levers.md) |
|---|---|---|---|---|---|---|
| `SpreadUseCase::spread` (one set of jobs, answers in job order) | crates/ryo/crates/executor/src/check_session/jobs.rs:5-23; its callers crates/ryo/crates/executor/src/check_session/worker.rs:193, crates/ryo/crates/executor/src/check_session/replay/closed_workers.rs:312, crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:614, :742 | set | point | `scheduler.spread` (`SchedulerPoint::Spread`) | in: jobs; out: answers | L10 |
| spread: the CPU of each job off the calling thread (`child_cpu`) | crates/ryo/crates/executor/src/check_session/jobs.rs:13-15 (summed :17-21); clock crates/ryo/crates/executor/src/bench_support.rs:3-6 | job | point | `scheduler.job` (`SchedulerPoint::Job`), entered by the adapter on the job's own thread (row below): the kit's `Clock` slot gives each job's thread CPU, so the private clock and `ChildCpu` go (`no-local-timing`) | - | L10 |
| spread: one answer put in its slot in job order | crates/ryo/crates/executor/src/check_session/jobs.rs:18-21 | element | none: per-element | - | - | - |
| `SchedulerPort::run` (one set on the workers) | crates/ryo/crates/core/src/outbound/scheduler/adapters/rayon/adapter.rs:68-94 (port crates/ryo/crates/core/src/outbound/scheduler/interface.rs:21-25) | set | point | `scheduler.run` (`SchedulerPoint::Run`) | in: jobs (`JobCount`), out: workers used | L10, L11 |
| run: one job taken from the queue and run | crates/ryo/crates/core/src/outbound/scheduler/adapters/rayon/adapter.rs:83-89 (`worker(JobNumber(job))` at :88) | job (per file at most) | point | `scheduler.job` (`SchedulerPoint::Job`); every caller's jobs (lint's spreads, project's waves) pass here, so this is the one place | - | L10 |
| run: the atomic fetch of the next job number | crates/ryo/crates/core/src/outbound/scheduler/adapters/rayon/adapter.rs:84 | element | none: per-element | - | - | - |
| `SchedulerPort::on_owner` (lint's thread-local session) | crates/ryo/crates/core/src/outbound/scheduler/adapters/rayon/adapter.rs:50-66 | lint call | point | `scheduler.on_owner` (`SchedulerPoint::OnOwner`) | - | L42 |
| `WorkersToStartUseCase::workers_to_start` | crates/ryo/crates/values/src/domain/runs/service.rs:7 | run | point | `scheduler.workers_to_start` (`SchedulerPoint::WorkersToStart`) | out: workers started | - |
| the pool and its adapter (rayon, rayon over a given pool, sequential) | crates/ryo/crates/core/src/outbound/scheduler/factory.rs:11-21 | run | inject (swappable) | already: the edge picks a factory (`rayon_over` takes the pool itself) and hands `Arc<dyn SchedulerPort>` to `SpreadUseCaseImpl::new` (decision 7) | - | L10, L42 |

## Constructors after

```
pub fn ryo_scheduler::inbound::use_cases::spread::use_case::SpreadUseCaseImpl::new<I: ryo_measure::Instruments>(std::sync::Arc<dyn ryo_scheduler::SchedulerPort>, ryo_scheduler::WorkerCount, I) -> Self  [changed: PROFILING-DI 29 Nov: the kit through `new` (service-takes-instruments); was `new(Arc<dyn SchedulerPort>, WorkerCount)`; the struct becomes `SpreadUseCaseImpl<I>`]
pub fn ryo_scheduler::inbound::use_cases::spread::interface::SpreadUseCase::spread<J: core::marker::Send, T: core::marker::Send>(&self, alloc::vec::Vec<J>, impl core::ops::function::Fn(J) -> T + core::marker::Sync) -> core::result::Result<alloc::vec::Vec<T>, ryo_scheduler::SchedulerError>  [changed: PROFILING-DI 29 Nov: answers the values alone; the off-thread CPU (`Spread.child_cpu`) is the kit's clock at `scheduler.job` (no-local-timing); was `-> Result<Spread<T>, SchedulerError>`; mechanism otherwise d2502dca4's `jobs::run`, unchanged]  [superseded: RECHECK-SHARED 29 Nov: O8: `spread` answers `Spread<T>`; `child_cpu` read through RunCounters (outbound/scheduler api.txt:30)]
pub fn ryo_scheduler::inbound::use_cases::workers_to_start::use_case::WorkersToStartUseCaseImpl::new<I: ryo_measure::Instruments>(ryo_scheduler::WorkerCount, I) -> Self  [changed: PROFILING-DI 29 Nov: was `new(WorkerCount)`]
pub fn ryo_scheduler::outbound::scheduler::factory::rayon<I: ryo_measure::Instruments>(ryo_scheduler::WorkerCount, I) -> impl ryo_scheduler::SchedulerPort  [changed: PROFILING-DI 29 Nov: the adapter holds the kit for `scheduler.run`, `scheduler.job`, `scheduler.on_owner`; was `rayon(WorkerCount)`]
pub fn ryo_scheduler::outbound::scheduler::factory::rayon_over<P: core::convert::AsRef<rayon_core::thread_pool::ThreadPool> + core::marker::Send + core::marker::Sync + 'static, I: ryo_measure::Instruments>(P, I) -> impl ryo_scheduler::SchedulerPort  [changed: PROFILING-DI 29 Nov: as rayon]
pub fn ryo_scheduler::outbound::scheduler::factory::sequential<I: ryo_measure::Instruments>(I) -> impl ryo_scheduler::SchedulerPort  [changed: PROFILING-DI 29 Nov: as rayon]
```

`SchedulerFake` and `CountingSchedulerFake` (fixtures) take no kit: fakes for other crates' tests do no measurable work.

## Traits added

None.

## Composition (the edge)

```rust
// product and every gate image
let instruments: ryo_measure::AllOff = ryo_measure::Kit::all_off();
let workers = ryo_scheduler::inbound::use_cases::workers_to_start::use_case::WorkersToStartUseCaseImpl::new(machine, instruments.clone())
    .workers_to_start(asked);
let scheduler: std::sync::Arc<dyn ryo_scheduler::SchedulerPort> =
    std::sync::Arc::new(ryo_scheduler::outbound::scheduler::factory::rayon(workers, instruments.clone()));
let spread = ryo_scheduler::inbound::use_cases::spread::use_case::SpreadUseCaseImpl::new(
    std::sync::Arc::clone(&scheduler), workers, instruments.clone());

// the *_metered images: the same lines over
let instruments = profile_tools::all_on(); // Kit::all_on()
```

## Points (the crate's point type, api.txt form)

```
pub enum ryo_scheduler::SchedulerPoint  [new: PROFILING-DI 29 Nov: src/outbound/scheduler/types.rs (beside JobCount, JobNumber, WorkerCount)]
pub ryo_scheduler::SchedulerPoint::Spread  [new: scheduler.spread]
pub ryo_scheduler::SchedulerPoint::Run  [new: scheduler.run]
pub ryo_scheduler::SchedulerPoint::Job  [new: scheduler.job]
pub ryo_scheduler::SchedulerPoint::OnOwner  [new: scheduler.on_owner]
pub ryo_scheduler::SchedulerPoint::WorkersToStart  [new: scheduler.workers_to_start]
impl core::clone::Clone for ryo_scheduler::SchedulerPoint  [new]
impl core::marker::Copy for ryo_scheduler::SchedulerPoint  [new]
impl core::fmt::Debug for ryo_scheduler::SchedulerPoint  [new]
impl core::cmp::PartialEq for ryo_scheduler::SchedulerPoint  [new]
impl core::cmp::Eq for ryo_scheduler::SchedulerPoint  [new]
impl ryo_measure::Point for ryo_scheduler::SchedulerPoint  [new: the stable name above; the trait name is domain/measure's]
```

IMPORTS: `measure` (was: no Ryo crate; domain/measure imports nothing, so no loop). Outside: `cpu-time` goes.

## Landing-gate lines

- `scheduler.job` (per job, at most per file): +0.2% instructions or less against build 139 on fastapi and dagster, with AllOff.

## Removed profiling code

- `pub struct ryo_scheduler::Spread<T> { pub values, pub child_cpu }` and `pub struct ryo_scheduler::ChildCpu(pub f64)` with its four impl lines (api.txt:31-36): gone; `spread` answers `Vec<T>`.  [superseded: RECHECK-SHARED 29 Nov: O8: `spread` answers `Spread<T>`; `child_cpu` read through RunCounters (outbound/scheduler api.txt:30)]
- The private thread-CPU clock in `spread` (api.txt:30 tag "a job off the calling thread times itself with `cpu_time::ThreadTime`"; sheet.md:250, :261, :312; brief.md:19 "with the CPU clock (M33; a private thread_cpu ..)"; moves.tsv:42) and the `cpu-time` dependency (summary.md enforcement row: "`spread`'s clock adds `cpu-time`").  [superseded: RECHECK-SHARED 29 Nov: O8: `spread` answers `Spread<T>`; `child_cpu` read through RunCounters (outbound/scheduler api.txt:30)]
- tests.tsv:38 `spread_counts_only_the_cpu_of_jobs_off_the_calling_thread`: becomes `run_enters_one_job_point_per_job_on_its_thread` over a recording kit.
- summary.md:11 "`spread` answers its CPU" and :29-30 (`Spread`, `ChildCpu` "printed as `worker_cpu`").
- profiling.md section 6.2, outbound/scheduler row: METERED `SpreadUseCase`, `WorkersToStartUseCase`, `SchedulerPort`, and M1's "span on `SchedulerPort`'s job set with per-thread registry": under B the points above replace them.

## Done when

- api.txt carries the lines of "Constructors after" and "Points", and no `Spread`, `ChildCpu` or `cpu_time` line.  [superseded: RECHECK-SHARED 29 Nov: O8: `spread` answers `Spread<T>`; `child_cpu` read through RunCounters (outbound/scheduler api.txt:30)]
- `grep -rn -E 'cpu_time|ThreadTime|Instant|tracing::span' crates/ryo/crates/outbound/idiomatic-sh-ryo-scheduler/src` prints nothing; `cpu-time` is absent from its Cargo.toml.
- The contract cases run both adapters over a recording kit: `scheduler.run` once per `run`, `scheduler.job` once per job and on the thread that ran it, `scheduler.on_owner` once per call; over `AllOff` every existing contract row still passes.
- Gate G4: 0 real-tool symbols in `tm`, `vec`, `vec_ts`, `vec_rust`, release `ryo`.
- Tastemaker rules that hold this crate: `service-takes-instruments` (`SpreadUseCaseImpl::new`, `WorkersToStartUseCaseImpl::new` and the three adapters through their factories take `I`, generic), `instruments-composed-at-edge` (no `profile_tools` dependency), `no-local-timing` (the `cpu_time` clock removed). `measure-is-pure` and `every-tool-has-off` hold domain/measure.
- The landing-gate line holds with `PRICE_BY_CRATE=1` on fastapi and dagster.

## Not checked

- UNRESOLVED: build 139's `worker_cpu` (summed `child_cpu`) feeds the `admission` key of `CHECK_SESSION live` (crates/ryo/crates/sdk/src/resources/linter/lint/session/measure.rs:67 at TIP), one of the seven phase keys benchmarks decision 8 keeps in every identity run (`full.py` asserts them). With the clock removed (`no-local-timing`) and the gate images composing `AllOff` (G4: no real tool), the identity images have no source for `admission`. My pick: the identity run reads the phase keys from a `*_metered` image (the kit's clock at `scheduler.job` and the phase points), and the bar images stop printing `admission`; this changes benchmarks decision 8 and is the benchmarks and sdk beads' to apply. The same question holds for execute's `ScanClocks` (M18).  [superseded: RECHECK-SHARED 29 Nov: answered by O8 (profiling.md section 7): `child_cpu` is read through RunCounters and `spread` answers `Spread<T>` again]
- That `service-takes-instruments` reaches `*UseCaseImpl` and adapters (it names `<Concept>Service::new`) is assumed; both take the kit here so neither is an exception.
- `ryo_measure::Point`, `Kit::all_off`, `profile_tools::all_on` are domain/measure's and tools/profile_tools' names.
- Nothing compiled or measured; whether a per-job enter and leave on `AllOff` is free inside the rayon closure was not measured.
