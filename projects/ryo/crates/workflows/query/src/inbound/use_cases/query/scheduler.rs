//! Shared LPT work-stealing scheduler, earliest-error ordering, and 96 MiB in-flight byte budget.

pub(super) mod budget;

pub(super) use self::budget::{InFlightByteBudget, MAX_INFLIGHT_BYTES};
use super::errors::QueryError;
use super::types::{ExecutionWorkers, FileIndex};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

/// Files at or above this byte length are stolen individually so giant files never stall a chunk.
const LARGE_FILE_BYTES: u64 = 32_768;
/// Chunk size stolen by a worker when processing small files.
const SMALL_CHUNK_FILES: usize = 8;
/// Explicit 8 MiB stack size for worker threads, matching Linux's standard main-thread stack.
const WORKER_STACK_BYTES: usize = 8_usize * 1_024_usize * 1_024_usize;

/// Earliest fatal failure recorded by one worker thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum WorkerFailure {
    /// No fatal error observed by this worker.
    None,
    /// Fatal error observed at `file_index`.
    Indexed {
        /// Original batch index of the failing file.
        file_index: FileIndex,
        /// Fatal query error emitted at `file_index`.
        error: QueryError,
    },
    /// Worker failed before or outside an indexed file step (e.g. engine construction panic).
    Unindexed(QueryError),
}

impl WorkerFailure {
    /// Record `error` at `file_index`, retaining whichever failure has the lowest `FileIndex`.
    pub(super) fn record_indexed(&mut self, file_index: FileIndex, error: QueryError) {
        match *self {
            Self::None | Self::Unindexed(_) => {
                *self = Self::Indexed { file_index, error };
            }
            Self::Indexed {
                file_index: existing_idx,
                ..
            } => {
                if file_index < existing_idx {
                    *self = Self::Indexed { file_index, error };
                }
            }
        }
    }

    /// Merge another worker's failure, preferring the lowest `FileIndex` deterministically.
    pub(super) fn merge(&mut self, incoming: Self) {
        match incoming {
            Self::None => {}
            Self::Indexed { file_index, error } => self.record_indexed(file_index, error),
            Self::Unindexed(error) => {
                if matches!(*self, Self::None) {
                    *self = Self::Unindexed(error);
                }
            }
        }
    }
}

/// Static workload contract executed across the shared LPT work-stealing pool and byte budget.
pub(super) trait ScheduledWorkload: Sync + Sized {
    /// Output returned by each worker thread upon completion or panic.
    type Output: Send;

    /// Estimated byte length of `file_index` used for LPT ordering and chunk-size selection.
    fn estimated_bytes(&self, file_index: usize) -> u64;

    /// Initialize thread-local worker state on the stack and drain `claim` via [`WorkerClaim::run_steal_loop`].
    fn run_worker(&self, claim: &WorkerClaim<'_, Self>) -> Self::Output;

    /// Construct a failure output when a worker thread panics before returning.
    fn panicked_worker() -> Self::Output;
}

/// Shared pool handle lent to each worker thread to drive the canonical LPT work-stealing loop.
pub(super) struct WorkerClaim<'a, W> {
    /// Static workload providing byte estimates for chunk sizing.
    workload: &'a W,
    /// LPT-ordered file indices stolen dynamically across workers.
    order: &'a [usize],
    /// Next cursor offset into `order`.
    cursor: &'a AtomicUsize,
    /// Lowest file index known to have failed fatally across all workers.
    earliest_err: &'a AtomicUsize,
    /// Shared 96 MiB in-flight byte budget bounding concurrent worker memory.
    budget: &'a InFlightByteBudget,
}

impl<W: ScheduledWorkload> WorkerClaim<'_, W> {
    /// Drive the canonical LPT work-stealing loop, calling `step_file` for every eligible index
    /// and returning the earliest fatal [`WorkerFailure`] seen by this worker.
    pub(super) fn run_steal_loop<F>(&self, mut step_file: F) -> WorkerFailure
    where
        F: FnMut(FileIndex, &InFlightByteBudget) -> Result<(), QueryError>,
    {
        let mut failure = WorkerFailure::None;
        let total = self.order.len();
        loop {
            let start = self.cursor.load(Ordering::Relaxed);
            let Some(&first_idx) = self.order.get(start) else {
                break;
            };
            let first_len = self.workload.estimated_bytes(first_idx);
            let step = if first_len >= LARGE_FILE_BYTES {
                1_usize
            } else {
                SMALL_CHUNK_FILES
            };
            let lo = self.cursor.fetch_add(step, Ordering::Relaxed);
            if lo >= total {
                break;
            }
            let hi = lo.saturating_add(step).min(total);
            if let Some(slice) = self.order.get(lo..hi) {
                for &file_index in slice {
                    if file_index >= self.earliest_err.load(Ordering::Relaxed) {
                        continue;
                    }
                    if let Err(err) = step_file(FileIndex(file_index), self.budget) {
                        if self.earliest_err.fetch_min(file_index, Ordering::Relaxed) > file_index {
                            // Updated shared earliest failure watermark.
                        }
                        failure.record_indexed(FileIndex(file_index), err);
                    }
                }
            }
        }
        failure
    }
}

/// Resolve effective worker count bounded to `[1, file_count]` for non-empty batches.
fn resolve_worker_count(workers: ExecutionWorkers, file_count: usize) -> usize {
    match workers {
        ExecutionWorkers::Single => 1_usize,
        ExecutionWorkers::Parallel(count) => count.get().min(file_count).max(1_usize),
    }
}

/// Sort `(estimated_bytes, file_index)` pairs descending by bytes, breaking ties ascending by index.
///
/// Kept non-generic so `core::slice::sort` is instantiated once instead of once per workload type.
fn sort_schedule_keyed(keyed: &mut [(u64, usize)]) {
    keyed.sort_unstable_by(|lhs, rhs| rhs.0.cmp(&lhs.0).then_with(|| lhs.1.cmp(&rhs.1)));
}

/// Build the LPT-ordered file index schedule (identity order for single-worker runs).
fn build_schedule_order<W>(workload: &W, file_count: usize, worker_count: usize) -> Vec<usize>
where
    W: ScheduledWorkload,
{
    if worker_count <= 1_usize {
        return (0_usize..file_count).collect();
    }
    let mut keyed: Vec<(u64, usize)> = (0_usize..file_count)
        .map(|idx| (workload.estimated_bytes(idx), idx))
        .collect();
    sort_schedule_keyed(&mut keyed);
    keyed.into_iter().map(|(_, idx)| idx).collect()
}

/// Execute `workload` across `workers` with LPT work stealing and the canonical 96 MiB byte budget.
pub(super) fn run_scheduled_pool<W>(
    workload: &W,
    file_count: usize,
    workers: ExecutionWorkers,
) -> Vec<W::Output>
where
    W: ScheduledWorkload,
{
    let worker_count = resolve_worker_count(workers, file_count);
    let order = build_schedule_order(workload, file_count, worker_count);
    let cursor = AtomicUsize::new(0_usize);
    let earliest_err = AtomicUsize::new(usize::MAX);
    let budget = InFlightByteBudget::new(MAX_INFLIGHT_BYTES);
    let claim = WorkerClaim {
        workload,
        order: &order,
        cursor: &cursor,
        earliest_err: &earliest_err,
        budget: &budget,
    };
    if worker_count == 1_usize {
        return vec![workload.run_worker(&claim)];
    }
    let claim_ref = &claim;
    thread::scope(|scope| {
        let mut handles = Vec::with_capacity(worker_count);
        for _ in 0_usize..worker_count {
            let spawned = thread::Builder::new()
                .stack_size(WORKER_STACK_BYTES)
                .spawn_scoped(scope, move || workload.run_worker(claim_ref));
            handles.push(spawned);
        }
        handles
            .into_iter()
            .map(|spawned| match spawned {
                Ok(handle) => match handle.join() {
                    Ok(output) => output,
                    Err(_) => W::panicked_worker(),
                },
                Err(_) => W::panicked_worker(),
            })
            .collect()
    })
}
