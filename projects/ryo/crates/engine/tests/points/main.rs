//! Integration proof witnessing every public entry trait of `ryo_engine` and recorded points.

use instrumentation::recording::Recorder;
use ryo_engine::inbound::use_cases::query::errors::QueryError;
use ryo_engine::inbound::use_cases::query::interface::{
    FileLoaderServicePort, LanguageSetServicePort, LanguageWorkersServicePort,
    QuerySinkServicePort, QueryUseCase, StreamTransportServicePort, StreamingEnabledServicePort,
};
use ryo_engine::inbound::use_cases::query::types::{
    BatchPath, BatchReport, BatchRequest, CompilePackRequest, CompiledPack, FileDelivery,
    FileHitChunk, FileIndex, LanguageEvalInput, LanguageEvalOutput, LanguageSpecs,
    LoadedSourceFile, RecordedProfile, StreamQueryReport, StreamQueryRequest, StreamStep,
    StreamTransportAction, StreamTransportReply,
};
use ryo_language::connection::errors::WalkError;
use ryo_operators::direct_match::interface::DirectMatchServicePort;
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

impl<W: LanguageWorkersServicePort> LanguageWorkersServicePort for Measured<W> {
    fn eval_language(
        &mut self,
        input: LanguageEvalInput<'_>,
    ) -> Result<LanguageEvalOutput, WalkError> {
        self.0.eval_language(input)
    }
}

impl<LS: LanguageSetServicePort> LanguageSetServicePort for Measured<LS> {
    fn collect_specs(&self) -> LanguageSpecs {
        self.0.collect_specs()
    }

    fn open_primary(&self) -> Result<impl DirectMatchServicePort + use<LS>, WalkError> {
        self.0.open_primary()
    }

    fn open_workers(&self) -> impl LanguageWorkersServicePort + use<LS> {
        Measured(self.0.open_workers())
    }
}

impl<T: StreamTransportServicePort> StreamTransportServicePort for Measured<T> {
    fn dispatch(
        &self,
        action: StreamTransportAction<'_>,
    ) -> Result<StreamTransportReply, QueryError> {
        self.0.dispatch(action)
    }
}

impl<T: StreamingEnabledServicePort> StreamingEnabledServicePort for Measured<T> {
    type Loader = Measured<T::Loader>;
    type Sink = Measured<T::Sink>;
}

impl<U: QueryUseCase> QueryUseCase for Measured<U> {
    type Languages = Measured<U::Languages>;
    type Transport = U::Transport;

    fn compile(&self, request: CompilePackRequest) -> Result<CompiledPack, QueryError> {
        self.0.compile(request)
    }

    fn query(&self, request: BatchRequest) -> Result<BatchReport, QueryError> {
        self.0.query(request)
    }

    fn query_stream(&self, request: StreamQueryRequest) -> Result<StreamQueryReport, QueryError>
    where
        Self::Transport: StreamingEnabledServicePort,
    {
        self.0.query_stream(request)
    }

    fn open_stream(
        &self,
        request: BatchRequest,
    ) -> Result<impl Iterator<Item = Result<StreamStep, QueryError>> + '_, QueryError> {
        self.0.open_stream(request)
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

#[test]
fn shared_root_anchor_dispatches_scale_linearly_with_rule_count() {
    let small_rules = 5_usize;
    let large_rules = 20_usize;
    let file_count = 10_usize;

    let workflow = Measured(match runtime::workflow_with(Recorder::default()) {
        Ok(workflow) => workflow,
        Err(err) => panic!("workflow setup failed: {err}"),
    });
    let small_pack = match runtime::compile_shared_root_pack(&workflow, small_rules) {
        Ok(pack) => pack,
        Err(err) => panic!("compile small pack failed: {err}"),
    };
    let large_pack = match runtime::compile_shared_root_pack(&workflow, large_rules) {
        Ok(pack) => pack,
        Err(err) => panic!("compile large pack failed: {err}"),
    };

    let small_report =
        match workflow.query(runtime::multi_file_profiled_request(small_pack, file_count)) {
            Ok(report) => report,
            Err(err) => panic!("small batch failed: {err}"),
        };
    let large_report =
        match workflow.query(runtime::multi_file_profiled_request(large_pack, file_count)) {
            Ok(report) => report,
            Err(err) => panic!("large batch failed: {err}"),
        };

    let small_hits: usize = small_report.files.iter().map(|file| file.hits.len()).sum();
    let large_hits: usize = large_report.files.iter().map(|file| file.hits.len()).sum();
    assert_eq!(small_hits, file_count * small_rules);
    assert_eq!(large_hits, file_count * large_rules);

    let small_profile = match small_report.profile {
        RecordedProfile::Recorded(profile) => profile,
        RecordedProfile::Off => panic!("expected recorded profile for small pack"),
    };
    let large_profile = match large_report.profile {
        RecordedProfile::Recorded(profile) => profile,
        RecordedProfile::Off => panic!("expected recorded profile for large pack"),
    };

    assert_eq!(small_profile.nodes_visited.0, file_count);
    assert_eq!(small_profile.nodes_visited, large_profile.nodes_visited);
    assert_eq!(small_profile.anchor_dispatches.0, file_count * small_rules);
    assert_eq!(
        large_profile.anchor_dispatches.0,
        small_profile.anchor_dispatches.0 * (large_rules / small_rules)
    );
}
