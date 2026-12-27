//! Multi-worker LPT work-stealing + packed warm-cache batch execution bound to a `SealedQuery`.

mod budget;
mod staging;

pub(super) use self::budget::{InFlightByteBudget, MAX_INFLIGHT_BYTES};
use self::staging::{
    StagedDiagnostic, StagedFindings, StagedHits, StagedRejected, StagedSpans, WorkItem,
};
use super::cache::{self, CacheKey, CacheLookup, CacheTable, CachedOutcome};
use super::errors::QueryError;
use super::interface::QueryUseCase;
use super::sealed::SealedQuery;
use super::types::{
    ActiveProfileRecorder, BatchCache, BatchExecutionStats, BatchPath, DiagnosticStage,
    ExecutionWorkers, FileDiagnostic, FileFindings, FileIndex, ProfileRecorder, ProfileRecording,
    QueryPoint, QueryReport, QueryRequest, QuietProfileRecorder, RejectedFile, SourceFile,
};
use instrumentation::{CountAmount, CountName, Instruments, MeasurementCount, PointName};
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

/// Earliest fatal failure recorded by one worker thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WorkerFailure {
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
    fn merge(&mut self, incoming: Self) {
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
struct WorkerOutput<R: ProfileRecorder> {
    /// Emitted findings tagged with their original `FileIndex`.
    findings: Vec<StagedFindings>,
    /// Files rejected by the language parser tagged with their original `FileIndex`.
    rejected_files: Vec<StagedRejected>,
    /// Diagnostics collected per file and stage.
    diagnostics: Vec<StagedDiagnostic>,
    /// Newly computed cache entries to persist on flush.
    cache_updates: Vec<(CacheKey, CachedOutcome)>,
    /// Per-worker execution, cache-replay, and rejection counters.
    stats: BatchExecutionStats,
    /// Worker-local execution profile state selected statically by `R`.
    profile: R::State,
    /// Earliest fatal error encountered by this worker, if any.
    failure: WorkerFailure,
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

/// Multi-worker, warm-cached batch query use case bound strictly to a [`SealedQuery`].
pub(super) struct ParallelQueryUseCaseImpl<P, I> {
    /// Sealed executable binding compiled `DirectProgram`, native provider `P`, and fingerprint.
    sealed: SealedQuery<P>,
    /// Concurrency policy (`Single` or `Parallel(n)`).
    workers: ExecutionWorkers,
    /// Content-addressed warm cache configuration.
    cache: BatchCache,
    /// Instrumentation recorder selected at composition.
    instruments: I,
}

impl<P, I> ParallelQueryUseCaseImpl<P, I>
where
    P: SyntaxTreeProviderServicePort + PolicyServicePort + Send + Sync,
    I: Instruments,
{
    /// Construct a multi-worker, warm-cached batch query use case from a [`SealedQuery`].
    pub(super) const fn new(
        sealed: SealedQuery<P>,
        workers: ExecutionWorkers,
        cache: BatchCache,
        instruments: I,
    ) -> Self {
        Self {
            sealed,
            workers,
            cache,
            instruments,
        }
    }

    /// Replay a cached file outcome into `accum` sharing `Arc` slices zero-copy until flush.
    fn replay_cached<E, R>(
        accum: &mut WorkerAccum<E, R>,
        file_index: usize,
        path: &BatchPath,
        outcome: &CachedOutcome,
    ) where
        R: ProfileRecorder,
    {
        accum.stats.files_from_cache = accum.stats.files_from_cache.saturating_add(1_usize);
        let replayed_hits = match outcome {
            CachedOutcome::Rejected { hits, .. } | CachedOutcome::Accepted { hits, .. } => {
                hits.as_ref()
            }
        };
        R::record_cache_replay(&mut accum.profile, replayed_hits);
        match outcome {
            CachedOutcome::Rejected { hits, diagnostics } => {
                accum.stats.files_rejected = accum.stats.files_rejected.saturating_add(1_usize);
                if !hits.is_empty() {
                    accum.findings.push(StagedFindings {
                        file_index: FileIndex(file_index),
                        hits: StagedHits::Shared(Arc::clone(hits)),
                    });
                }
                if !diagnostics.is_empty() {
                    accum.diagnostics.push(StagedDiagnostic {
                        file_index: FileIndex(file_index),
                        path: path.clone(),
                        stage: DiagnosticStage::StageOne,
                        spans: StagedSpans::Shared(Arc::clone(diagnostics)),
                    });
                }
                accum.rejected_files.push(StagedRejected {
                    file_index: FileIndex(file_index),
                    path: path.clone(),
                    diagnostics: StagedSpans::Shared(Arc::clone(diagnostics)),
                });
            }
            CachedOutcome::Accepted { hits, diagnostics } => {
                if !hits.is_empty() {
                    accum.findings.push(StagedFindings {
                        file_index: FileIndex(file_index),
                        hits: StagedHits::Shared(Arc::clone(hits)),
                    });
                }
                if !diagnostics.is_empty() {
                    accum.diagnostics.push(StagedDiagnostic {
                        file_index: FileIndex(file_index),
                        path: path.clone(),
                        stage: DiagnosticStage::StageOne,
                        spans: StagedSpans::Shared(Arc::clone(diagnostics)),
                    });
                }
            }
        }
    }

    /// Record a live `FileExecutionOutcome` into `accum` and pending warm-cache updates.
    ///
    /// Moves `outcome.hits` and accepted `outcome.diagnostics` zero-copy when caching is disabled,
    /// and shares a single `Arc<[DirectHit]>` / `Arc<[ByteSpan]>` allocation when caching is enabled.
    fn record_live_outcome<E, R>(
        accum: &mut WorkerAccum<E, R>,
        file_index: usize,
        path: &BatchPath,
        key_state: CacheKeyState,
        outcome: FileExecutionOutcome,
    ) -> Result<(), QueryError>
    where
        R: ProfileRecorder,
    {
        if outcome.acceptance == SyntaxAcceptance::Undetermined {
            return Err(QueryError::Walk(WalkError::Library));
        }
        match key_state {
            CacheKeyState::Disabled => Self::record_live_uncached(accum, file_index, path, outcome),
            CacheKeyState::Miss(key) => {
                Self::record_live_cached(accum, file_index, path, key, outcome)
            }
        }
    }

    /// Record a live outcome with caching disabled, moving vectors zero-copy.
    fn record_live_uncached<E, R>(
        accum: &mut WorkerAccum<E, R>,
        file_index: usize,
        path: &BatchPath,
        outcome: FileExecutionOutcome,
    ) -> Result<(), QueryError>
    where
        R: ProfileRecorder,
    {
        let FileExecutionOutcome {
            hits,
            acceptance,
            diagnostics,
        } = outcome;
        if !hits.is_empty() {
            accum.findings.push(StagedFindings {
                file_index: FileIndex(file_index),
                hits: StagedHits::Owned(hits),
            });
        }
        match acceptance {
            SyntaxAcceptance::Accepted => {
                if !diagnostics.is_empty() {
                    accum.diagnostics.push(StagedDiagnostic {
                        file_index: FileIndex(file_index),
                        path: path.clone(),
                        stage: DiagnosticStage::StageOne,
                        spans: StagedSpans::Owned(diagnostics),
                    });
                }
                Ok(())
            }
            SyntaxAcceptance::Rejected => {
                accum.stats.files_rejected = accum.stats.files_rejected.saturating_add(1_usize);
                let shared_diags: Arc<[ByteSpan]> = Arc::from(diagnostics);
                if !shared_diags.is_empty() {
                    accum.diagnostics.push(StagedDiagnostic {
                        file_index: FileIndex(file_index),
                        path: path.clone(),
                        stage: DiagnosticStage::StageOne,
                        spans: StagedSpans::Shared(Arc::clone(&shared_diags)),
                    });
                }
                accum.rejected_files.push(StagedRejected {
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
    fn record_live_cached<E, R>(
        accum: &mut WorkerAccum<E, R>,
        file_index: usize,
        path: &BatchPath,
        key: CacheKey,
        outcome: FileExecutionOutcome,
    ) -> Result<(), QueryError>
    where
        R: ProfileRecorder,
    {
        let FileExecutionOutcome {
            hits,
            acceptance,
            diagnostics,
        } = outcome;
        let cached_hits: Arc<[DirectHit]> = Arc::from(hits);
        if !cached_hits.is_empty() {
            accum.findings.push(StagedFindings {
                file_index: FileIndex(file_index),
                hits: StagedHits::Shared(Arc::clone(&cached_hits)),
            });
        }
        let cached_diagnostics: Arc<[ByteSpan]> = Arc::from(diagnostics);
        match acceptance {
            SyntaxAcceptance::Accepted => {
                if !cached_diagnostics.is_empty() {
                    accum.diagnostics.push(StagedDiagnostic {
                        file_index: FileIndex(file_index),
                        path: path.clone(),
                        stage: DiagnosticStage::StageOne,
                        spans: StagedSpans::Shared(Arc::clone(&cached_diagnostics)),
                    });
                }
                accum.cache_updates.push((
                    key,
                    CachedOutcome::Accepted {
                        hits: cached_hits,
                        diagnostics: cached_diagnostics,
                    },
                ));
                Ok(())
            }
            SyntaxAcceptance::Rejected => {
                accum.stats.files_rejected = accum.stats.files_rejected.saturating_add(1_usize);
                if !cached_diagnostics.is_empty() {
                    accum.diagnostics.push(StagedDiagnostic {
                        file_index: FileIndex(file_index),
                        path: path.clone(),
                        stage: DiagnosticStage::StageOne,
                        spans: StagedSpans::Shared(Arc::clone(&cached_diagnostics)),
                    });
                }
                accum.rejected_files.push(StagedRejected {
                    file_index: FileIndex(file_index),
                    path: path.clone(),
                    diagnostics: StagedSpans::Shared(Arc::clone(&cached_diagnostics)),
                });
                accum.cache_updates.push((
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
    fn run_one<E, R>(
        accum: &mut WorkerAccum<E, R>,
        file_index: usize,
        item: &WorkItem,
        cache_table: &CacheTable,
        budget: &InFlightByteBudget,
    ) -> Result<(), QueryError>
    where
        E: ExecuteServicePort,
        R: ProfileRecorder,
    {
        let source_bytes = item.take_source();
        let key_state = if cache_table.is_active() == Flag::Raised {
            let key = cache::file_key(&item.path.0, &source_bytes)?;
            if let CacheLookup::Hit(outcome) = cache_table.get(&key) {
                drop(source_bytes);
                Self::replay_cached(accum, file_index, &item.path, outcome);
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
        accum.unused_rows.clear();
        let eval_step = catch_unwind(AssertUnwindSafe(|| {
            let sink = R::sink(&mut accum.profile);
            accum
                .engine
                .execute_and_extract(ExtractPlan::None, input, sink, &mut accum.unused_rows)
        }));
        drop(source_bytes);
        let Ok(eval_result) = eval_step else {
            drop(permit);
            return Err(QueryError::WorkerPanicked);
        };
        accum.stats.files_executed = accum.stats.files_executed.saturating_add(1_usize);
        let outcome_result = match eval_result {
            Ok(outcome) => {
                Self::record_live_outcome(accum, file_index, &item.path, key_state, outcome)
            }
            Err(WalkError::Rejected) => {
                accum.stats.files_rejected = accum.stats.files_rejected.saturating_add(1_usize);
                accum.rejected_files.push(StagedRejected {
                    file_index: FileIndex(file_index),
                    path: item.path.clone(),
                    diagnostics: StagedSpans::Owned(Vec::new()),
                });
                if let CacheKeyState::Miss(key) = key_state {
                    accum.cache_updates.push((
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

    /// Process one stolen slice of file indices while tracking the earliest failure index.
    fn run_chunk<E, R>(
        accum: &mut WorkerAccum<E, R>,
        items: &[WorkItem],
        slice: &[usize],
        earliest_err: &AtomicUsize,
        cache_table: &CacheTable,
        budget: &InFlightByteBudget,
    ) where
        E: ExecuteServicePort,
        R: ProfileRecorder,
    {
        for &file_index in slice {
            if file_index >= earliest_err.load(Ordering::Relaxed) {
                continue;
            }
            if let Some(item) = items.get(file_index)
                && let Err(err) = Self::run_one(accum, file_index, item, cache_table, budget)
            {
                if earliest_err.fetch_min(file_index, Ordering::Relaxed) > file_index {
                    // Updated shared earliest failure watermark.
                }
                accum.failure.record_indexed(FileIndex(file_index), err);
            }
        }
    }

    /// Execute one worker's steal loop over LPT-ordered `order`, tracking earliest failure index.
    fn worker_loop<R>(
        &self,
        items: &[WorkItem],
        order: &[usize],
        cursor: &AtomicUsize,
        earliest_err: &AtomicUsize,
        cache_table: &CacheTable,
        budget: &InFlightByteBudget,
    ) -> WorkerOutput<R>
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
        let total = order.len();
        loop {
            let start = cursor.load(Ordering::Relaxed);
            let Some(&first_idx) = order.get(start) else {
                break;
            };
            let first_len = items.get(first_idx).map_or(0_usize, |item| item.len);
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
            if let Some(slice) = order.get(lo..hi) {
                Self::run_chunk(&mut accum, items, slice, earliest_err, cache_table, budget);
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
    fn run_workers<R>(
        &self,
        items: &[WorkItem],
        order: &[usize],
        worker_count: usize,
        cache_table: &CacheTable,
    ) -> Vec<WorkerOutput<R>>
    where
        R: ProfileRecorder,
    {
        let cursor = AtomicUsize::new(0_usize);
        let earliest_err = AtomicUsize::new(usize::MAX);
        let budget = InFlightByteBudget::new(MAX_INFLIGHT_BYTES);
        if worker_count == 1_usize {
            return vec![self.worker_loop::<R>(
                items,
                order,
                &cursor,
                &earliest_err,
                cache_table,
                &budget,
            )];
        }
        let cursor_ref = &cursor;
        let earliest_ref = &earliest_err;
        let budget_ref = &budget;
        thread::scope(|scope| {
            let mut handles = Vec::with_capacity(worker_count);
            for _ in 0_usize..worker_count {
                handles.push(scope.spawn(move || {
                    self.worker_loop::<R>(
                        items,
                        order,
                        cursor_ref,
                        earliest_ref,
                        cache_table,
                        budget_ref,
                    )
                }));
            }
            let mut collected = Vec::with_capacity(worker_count);
            for handle in handles {
                match handle.join() {
                    Ok(output) => collected.push(output),
                    Err(_) => collected.push(WorkerOutput::panicked()),
                }
            }
            collected
        })
    }

    /// Run the batch under static profiling strategy `R` with LPT scheduling and locked cache flush.
    fn execute_batch_with<R>(&self, files: Vec<SourceFile>) -> Result<QueryReport, QueryError>
    where
        R: ProfileRecorder,
    {
        let fingerprint = self.sealed.fingerprint();
        let domain = self.sealed.domain();
        let mut cache_table = CacheTable::load(&self.cache, fingerprint, domain)?;
        let file_count = files.len();
        let worker_count = match self.workers {
            ExecutionWorkers::Single => 1_usize,
            ExecutionWorkers::Parallel(count) => count.get().min(file_count).max(1_usize),
        };
        let work_items: Vec<WorkItem> = files.into_iter().map(WorkItem::from_source).collect();
        let mut order: Vec<usize> = (0_usize..file_count).collect();
        if worker_count > 1_usize {
            order.sort_unstable_by(|&lhs, &rhs| {
                let lhs_len = work_items.get(lhs).map_or(0_usize, |item| item.len);
                let rhs_len = work_items.get(rhs).map_or(0_usize, |item| item.len);
                rhs_len.cmp(&lhs_len).then_with(|| lhs.cmp(&rhs))
            });
        }
        let outputs = self.run_workers::<R>(&work_items, &order, worker_count, &cache_table);
        drop(work_items);
        cache_table.release_entries();

        let mut merged_failure = WorkerFailure::None;
        let mut staged_findings = Vec::new();
        let mut staged_rejected = Vec::new();
        let mut staged_diagnostics = Vec::new();
        let mut total_stats = BatchExecutionStats::zero();
        let mut worker_profiles = Vec::with_capacity(outputs.len());
        for out in outputs {
            merged_failure.merge(out.failure);
            staged_findings.extend(out.findings);
            staged_rejected.extend(out.rejected_files);
            staged_diagnostics.extend(out.diagnostics);
            total_stats.files_executed = total_stats
                .files_executed
                .saturating_add(out.stats.files_executed);
            total_stats.files_from_cache = total_stats
                .files_from_cache
                .saturating_add(out.stats.files_from_cache);
            total_stats.files_rejected = total_stats
                .files_rejected
                .saturating_add(out.stats.files_rejected);
            if matches!(merged_failure, WorkerFailure::None) {
                cache_table.insert_batch(out.cache_updates)?;
            }
            worker_profiles.push(out.profile);
        }
        match merged_failure {
            WorkerFailure::None => {}
            WorkerFailure::Indexed { error, .. } | WorkerFailure::Unindexed(error) => {
                return Err(error);
            }
        }
        cache_table.flush(fingerprint)?;
        staged_findings.sort_unstable_by_key(|entry| entry.file_index);
        staged_rejected.sort_unstable_by_key(|entry| entry.file_index);
        staged_diagnostics.sort_unstable_by_key(|entry| entry.file_index);
        let all_findings: Vec<FileFindings> = staged_findings
            .into_iter()
            .map(StagedFindings::into_public)
            .collect();
        let all_rejected: Vec<RejectedFile> = staged_rejected
            .into_iter()
            .map(StagedRejected::into_public)
            .collect();
        let all_diagnostics: Vec<FileDiagnostic> = staged_diagnostics
            .into_iter()
            .map(StagedDiagnostic::into_public)
            .collect();
        Ok(QueryReport {
            files: all_findings,
            rejected_files: all_rejected,
            diagnostics: all_diagnostics,
            stats: total_stats,
            profile: R::finish(worker_profiles),
        })
    }

    /// Dispatch once at the request boundary to a monomorphized static profiling strategy.
    fn execute_batch(&self, request: QueryRequest) -> Result<QueryReport, QueryError> {
        if request.files.is_empty() {
            return Err(QueryError::EmptyFiles);
        }
        match request.recording {
            ProfileRecording::Off => self.execute_batch_with::<QuietProfileRecorder>(request.files),
            ProfileRecording::On => self.execute_batch_with::<ActiveProfileRecorder>(request.files),
        }
    }
}

impl<P, I> QueryUseCase for ParallelQueryUseCaseImpl<P, I>
where
    P: SyntaxTreeProviderServicePort + PolicyServicePort + Send + Sync,
    I: Instruments,
{
    fn query(&mut self, request: QueryRequest) -> Result<QueryReport, QueryError> {
        let start = self.instruments.enter(PointName::from(QueryPoint::Run));
        let rows_in = u64::try_from(request.files.len()).unwrap_or(u64::MAX);
        let verdict = self.execute_batch(request);
        let (rows_out, files_executed, files_from_cache, files_rejected) = match &verdict {
            Ok(report) => (
                u64::try_from(report.files.len()).unwrap_or(u64::MAX),
                u64::try_from(report.stats.files_executed).unwrap_or(u64::MAX),
                u64::try_from(report.stats.files_from_cache).unwrap_or(u64::MAX),
                u64::try_from(report.stats.files_rejected).unwrap_or(u64::MAX),
            ),
            Err(_) => (0_u64, 0_u64, 0_u64, 0_u64),
        };
        let counts = [
            MeasurementCount {
                name: CountName::from("rows_in"),
                value: CountAmount::from(rows_in),
            },
            MeasurementCount {
                name: CountName::from("rows_out"),
                value: CountAmount::from(rows_out),
            },
            MeasurementCount {
                name: CountName::from("files_executed"),
                value: CountAmount::from(files_executed),
            },
            MeasurementCount {
                name: CountName::from("files_from_cache"),
                value: CountAmount::from(files_from_cache),
            },
            MeasurementCount {
                name: CountName::from("files_rejected"),
                value: CountAmount::from(files_rejected),
            },
        ];
        self.instruments.leave(start, &counts);
        verdict
    }
}
