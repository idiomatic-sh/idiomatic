//! `query run` SDK entry validating wire inputs before delegating to the injected `QueryUseCase`.

use super::errors::RunError;
use super::interface::{FileLoaderServicePort, QuerySinkServicePort, RunEntryServicePort};
use super::schemas;
use super::types::{
    BuiltMultiQueryPackSpec, BuiltQueryPackSpec, CompiledMultiFileQuery, CompiledQuery,
    MultiFilePackSpec, MultiFileRunReport, MultiFileRunRequest, QueryPackSpec, RunReport,
    RunRequest, SdkRunPoint, StreamRunReport, StreamRunRequest,
};
use instrumentation::{Instruments, PointName};
use ryo_engine::inbound::use_cases::query::interface::QueryUseCase;

/// SDK boundary adapter validating wire inputs before delegating to `QueryUseCase`.
#[derive(Debug)]
pub(super) struct RunEntryService<U, I> {
    /// Injected batch query workflow.
    operation: U,
    /// Instrumentation recorder bound at the SDK edge.
    instruments: I,
}

impl<U, I> RunEntryService<U, I>
where
    U: QueryUseCase,
    U::Loader: FileLoaderServicePort,
    U::Sink: QuerySinkServicePort,
    I: Instruments,
{
    /// Bind the caller-selected query workflow and measurement instruments.
    pub(super) const fn new(operation: U, instruments: I) -> Self {
        Self {
            operation,
            instruments,
        }
    }
}

impl<U, I> RunEntryServicePort for RunEntryService<U, I>
where
    U: QueryUseCase,
    U::Loader: FileLoaderServicePort,
    U::Sink: QuerySinkServicePort,
    I: Instruments,
{
    type Loader = U::Loader;
    type Sink = U::Sink;

    fn compile(&self, spec: QueryPackSpec) -> Result<CompiledQuery, RunError> {
        let core_req = schemas::read_compile_pack(spec)?;
        let pack = self
            .operation
            .compile(core_req)
            .map_err(schemas::map_query_error)?;
        Ok(schemas::write_compiled_query(pack))
    }

    fn compile_queries(&self, spec: BuiltQueryPackSpec) -> Result<CompiledQuery, RunError> {
        let core_req = schemas::read_compile_built_pack(spec)?;
        let pack = self
            .operation
            .compile(core_req)
            .map_err(schemas::map_query_error)?;
        Ok(schemas::write_compiled_query(pack))
    }

    fn compile_multi(&self, spec: MultiFilePackSpec) -> Result<CompiledMultiFileQuery, RunError> {
        let core_req = schemas::read_compile_multi(spec)?;
        let pack = self
            .operation
            .compile_multi(core_req)
            .map_err(schemas::map_query_error)?;
        Ok(schemas::write_compiled_multi(pack))
    }

    fn compile_multi_queries(
        &self,
        spec: BuiltMultiQueryPackSpec,
    ) -> Result<CompiledMultiFileQuery, RunError> {
        let core_req = schemas::read_compile_built_multi(spec)?;
        let pack = self
            .operation
            .compile_multi(core_req)
            .map_err(schemas::map_query_error)?;
        Ok(schemas::write_compiled_multi(pack))
    }

    fn run(&self, request: RunRequest) -> Result<RunReport, RunError> {
        self.instruments
            .measure(PointName::from(SdkRunPoint::Run), || {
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
            })
    }

    fn run_stream(&self, request: StreamRunRequest) -> Result<StreamRunReport, RunError> {
        let core_request = schemas::read_stream(request)?;
        let report = self
            .operation
            .query_stream(core_request)
            .map_err(schemas::map_query_error)?;
        tracing::debug!(
            live = report.live_file_indices.len(),
            replayed = report.replayed_file_indices.len(),
            rejected = report.stats.files_rejected.0
        );
        Ok(schemas::write_stream_report(report))
    }

    fn run_multi(&self, request: MultiFileRunRequest) -> Result<MultiFileRunReport, RunError> {
        let core_request = schemas::read_multi_file(request)?;
        let report = self
            .operation
            .query_multi(core_request)
            .map_err(schemas::map_query_error)?;
        tracing::debug!(
            files = report.files.len(),
            rejected = report.rejected_files.len(),
            compare_hits = report.compare_hits.len()
        );
        Ok(schemas::write_multi_report(report))
    }
}
