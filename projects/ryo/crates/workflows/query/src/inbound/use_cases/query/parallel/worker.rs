//! Worker-local execution state, cache replay/recording, and LPT work-stealing pool.

use super::super::cache::{self, CacheKey, CacheLookup, CacheTable, CachedOutcome};
use super::super::errors::QueryError;
use super::super::sealed::SealedQuery;
use super::super::types::{
    BatchExecutionStats, BatchPath, DiagnosticStage, FileIndex, ProfileRecorder,
};
use super::budget::{InFlightByteBudget, MAX_INFLIGHT_BYTES};
use super::staging::{
    StagedDiagnostic, StagedFindings, StagedHits, StagedRejected, StagedSpans, WorkItem,
};
use instrumentation::Instruments;
use ryo_engine::execute::interface::ExecuteServicePort;
use ryo_engine::execute::types::FileInput;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;
use ryo_language::{ByteSpan, Flag, NameText, SyntaxAcceptance};
use ryo_operators::compare::schema::ExtractedRow;
use ryo_operators::direct_match::schema::{DirectHit, ExtractPlan, FileExecutionOutcome};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

/// Files at or above this byte length are stolen individually so giant files never stall a chunk.
const LARGE_FILE_BYTES: usize = 32_768;
/// Chunk size stolen by a worker when processing small files.
const SMALL_CHUNK_FILES: usize = 8;
/// High-water capacity cap for reusable unused extraction scratch buffer.
const UNUSED_ROWS_RETAIN_CAP: usize = 64;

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
    fn record_indexed(&mut self, file_index: FileIndex, error: QueryError) {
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

/// Local output accumulated by one worker thread before deterministic join.
pub(super) struct WorkerOutput<R: ProfileRecorder> {
    /// Emitted findings tagged with their original `FileIndex`.
    pub(super) findings: Vec<StagedFindings>,
    /// Files rejected by the language parser tagged with their original `FileIndex`.
    pub(super) rejected_files: Vec<StagedRejected>,
    /// Diagnostics collected per file and stage.
    pub(super) diagnostics: Vec<StagedDiagnostic>,
    /// Newly computed cache entries to persist on flush.
    pub(super) cache_updates: Vec<(CacheKey, CachedOutcome)>,
    /// Per-worker execution, cache-replay, and rejection counters.
    pub(super) stats: BatchExecutionStats,
    /// Worker-local execution profile state selected statically by `R`.
    pub(super) profile: R::State,
    /// Earliest fatal error encountered by this worker, if any.
    pub(super) failure: WorkerFailure,
}

impl<R: ProfileRecorder> WorkerOutput<R> {
    /// Construct an empty worker output recording an unindexed worker panic.
    fn panicked() -> Self {
        Self {
            findings: Vec::new(),
            rejected_files: Vec::new(),
            diagnostics: Vec::new(),
            cache_updates: Vec::new(),
            stats: BatchExecutionStats::zero(),
            profile: R::panicked_state(),
            failure: WorkerFailure::Unindexed(QueryError::WorkerPanicked),
        }
    }
}

/// Whether warm cache lookup missed with a computed key or is disabled.
enum CacheKeyState {
    /// Cache disabled for this run.
    Disabled,
    /// Cache missed; retain key for insertion after execution.
    Miss(CacheKey),
}

/// Mutable per-worker state threaded through each file step.
struct WorkerAccum<E, R: ProfileRecorder> {
    /// Thread-local execution engine instantiated internally from the sealed executable.
    engine: E,
    /// Worker-local profile accumulator selected statically by `R`.
    profile: R::State,
    /// Reusable empty extraction scratch vector.
    unused_rows: Vec<ExtractedRow>,
    /// Emitted file findings.
    findings: Vec<StagedFindings>,
    /// Rejected files recorded by this worker.
    rejected_files: Vec<StagedRejected>,
    /// Diagnostics recorded by this worker.
    diagnostics: Vec<StagedDiagnostic>,
    /// Newly computed cache entries.
    cache_updates: Vec<(CacheKey, CachedOutcome)>,
    /// Worker-local execution counters.
    stats: BatchExecutionStats,
    /// Earliest fatal error seen by this worker.
    failure: WorkerFailure,
}

impl<E, R> WorkerAccum<E, R>
where
    E: ExecuteServicePort,
    R: ProfileRecorder,
{
    /// Replay a cached file outcome sharing `Arc` slices zero-copy until flush.
    fn replay_cached(&mut self, file_index: usize, path: &BatchPath, outcome: &CachedOutcome) {
        self.stats.files_from_cache = self.stats.files_from_cache.saturating_add(1_usize);
        let replayed_hits = match outcome {
            CachedOutcome::Rejected { hits, .. } | CachedOutcome::Accepted { hits, .. } => {
                hits.as_ref()
            }
        };
        R::record_cache_replay(&mut self.profile, replayed_hits);
        match outcome {
            CachedOutcome::Rejected { hits, diagnostics } => {
                self.stats.files_rejected = self.stats.files_rejected.saturating_add(1_usize);
                if !hits.is_empty() {
                    self.findings.push(StagedFindings {
                        file_index: FileIndex(file_index),
                        hits: StagedHits::Shared(Arc::clone(hits)),
                    });
                }
                if !diagnostics.is_empty() {
                    self.diagnostics.push(StagedDiagnostic {
                        file_index: FileIndex(file_index),
                        path: path.clone(),
                        stage: DiagnosticStage::StageOne,
                        spans: StagedSpans::Shared(Arc::clone(diagnostics)),
                    });
                }
                self.rejected_files.push(StagedRejected {
                    file_index: FileIndex(file_index),
                    path: path.clone(),
                    diagnostics: StagedSpans::Shared(Arc::clone(diagnostics)),
                });
            }
            CachedOutcome::Accepted { hits, diagnostics } => {
                if !hits.is_empty() {
                    self.findings.push(StagedFindings {
                        file_index: FileIndex(file_index),
                        hits: StagedHits::Shared(Arc::clone(hits)),
                    });
                }
                if !diagnostics.is_empty() {
                    self.diagnostics.push(StagedDiagnostic {
                        file_index: FileIndex(file_index),
                        path: path.clone(),
                        stage: DiagnosticStage::StageOne,
                        spans: StagedSpans::Shared(Arc::clone(diagnostics)),
                    });
                }
            }
        }
    }

    /// Record a live outcome with caching disabled, moving vectors zero-copy.
    fn record_live_uncached(
        &mut self,
        file_index: usize,
        path: &BatchPath,
        outcome: FileExecutionOutcome,
    ) -> Result<(), QueryError> {
        let FileExecutionOutcome {
            hits,
            acceptance,
            diagnostics,
        } = outcome;
        if !hits.is_empty() {
            self.findings.push(StagedFindings {
                file_index: FileIndex(file_index),
                hits: StagedHits::Owned(hits),
            });
        }
        match acceptance {
            SyntaxAcceptance::Accepted => {
                if !diagnostics.is_empty() {
                    self.diagnostics.push(StagedDiagnostic {
                        file_index: FileIndex(file_index),
                        path: path.clone(),
                        stage: DiagnosticStage::StageOne,
                        spans: StagedSpans::Owned(diagnostics),
                    });
                }
                Ok(())
            }
            SyntaxAcceptance::Rejected => {
                self.stats.files_rejected = self.stats.files_rejected.saturating_add(1_usize);
                let shared_diags: Arc<[ByteSpan]> = Arc::from(diagnostics);
                if !shared_diags.is_empty() {
                    self.diagnostics.push(StagedDiagnostic {
                        file_index: FileIndex(file_index),
                        path: path.clone(),
                        stage: DiagnosticStage::StageOne,
                        spans: StagedSpans::Shared(Arc::clone(&shared_diags)),
                    });
                }
                self.rejected_files.push(StagedRejected {
                    file_index: FileIndex(file_index),
                    path: path.clone(),
                    diagnostics: StagedSpans::Shared(shared_diags),
                });
                Ok(())
            }
            SyntaxAcceptance::Undetermined => Err(QueryError::Walk(WalkError::Library)),
        }
    }

    /// Record a live outcome on a cache miss, sharing a single `Arc<[DirectHit]>` / `Arc<[ByteSpan]>`
    /// allocation between worker results and pending cache updates.
    fn record_live_cached(
        &mut self,
        file_index: usize,
        path: &BatchPath,
        key: CacheKey,
        outcome: FileExecutionOutcome,
    ) -> Result<(), QueryError> {
        let FileExecutionOutcome {
            hits,
            acceptance,
            diagnostics,
        } = outcome;
        let cached_hits: Arc<[DirectHit]> = Arc::from(hits);
        if !cached_hits.is_empty() {
            self.findings.push(StagedFindings {
                file_index: FileIndex(file_index),
                hits: StagedHits::Shared(Arc::clone(&cached_hits)),
            });
        }
        let cached_diagnostics: Arc<[ByteSpan]> = Arc::from(diagnostics);
        match acceptance {
            SyntaxAcceptance::Accepted => {
                if !cached_diagnostics.is_empty() {
                    self.diagnostics.push(StagedDiagnostic {
                        file_index: FileIndex(file_index),
                        path: path.clone(),
                        stage: DiagnosticStage::StageOne,
                        spans: StagedSpans::Shared(Arc::clone(&cached_diagnostics)),
                    });
                }
                self.cache_updates.push((
                    key,
                    CachedOutcome::Accepted {
                        hits: cached_hits,
                        diagnostics: cached_diagnostics,
                    },
                ));
                Ok(())
            }
            SyntaxAcceptance::Rejected => {
                self.stats.files_rejected = self.stats.files_rejected.saturating_add(1_usize);
                if !cached_diagnostics.is_empty() {
                    self.diagnostics.push(StagedDiagnostic {
                        file_index: FileIndex(file_index),
                        path: path.clone(),
                        stage: DiagnosticStage::StageOne,
                        spans: StagedSpans::Shared(Arc::clone(&cached_diagnostics)),
                    });
                }
                self.rejected_files.push(StagedRejected {
                    file_index: FileIndex(file_index),
                    path: path.clone(),
                    diagnostics: StagedSpans::Shared(Arc::clone(&cached_diagnostics)),
                });
                self.cache_updates.push((
                    key,
                    CachedOutcome::Rejected {
                        hits: cached_hits,
                        diagnostics: cached_diagnostics,
                    },
                ));
                Ok(())
            }
            SyntaxAcceptance::Undetermined => Err(QueryError::Walk(WalkError::Library)),
        }
    }

    /// Evaluate one file index, releasing source bytes immediately after parsing and retaining the
    /// byte-budget permit until outcome recording finishes.
    fn run_one(
        &mut self,
        file_index: usize,
        item: &WorkItem,
        cache_table: &CacheTable,
        budget: &InFlightByteBudget,
    ) -> Result<(), QueryError> {
        let source_bytes = item.take_source();
        let key_state = if cache_table.is_active() == Flag::Raised {
            let key = cache::file_key(&item.path.0, &source_bytes)?;
            if let CacheLookup::Hit(outcome) = cache_table.get(&key) {
                drop(source_bytes);
                self.replay_cached(file_index, &item.path, outcome);
                return Ok(());
            }
            CacheKeyState::Miss(key)
        } else {
            CacheKeyState::Disabled
        };

        let permit = budget.acquire(item.len);
        let input = FileInput {
            path: NameText::from(item.path.0.as_str()),
            source: ByteSlice::from(source_bytes.as_slice()),
        };
        self.unused_rows.clear();
        if self.unused_rows.capacity() > UNUSED_ROWS_RETAIN_CAP {
            self.unused_rows.shrink_to(UNUSED_ROWS_RETAIN_CAP);
        }
        let eval_step = catch_unwind(AssertUnwindSafe(|| {
            let sink = R::sink(&mut self.profile);
            self.engine
                .execute_and_extract(ExtractPlan::None, input, sink, &mut self.unused_rows)
        }));
        drop(source_bytes);
        let Ok(eval_result) = eval_step else {
            drop(permit);
            return Err(QueryError::WorkerPanicked);
        };
        self.stats.files_executed = self.stats.files_executed.saturating_add(1_usize);
        let outcome_result = match eval_result {
            Ok(outcome) => {
                if outcome.acceptance == SyntaxAcceptance::Undetermined {
                    Err(QueryError::Walk(WalkError::Library))
                } else {
                    match key_state {
                        CacheKeyState::Disabled => {
                            self.record_live_uncached(file_index, &item.path, outcome)
                        }
                        CacheKeyState::Miss(key) => {
                            self.record_live_cached(file_index, &item.path, key, outcome)
                        }
                    }
                }
            }
            Err(WalkError::Rejected) => {
                self.stats.files_rejected = self.stats.files_rejected.saturating_add(1_usize);
                self.rejected_files.push(StagedRejected {
                    file_index: FileIndex(file_index),
                    path: item.path.clone(),
                    diagnostics: StagedSpans::Owned(Vec::new()),
                });
                if let CacheKeyState::Miss(key) = key_state {
                    self.cache_updates.push((
                        key,
                        CachedOutcome::Rejected {
                            hits: Arc::from([]),
                            diagnostics: Arc::from([]),
                        },
                    ));
                }
                Ok(())
            }
            Err(err) => Err(QueryError::Walk(err)),
        };
        drop(permit);
        outcome_result
    }
}

/// Cohesive LPT work-stealing pool bound to a `SealedQuery`, work queue, warm cache, and byte budget.
pub(super) struct WorkerPool<'a, P, I> {
    /// Sealed executable binding compiled `DirectProgram` and native provider `P`.
    sealed: &'a SealedQuery<P>,
    /// Instrumentation recorder cloned into each worker engine.
    instruments: &'a I,
    /// Work slots owning releasable per-file source bytes.
    items: &'a [WorkItem],
    /// LPT-ordered file indices stolen dynamically across workers.
    order: &'a [usize],
    /// Read-only warm cache snapshot shared across workers.
    cache_table: &'a CacheTable,
    /// Shared in-flight byte budget capping concurrent parser memory.
    budget: InFlightByteBudget,
}

impl<'a, P, I> WorkerPool<'a, P, I>
where
    P: SyntaxTreeProviderServicePort + PolicyServicePort + Send + Sync,
    I: Instruments,
{
    /// Construct a work-stealing pool with the canonical in-flight byte budget.
    pub(super) fn new(
        sealed: &'a SealedQuery<P>,
        instruments: &'a I,
        items: &'a [WorkItem],
        order: &'a [usize],
        cache_table: &'a CacheTable,
    ) -> Self {
        Self {
            sealed,
            instruments,
            items,
            order,
            cache_table,
            budget: InFlightByteBudget::new(MAX_INFLIGHT_BYTES),
        }
    }

    /// Process one stolen slice of file indices while tracking the earliest failure index.
    fn run_chunk<E, R>(
        &self,
        accum: &mut WorkerAccum<E, R>,
        slice: &[usize],
        earliest_err: &AtomicUsize,
    ) where
        E: ExecuteServicePort,
        R: ProfileRecorder,
    {
        for &file_index in slice {
            if file_index >= earliest_err.load(Ordering::Relaxed) {
                continue;
            }
            if let Some(item) = self.items.get(file_index)
                && let Err(err) = accum.run_one(file_index, item, self.cache_table, &self.budget)
            {
                if earliest_err.fetch_min(file_index, Ordering::Relaxed) > file_index {
                    // Updated shared earliest failure watermark.
                }
                accum.failure.record_indexed(FileIndex(file_index), err);
            }
        }
    }

    /// Execute one worker's steal loop over LPT-ordered `self.order`, tracking earliest failure index.
    fn worker_loop<R>(&self, cursor: &AtomicUsize, earliest_err: &AtomicUsize) -> WorkerOutput<R>
    where
        R: ProfileRecorder,
    {
        let Ok(engine) = catch_unwind(AssertUnwindSafe(|| {
            self.sealed.build_worker_engine(self.instruments.clone())
        })) else {
            return WorkerOutput::panicked();
        };
        let Ok(profile) = R::new_worker_state(&engine) else {
            return WorkerOutput::panicked();
        };
        let mut accum = WorkerAccum::<_, R> {
            engine,
            profile,
            unused_rows: Vec::new(),
            findings: Vec::new(),
            rejected_files: Vec::new(),
            diagnostics: Vec::new(),
            cache_updates: Vec::new(),
            stats: BatchExecutionStats::zero(),
            failure: WorkerFailure::None,
        };
        let total = self.order.len();
        loop {
            let start = cursor.load(Ordering::Relaxed);
            let Some(&first_idx) = self.order.get(start) else {
                break;
            };
            let first_len = self.items.get(first_idx).map_or(0_usize, |item| item.len);
            let step = if first_len >= LARGE_FILE_BYTES {
                1_usize
            } else {
                SMALL_CHUNK_FILES
            };
            let lo = cursor.fetch_add(step, Ordering::Relaxed);
            if lo >= total {
                break;
            }
            let hi = (lo.saturating_add(step)).min(total);
            if let Some(slice) = self.order.get(lo..hi) {
                self.run_chunk(&mut accum, slice, earliest_err);
            }
        }
        WorkerOutput {
            findings: accum.findings,
            rejected_files: accum.rejected_files,
            diagnostics: accum.diagnostics,
            cache_updates: accum.cache_updates,
            stats: accum.stats,
            profile: accum.profile,
            failure: accum.failure,
        }
    }

    /// Spawn or run `worker_count` workers and join every handle unconditionally before returning.
    pub(super) fn run<R>(&self, worker_count: usize) -> Vec<WorkerOutput<R>>
    where
        R: ProfileRecorder,
    {
        let cursor = AtomicUsize::new(0_usize);
        let earliest_err = AtomicUsize::new(usize::MAX);
        if worker_count == 1_usize {
            return vec![self.worker_loop::<R>(&cursor, &earliest_err)];
        }
        let cursor_ref = &cursor;
        let earliest_ref = &earliest_err;
        thread::scope(|scope| {
            let mut handles = Vec::with_capacity(worker_count);
            handles.extend(
                core::iter::repeat_with(|| {
                    scope.spawn(move || self.worker_loop::<R>(cursor_ref, earliest_ref))
                })
                .take(worker_count),
            );
            handles
                .into_iter()
                .map(|handle| match handle.join() {
                    Ok(output) => output,
                    Err(_) => WorkerOutput::panicked(),
                })
                .collect()
        })
    }
}
