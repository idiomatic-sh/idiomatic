//! Integration proof witnessing every public entry trait of `ryo_engine` and recorded points.

use instrumentation::recording::Recorder;
use ryo_engine::inbound::use_cases::query::errors::QueryError;
use ryo_engine::inbound::use_cases::query::interface::{
    FileLoaderServicePort, QuerySinkServicePort, QueryUseCase,
};
use ryo_engine::inbound::use_cases::query::types::{
    BatchPath, CompileMultiRequest, CompilePackRequest, CompiledMultiPack, CompiledPack,
    FileDelivery, FileHitChunk, FileIndex, LoadedSourceFile, MultiFileReport, MultiFileRequest,
    QueryReport, QueryRequest, StreamQueryReport, StreamQueryRequest,
};
use std::thread;

#[path = "../support/runtime/factory.rs"]
mod runtime;

/// Witness wrapper implementing every public entry trait of `ryo_engine`.
struct Measured<U>(U);

impl<L: FileLoaderServicePort> FileLoaderServicePort for Measured<L> {
    fn load_file(
        &self,
        index: FileIndex,
        path: &BatchPath,
    ) -> Result<LoadedSourceFile, QueryError> {
        self.0.load_file(index, path)
    }
}

impl<S: QuerySinkServicePort> QuerySinkServicePort for Measured<S> {
    fn on_file_chunk(
        &self,
        file_index: FileIndex,
        hits: FileHitChunk<'_>,
    ) -> Result<(), QueryError> {
        self.0.on_file_chunk(file_index, hits)
    }

    fn on_file(&self, delivery: FileDelivery) -> Result<(), QueryError> {
        self.0.on_file(delivery)
    }
}

impl<U: QueryUseCase> QueryUseCase for Measured<U> {
    type Loader = Measured<U::Loader>;
    type Sink = Measured<U::Sink>;

    fn compile(&self, request: CompilePackRequest) -> Result<CompiledPack, QueryError> {
        self.0.compile(request)
    }

    fn compile_multi(&self, request: CompileMultiRequest) -> Result<CompiledMultiPack, QueryError> {
        self.0.compile_multi(request)
    }

    fn query(&self, request: QueryRequest) -> Result<QueryReport, QueryError> {
        self.0.query(request)
    }

    fn query_stream(&self, request: StreamQueryRequest) -> Result<StreamQueryReport, QueryError> {
        self.0.query_stream(request)
    }

    fn query_multi(&self, request: MultiFileRequest) -> Result<MultiFileReport, QueryError> {
        self.0.query_multi(request)
    }
}

#[test]
fn query_entry_records_run_point_and_refuses_empty_batch() {
    let recorder = Recorder::default();
    let workflow = Measured(match runtime::workflow_with(recorder.clone()) {
        Ok(workflow) => workflow,
        Err(err) => panic!("workflow setup failed: {err}"),
    });
    let pack = match runtime::compile_stub_pack(&workflow) {
        Ok(pack) => pack,
        Err(err) => panic!("compile_stub_pack failed: {err}"),
    };
    let report = match workflow.query(runtime::profiled_request(pack.clone())) {
        Ok(report) => report,
        Err(err) => panic!("profiled batch failed: {err}"),
    };
    assert_eq!(report.files.len(), 1);
    assert_eq!(
        workflow.query(runtime::empty_request(pack)),
        Err(QueryError::EmptyFiles)
    );

    let snapshot = match recorder.snapshot() {
        Ok(snapshot) => snapshot,
        Err(err) => panic!("recorder snapshot failed: {err:?}"),
    };
    let points = &snapshot.threads[&thread::current().id()].points;
    assert_eq!(points["query.run"].calls, 2);
}
