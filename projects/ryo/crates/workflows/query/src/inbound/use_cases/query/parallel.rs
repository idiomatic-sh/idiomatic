//! Multi-worker LPT work-stealing + packed warm-cache batch execution bound to a `SealedQuery`.

mod budget;

pub(super) use self::budget::{InFlightByteBudget, MAX_INFLIGHT_BYTES};
use super::cache::{self, CacheKey, CacheLookup, CacheTable, CachedOutcome};
use super::errors::QueryError;
use super::interface::QueryUseCase;
use super::sealed::SealedQuery;
use super::types::{
    ActiveProfileRecorder, BatchCache, BatchExecutionStats, DiagnosticStage, ExecutionWorkers,
    FileDiagnostic, FileFindings, FileIndex, ProfileRecorder, ProfileRecording, QueryPoint,
    QueryReport, QueryRequest, QuietProfileRecorder, RejectedFile, SourceFile,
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
    findings: Vec<FileFindings>,
    /// Files rejected by the language parser tagged with their original `FileIndex`.
    rejected_files: Vec<RejectedFile>,
    /// Diagnostics collected per file and stage.
    diagnostics: Vec<FileDiagnostic>,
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
    findings: Vec<FileFindings>,
    /// Rejected files recorded by this worker.
    rejected_files: Vec<RejectedFile>,
    /// Diagnostics recorded by this worker.
    diagnostics: Vec<FileDiagnostic>,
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

    /// Replay a cached file outcome into `accum` preserving hits, rejections, diagnostics, and profile counts.
    fn replay_cached<E, R>(
        accum: &mut WorkerAccum<E, R>,
        file_index: usize,
        file: &SourceFile,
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
                    accum.findings.push(FileFindings {
                        file_index: FileIndex(file_index),
                        hits: hits.to_vec(),
                    });
                }
                if !diagnostics.is_empty() {
                    accum.diagnostics.push(FileDiagnostic {
                        file_index: FileIndex(file_index),
                        path: file.path.clone(),
                        stage: DiagnosticStage::StageOne,
                        spans: diagnostics.to_vec(),
                    });
                }
                accum.rejected_files.push(RejectedFile {
                    file_index: FileIndex(file_index),
                    path: file.path.clone(),
                    diagnostics: diagnostics.to_vec(),
                });
            }
            CachedOutcome::Accepted { hits, diagnostics } => {
                if !hits.is_empty() {
                    accum.findings.push(FileFindings {
                        file_index: FileIndex(file_index),
                        hits: hits.to_vec(),
                    });
                }
                if !diagnostics.is_empty() {
                    accum.diagnostics.push(FileDiagnostic {
                        file_index: FileIndex(file_index),
                        path: file.path.clone(),
                        stage: DiagnosticStage::StageOne,
                        spans: diagnostics.to_vec(),
                    });
                }
            }
        }
    }

    /// Record a live `FileExecutionOutcome` into `accum` and pending warm-cache updates.
    ///
    /// Moves `outcome.hits` and accepted `outcome.diagnostics` zero-copy when caching is disabled,
    /// and shares immutable `Arc<[DirectHit]>` / `Arc<[ByteSpan]>` slices when caching is enabled.
    fn record_live_outcome<E, R>(
        accum: &mut WorkerAccum<E, R>,
        file_index: usize,
        file: &SourceFile,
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
            CacheKeyState::Disabled => Self::record_live_uncached(accum, file_index, file, outcome),
            CacheKeyState::Miss(key) => {
                Self::record_live_cached(accum, file_index, file, key, outcome)
            }
        }
    }

    /// Record a live outcome with caching disabled, moving vectors zero-copy.
    fn record_live_uncached<E, R>(
        accum: &mut WorkerAccum<E, R>,
        file_index: usize,
        file: &SourceFile,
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
            accum.findings.push(FileFindings {
                file_index: FileIndex(file_index),
                hits,
            });
        }
        match acceptance {
            SyntaxAcceptance::Accepted => {
                if !diagnostics.is_empty() {
                    accum.diagnostics.push(FileDiagnostic {
                        file_index: FileIndex(file_index),
                        path: file.path.clone(),
                        stage: DiagnosticStage::StageOne,
                        spans: diagnostics,
                    });
                }
                Ok(())
            }
            SyntaxAcceptance::Rejected => {
                accum.stats.files_rejected = accum.stats.files_rejected.saturating_add(1_usize);
                if !diagnostics.is_empty() {
                    accum.diagnostics.push(FileDiagnostic {
                        file_index: FileIndex(file_index),
                        path: file.path.clone(),
                        stage: DiagnosticStage::StageOne,
                        spans: diagnostics.as_slice().to_vec(),
                    });
                }
                accum.rejected_files.push(RejectedFile {
                    file_index: FileIndex(file_index),
                    path: file.path.clone(),
                    diagnostics,
                });
                Ok(())
            }
            SyntaxAcceptance::Undetermined => Err(QueryError::Walk(WalkError::Library)),
        }
    }

    /// Record a live outcome on a cache miss, sharing `Arc<[DirectHit]>` / `Arc<[ByteSpan]>` slices.
    fn record_live_cached<E, R>(
        accum: &mut WorkerAccum<E, R>,
        file_index: usize,
        file: &SourceFile,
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
        let cached_hits: Arc<[DirectHit]> = Arc::from(hits.as_slice());
        if !hits.is_empty() {
            accum.findings.push(FileFindings {
                file_index: FileIndex(file_index),
                hits,
            });
        }
        let cached_diagnostics: Arc<[ByteSpan]> = Arc::from(diagnostics.as_slice());
        match acceptance {
            SyntaxAcceptance::Accepted => {
                if !diagnostics.is_empty() {
                    accum.diagnostics.push(FileDiagnostic {
                        file_index: FileIndex(file_index),
                        path: file.path.clone(),
                        stage: DiagnosticStage::StageOne,
                        spans: diagnostics,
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
                if !diagnostics.is_empty() {
                    accum.diagnostics.push(FileDiagnostic {
                        file_index: FileIndex(file_index),
                        path: file.path.clone(),
                        stage: DiagnosticStage::StageOne,
                        spans: cached_diagnostics.to_vec(),
                    });
                }
                accum.rejected_files.push(RejectedFile {
                    file_index: FileIndex(file_index),
                    path: file.path.clone(),
                    diagnostics,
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

    /// Evaluate one file index using `accum`, `budget`, and the read-only `cache_table`.
    fn run_one<E, R>(
        accum: &mut WorkerAccum<E, R>,
        file_index: usize,
        file: &SourceFile,
        cache_table: &CacheTable,
        budget: &InFlightByteBudget,
    ) -> Result<(), QueryError>
    where
        E: ExecuteServicePort,
        R: ProfileRecorder,
    {
        let key_state = if cache_table.is_active() == Flag::Raised {
            let key = cache::file_key(&file.path.0, &file.source.0)?;
            if let CacheLookup::Hit(outcome) = cache_table.get(&key) {
                Self::replay_cached(accum, file_index, file, outcome);
                return Ok(());
            }
            CacheKeyState::Miss(key)
        } else {
            CacheKeyState::Disabled
        };

        let permit = budget.acquire(file.source.0.len());
        let input = FileInput {
            path: NameText::from(file.path.0.as_str()),
            source: ByteSlice::from(file.source.0.as_slice()),
        };
        accum.unused_rows.clear();
        let eval_step = catch_unwind(AssertUnwindSafe(|| {
            let sink = R::sink(&mut accum.profile);
            accum
                .engine
                .execute_and_extract(ExtractPlan::None, input, sink, &mut accum.unused_rows)
        }));
        drop(permit);
        let Ok(eval_result) = eval_step else {
            return Err(QueryError::WorkerPanicked);
        };
        accum.stats.files_executed = accum.stats.files_executed.saturating_add(1_usize);
        match eval_result {
            Ok(outcome) => Self::record_live_outcome(accum, file_index, file, key_state, outcome),
            Err(WalkError::Rejected) => {
                accum.stats.files_rejected = accum.stats.files_rejected.saturating_add(1_usize);
                accum.rejected_files.push(RejectedFile {
                    file_index: FileIndex(file_index),
                    path: file.path.clone(),
                    diagnostics: Vec::new(),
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
        }
    }

    /// Process one stolen slice of file indices while tracking the earliest failure index.
    fn run_chunk<E, R>(
        accum: &mut WorkerAccum<E, R>,
        files: &[SourceFile],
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
            if let Some(file) = files.get(file_index)
                && let Err(err) = Self::run_one(accum, file_index, file, cache_table, budget)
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
        files: &[SourceFile],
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
            let first_len = files
                .get(first_idx)
                .map_or(0_usize, |file| file.source.0.len());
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
                Self::run_chunk(&mut accum, files, slice, earliest_err, cache_table, budget);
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
        files: &[SourceFile],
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
                files,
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
                        files,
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
    fn execute_batch_with<R>(&self, files: &[SourceFile]) -> Result<QueryReport, QueryError>
    where
        R: ProfileRecorder,
    {
        let fingerprint = self.sealed.fingerprint();
        let domain = self.sealed.domain();
        let mut cache_table = CacheTable::load(&self.cache, fingerprint, domain)?;
        let worker_count = match self.workers {
            ExecutionWorkers::Single => 1_usize,
            ExecutionWorkers::Parallel(count) => count.get().min(files.len()).max(1_usize),
        };
        let mut order: Vec<usize> = (0_usize..files.len()).collect();
        if worker_count > 1_usize {
            order.sort_unstable_by(|&lhs, &rhs| {
                let lhs_len = files.get(lhs).map_or(0_usize, |file| file.source.0.len());
                let rhs_len = files.get(rhs).map_or(0_usize, |file| file.source.0.len());
                rhs_len.cmp(&lhs_len).then_with(|| lhs.cmp(&rhs))
            });
        }
        let outputs = self.run_workers::<R>(files, &order, worker_count, &cache_table);

        let mut merged_failure = WorkerFailure::None;
        let mut all_findings = Vec::new();
        let mut all_rejected = Vec::new();
        let mut all_diagnostics = Vec::new();
        let mut total_stats = BatchExecutionStats::zero();
        let mut worker_profiles = Vec::with_capacity(outputs.len());
        for out in outputs {
            merged_failure.merge(out.failure);
            all_findings.extend(out.findings);
            all_rejected.extend(out.rejected_files);
            all_diagnostics.extend(out.diagnostics);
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
        all_findings.sort_unstable_by_key(|entry| entry.file_index);
        all_rejected.sort_unstable_by_key(|entry| entry.file_index);
        all_diagnostics.sort_unstable_by_key(|entry| entry.file_index);
        cache_table.flush(fingerprint)?;
        Ok(QueryReport {
            files: all_findings,
            rejected_files: all_rejected,
            diagnostics: all_diagnostics,
            stats: total_stats,
            profile: R::finish(worker_profiles),
        })
    }

    /// Dispatch once at the request boundary to a monomorphized static profiling strategy.
    fn execute_batch(&self, request: &QueryRequest) -> Result<QueryReport, QueryError> {
        if request.files.is_empty() {
            return Err(QueryError::EmptyFiles);
        }
        match request.recording {
            ProfileRecording::Off => {
                self.execute_batch_with::<QuietProfileRecorder>(&request.files)
            }
            ProfileRecording::On => {
                self.execute_batch_with::<ActiveProfileRecorder>(&request.files)
            }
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
        let verdict = self.execute_batch(&request);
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
