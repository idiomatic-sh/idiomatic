//! Canonical batch and streaming structural query use case (single- or multi-worker, warm-cached).

use super::cache::CacheTable;
use super::constants::{
    WARM_CACHE_CREATED_OUTCOME, WARM_CACHE_LOAD_POINT, WARM_CACHE_LOADED_OUTCOME,
};
use super::errors::QueryError;
use super::interface::{FileLoaderPort, QuerySinkPort, QueryUseCase, StreamingQueryUseCase};
use super::scheduler::{WorkerFailure, run_scheduled_pool};
use super::sealed::SealedQuery;
use super::staging::{CollectingSink, InMemoryFileLoader};
use super::types::{
    ActiveProfileRecorder, BatchCache, BatchExecutionStats, CacheLoadOutcome, ExecutionWorkers,
    ProfileRecorder, ProfileRecording, QueryPoint, QueryReport, QueryRequest, QuietProfileRecorder,
    StreamFileEntry, StreamQueryReport, StreamQueryRequest,
};
use super::worker::{CacheRuntime, SingleFileWorkload};
use instrumentation::{
    CountAmount, CountName, Instruments, MeasurementCount, PointName, outcome_literal,
    point_literal,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;
use ryo_operators::direct_match::schema::ScreenMode;

/// Canonical single- or multi-worker, warm-cached, streaming batch query use case bound to [`SealedQuery`].
pub(super) struct QueryUseCaseImpl<P, I> {
    /// Sealed executable binding compiled `DirectProgram`, native provider `P`, and fingerprint.
    sealed: SealedQuery<P>,
    /// Concurrency policy (`Single` or `Parallel(n)`).
    workers: ExecutionWorkers,
    /// Content-addressed warm cache configuration.
    cache: BatchCache,
    /// Pre-parse screening policy (`Screened` or `Diagnosed`).
    screen_mode: ScreenMode,
    /// Instrumentation recorder selected at composition.
    instruments: I,
}

impl<P, I> QueryUseCaseImpl<P, I>
where
    P: SyntaxTreeProviderServicePort + Send + Sync,
    I: Instruments,
{
    /// Construct the canonical batch query use case from a [`SealedQuery`].
    pub(super) const fn new(
        sealed: SealedQuery<P>,
        workers: ExecutionWorkers,
        cache: BatchCache,
        screen_mode: ScreenMode,
        instruments: I,
    ) -> Self {
        Self {
            sealed,
            workers,
            cache,
            screen_mode,
            instruments,
        }
    }

    /// Run a streaming batch under static profiling strategy `R` on the shared LPT work-stealing
    /// scheduler with 96 MiB in-flight byte budgeting, lazy `pread` warm cache, and atomic flush.
    fn execute_stream_with<R, L, S>(
        &self,
        entries: &[StreamFileEntry],
        loader: &L,
        sink: &S,
    ) -> Result<StreamQueryReport, QueryError>
    where
        R: ProfileRecorder,
        L: FileLoaderPort,
        S: QuerySinkPort,
    {
        let fingerprint = self.sealed.fingerprint().for_screen_mode(self.screen_mode);
        let domain = self.sealed.domain();
        let mut cache_table = CacheTable::load(&self.cache, fingerprint, domain)?;
        let cache_load = cache_table.load_outcome();
        match cache_load {
            CacheLoadOutcome::Loaded => {
                self.instruments.outcome(
                    point_literal(WARM_CACHE_LOAD_POINT),
                    outcome_literal(WARM_CACHE_LOADED_OUTCOME),
                );
            }
            CacheLoadOutcome::Created => {
                self.instruments.outcome(
                    point_literal(WARM_CACHE_LOAD_POINT),
                    outcome_literal(WARM_CACHE_CREATED_OUTCOME),
                );
            }
            CacheLoadOutcome::Disabled => {}
        }

        let recorder = cache_table.new_recorder();
        let workload = SingleFileWorkload::<P, I, R, L, S>::new(
            &self.sealed,
            &self.instruments,
            entries,
            loader,
            sink,
            CacheRuntime {
                table: &cache_table,
                recorder: &recorder,
            },
            self.screen_mode,
        );
        let outputs = run_scheduled_pool(&workload, entries.len(), self.workers);
        cache_table.release_entries();

        let mut merged_failure = WorkerFailure::None;
        let mut live_file_indices = Vec::new();
        let mut replayed_file_indices = Vec::new();
        let mut total_stats = BatchExecutionStats::zero();
        let mut worker_profiles = Vec::with_capacity(outputs.len());
        for out in outputs {
            merged_failure.merge(out.failure);
            live_file_indices.extend(out.live_file_indices);
            replayed_file_indices.extend(out.replayed_file_indices);
            total_stats.files_executed = total_stats
                .files_executed
                .saturating_add(out.stats.files_executed);
            total_stats.files_from_cache = total_stats
                .files_from_cache
                .saturating_add(out.stats.files_from_cache);
            total_stats.files_rejected = total_stats
                .files_rejected
                .saturating_add(out.stats.files_rejected);
            total_stats.files_rejected_live = total_stats
                .files_rejected_live
                .saturating_add(out.stats.files_rejected_live);
            worker_profiles.push(out.profile);
        }
        match merged_failure {
            WorkerFailure::None => {}
            WorkerFailure::Indexed { error, .. } | WorkerFailure::Unindexed(error) => {
                return Err(error);
            }
        }
        cache_table.absorb_recorded(recorder)?;
        cache_table.flush(fingerprint)?;

        live_file_indices.sort_unstable();
        replayed_file_indices.sort_unstable();
        Ok(StreamQueryReport {
            live_file_indices,
            replayed_file_indices,
            stats: total_stats,
            cache_load,
            profile: R::finish(worker_profiles),
        })
    }

    /// Dispatch once at the streaming boundary to a monomorphized static profiling strategy.
    fn execute_stream<L, S>(
        &self,
        request: &StreamQueryRequest,
        loader: &L,
        sink: &S,
    ) -> Result<StreamQueryReport, QueryError>
    where
        L: FileLoaderPort,
        S: QuerySinkPort,
    {
        if request.files.is_empty() {
            return Err(QueryError::EmptyFiles);
        }
        match request.recording {
            ProfileRecording::Off => {
                self.execute_stream_with::<QuietProfileRecorder, L, S>(&request.files, loader, sink)
            }
            ProfileRecording::On => self.execute_stream_with::<ActiveProfileRecorder, L, S>(
                &request.files,
                loader,
                sink,
            ),
        }
    }

    /// Record standard `query.run` instrumentation counts on completion.
    fn record_query_run(
        &self,
        start: I::Start,
        rows_in: usize,
        rows_out: usize,
        stats: BatchExecutionStats,
    ) {
        let to_u64 = super::constants::usize_to_u64;
        let counts = [
            MeasurementCount {
                name: CountName::from("rows_in"),
                value: CountAmount::from(to_u64(rows_in)),
            },
            MeasurementCount {
                name: CountName::from("rows_out"),
                value: CountAmount::from(to_u64(rows_out)),
            },
            MeasurementCount {
                name: CountName::from("files_executed"),
                value: CountAmount::from(to_u64(stats.files_executed)),
            },
            MeasurementCount {
                name: CountName::from("files_from_cache"),
                value: CountAmount::from(to_u64(stats.files_from_cache)),
            },
            MeasurementCount {
                name: CountName::from("files_rejected"),
                value: CountAmount::from(to_u64(stats.files_rejected)),
            },
        ];
        self.instruments.leave(start, &counts);
    }
}

impl<P, I> QueryUseCase for QueryUseCaseImpl<P, I>
where
    P: SyntaxTreeProviderServicePort + Send + Sync,
    I: Instruments,
{
    fn query(&self, request: QueryRequest) -> Result<QueryReport, QueryError> {
        let start = self.instruments.enter(PointName::from(QueryPoint::Run));
        let rows_in = request.files.len();
        let (entries, loader) = InMemoryFileLoader::from_sources(request.files);
        let sink = CollectingSink::new();
        let stream_req = StreamQueryRequest {
            files: entries,
            recording: request.recording,
        };
        let verdict = match self.execute_stream(&stream_req, &loader, &sink) {
            Ok(summary) => {
                let (files, rejected_files, diagnostics) = sink.into_sorted();
                Ok(QueryReport {
                    files,
                    rejected_files,
                    diagnostics,
                    live_file_indices: summary.live_file_indices,
                    replayed_file_indices: summary.replayed_file_indices,
                    stats: summary.stats,
                    cache_load: summary.cache_load,
                    profile: summary.profile,
                })
            }
            Err(err) => Err(err),
        };
        let (rows_out, stats) = match &verdict {
            Ok(report) => (report.files.len(), report.stats),
            Err(_) => (0_usize, BatchExecutionStats::zero()),
        };
        self.record_query_run(start, rows_in, rows_out, stats);
        verdict
    }
}

impl<P, I> StreamingQueryUseCase for QueryUseCaseImpl<P, I>
where
    P: SyntaxTreeProviderServicePort + Send + Sync,
    I: Instruments,
{
    fn query_stream<L, S>(
        &self,
        request: StreamQueryRequest,
        loader: &L,
        sink: &S,
    ) -> Result<StreamQueryReport, QueryError>
    where
        L: FileLoaderPort,
        S: QuerySinkPort,
    {
        let start = self.instruments.enter(PointName::from(QueryPoint::Run));
        let rows_in = request.files.len();
        let verdict = self.execute_stream(&request, loader, sink);
        let (rows_out, stats) = match &verdict {
            Ok(report) => (
                report
                    .live_file_indices
                    .len()
                    .saturating_add(report.replayed_file_indices.len()),
                report.stats,
            ),
            Err(_) => (0_usize, BatchExecutionStats::zero()),
        };
        self.record_query_run(start, rows_in, rows_out, stats);
        verdict
    }
}
