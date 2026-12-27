//! Multi-worker LPT work-stealing + packed warm-cache batch execution bound to a `SealedQuery`.

mod budget;
mod staging;
mod worker;

#[cfg(test)]
pub(super) use self::budget::{InFlightByteBudget, MAX_INFLIGHT_BYTES};
use self::staging::{StagedDiagnostic, StagedFindings, StagedRejected, WorkItem};
use self::worker::{WorkerFailure, WorkerPool};
use super::cache::CacheTable;
use super::errors::QueryError;
use super::interface::QueryUseCase;
use super::sealed::SealedQuery;
use super::types::{
    ActiveProfileRecorder, BatchCache, BatchExecutionStats, ExecutionWorkers, FileDiagnostic,
    FileFindings, ProfileRecorder, ProfileRecording, QueryPoint, QueryReport, QueryRequest,
    QuietProfileRecorder, RejectedFile, SourceFile,
};
use instrumentation::{CountAmount, CountName, Instruments, MeasurementCount, PointName};
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;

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
        let pool = WorkerPool::new(
            &self.sealed,
            &self.instruments,
            &work_items,
            &order,
            &cache_table,
        );
        let outputs = pool.run::<R>(worker_count);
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
