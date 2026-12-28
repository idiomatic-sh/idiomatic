//! `query run` SDK entries validating wire inputs before delegating to query workflows.

use super::errors::RunError;
use super::interface::{
    FileLoaderPort, MultiFileRunEntryServicePort, QuerySinkPort, RunEntryServicePort,
    StreamRunEntryServicePort,
};
use super::multi_types::{CorpusFileMeta, MultiFileRunReport, MultiFileRunRequest};
use super::schemas;
use super::stream_types::{StreamRunReport, StreamRunRequest};
use super::types::{BatchPath, FileIndex, MatchHit, RunReport, RunRequest};
use ryo_operators::direct_match::schema::DirectHit;
use ryo_query::inbound::use_cases::query::errors::QueryError;
use ryo_query::inbound::use_cases::query::interface::{
    FileLoaderPort as CoreFileLoaderPort, QuerySinkPort as CoreQuerySinkPort, QueryUseCase,
    StreamingQueryUseCase,
};
use ryo_query::inbound::use_cases::query::multi_file::MultiFileQueryUseCase;
use ryo_query::inbound::use_cases::query::types::{
    BatchPath as CoreBatchPath, FileDelivery as CoreFileDelivery, FileIndex as CoreFileIndex,
    LoadedSourceFile as CoreLoadedSourceFile,
};

/// Bridge adapting a caller's SDK [`FileLoaderPort`] onto `ryo_query`'s core loader contract.
struct LoaderBridge<'a, L>(&'a L);

impl<L> CoreFileLoaderPort for LoaderBridge<'_, L>
where
    L: FileLoaderPort,
{
    fn load_file(
        &self,
        index: CoreFileIndex,
        path: &CoreBatchPath,
    ) -> Result<CoreLoadedSourceFile, QueryError> {
        let sdk_path = BatchPath(path.0.clone());
        match self.0.load_file(FileIndex(index.0), &sdk_path) {
            Ok(loaded) => Ok(schemas::to_core_loaded(loaded)),
            Err(_) => Err(QueryError::LoaderFailed),
        }
    }
}

/// Bridge adapting a caller's SDK [`QuerySinkPort`] onto `ryo_query`'s core streaming sink contract.
struct SinkBridge<'a, S>(&'a S);

impl<S> CoreQuerySinkPort for SinkBridge<'_, S>
where
    S: QuerySinkPort,
{
    fn on_file_chunk(
        &self,
        file_index: CoreFileIndex,
        hits: &[DirectHit],
    ) -> Result<(), QueryError> {
        let sdk_hits: Vec<MatchHit> = hits.iter().copied().map(schemas::from_core_hit).collect();
        match self.0.on_file_chunk(FileIndex(file_index.0), &sdk_hits) {
            Ok(()) => Ok(()),
            Err(_) => Err(QueryError::SinkFailed),
        }
    }

    fn on_file(&self, delivery: CoreFileDelivery) -> Result<(), QueryError> {
        let sdk_delivery = schemas::from_core_delivery(delivery);
        match self.0.on_file(sdk_delivery) {
            Ok(()) => Ok(()),
            Err(_) => Err(QueryError::SinkFailed),
        }
    }
}

/// SDK boundary adapter validating wire inputs before calling `QueryUseCase` / `StreamingQueryUseCase`.
#[derive(Debug)]
pub(super) struct RunEntryService<U> {
    /// Injected batch query workflow.
    operation: U,
}

impl<U: QueryUseCase> RunEntryService<U> {
    /// Bind the caller-selected query workflow.
    pub(super) const fn new(operation: U) -> Self {
        Self { operation }
    }
}

impl<U: QueryUseCase> RunEntryServicePort for RunEntryService<U> {
    fn run(&self, request: RunRequest) -> Result<RunReport, RunError> {
        let core_request = schemas::read(request)?;
        let report = self
            .operation
            .query(core_request)
            .map_err(schemas::map_query_error)?;
        tracing::debug!(
            files = report.files.len(),
            rejected = report.rejected_files.len()
        );
        Ok(schemas::write_report(report))
    }
}

impl<U: StreamingQueryUseCase> StreamRunEntryServicePort for RunEntryService<U> {
    fn run_stream<L, S>(
        &self,
        request: StreamRunRequest,
        loader: &L,
        sink: &S,
    ) -> Result<StreamRunReport, RunError>
    where
        L: FileLoaderPort,
        S: QuerySinkPort,
    {
        let core_request = schemas::read_stream(request)?;
        let loader_bridge = LoaderBridge(loader);
        let sink_bridge = SinkBridge(sink);
        let report = self
            .operation
            .query_stream(core_request, &loader_bridge, &sink_bridge)
            .map_err(schemas::map_query_error)?;
        tracing::debug!(
            live = report.live_file_indices.len(),
            replayed = report.replayed_file_indices.len(),
            rejected = report.stats.files_rejected
        );
        Ok(schemas::write_stream_report(report))
    }
}

/// SDK boundary adapter validating wire inputs before calling `MultiFileQueryUseCase`.
#[derive(Debug)]
pub(super) struct MultiFileRunEntryService<U> {
    /// Injected 2-stage multi-file query workflow.
    operation: U,
}

impl<U: MultiFileQueryUseCase> MultiFileRunEntryService<U> {
    /// Bind the caller-selected multi-file query workflow.
    pub(super) const fn new(operation: U) -> Self {
        Self { operation }
    }
}

impl<U: MultiFileQueryUseCase> MultiFileRunEntryServicePort for MultiFileRunEntryService<U> {
    fn run_multi(&self, request: MultiFileRunRequest) -> Result<MultiFileRunReport, RunError> {
        self.run_multi_with_corpus(request, Vec::new())
    }

    fn run_multi_with_corpus(
        &self,
        request: MultiFileRunRequest,
        additional_files: Vec<CorpusFileMeta>,
    ) -> Result<MultiFileRunReport, RunError> {
        let core_request = schemas::read_multi_file(request, additional_files)?;
        let report = self
            .operation
            .query_multi(core_request)
            .map_err(schemas::map_multi_error)?;
        tracing::debug!(
            files = report.files.len(),
            rejected = report.rejected_files.len(),
            compare_hits = report.compare_hits.len()
        );
        Ok(schemas::write_multi_report(report))
    }
}
