//! Crate-visible factory constructing `QueryUseCaseImpl` and transport/worker port adapters.

use super::errors::QueryError;
use super::interface::{
    FileLoaderServicePort, LanguageSetServicePort, LanguageWorkersServicePort,
    QuerySinkServicePort, QueryUseCase, StreamTransportServicePort, StreamingEnabledServicePort,
};
use super::types::{
    BatchTransportService, LanguageEvalInput, LanguageEvalOutput, ScreeningPolicy,
    StreamTransportAction, StreamTransportReply, StreamTransportService,
};
use super::use_case::QueryUseCaseImpl;
use crate::application::batch::interface::BatchServicePort;
use crate::application::compile::interface::CompileServicePort;
use instrumentation::Instruments;
use ryo_language::connection::errors::WalkError;
use std::marker::PhantomData;

impl<F> LanguageWorkersServicePort for F
where
    F: for<'a> FnMut(LanguageEvalInput<'a>) -> Result<LanguageEvalOutput, WalkError>,
{
    fn eval_language(
        &mut self,
        input: LanguageEvalInput<'_>,
    ) -> Result<LanguageEvalOutput, WalkError> {
        self(input)
    }
}

impl StreamTransportServicePort for BatchTransportService {
    fn dispatch(
        &self,
        action: StreamTransportAction<'_>,
    ) -> Result<StreamTransportReply, QueryError> {
        match action {
            StreamTransportAction::LoadFile { .. } => Err(QueryError::LoaderFailed),
            StreamTransportAction::DeliverChunk { .. } | StreamTransportAction::DeliverFile(_) => {
                Err(QueryError::SinkFailed)
            }
        }
    }
}

impl<L: FileLoaderServicePort, S: QuerySinkServicePort> StreamTransportServicePort
    for StreamTransportService<L, S>
{
    fn dispatch(
        &self,
        action: StreamTransportAction<'_>,
    ) -> Result<StreamTransportReply, QueryError> {
        match action {
            StreamTransportAction::LoadFile { index, path } => self
                .loader
                .load_file(index, path)
                .map(StreamTransportReply::Loaded),
            StreamTransportAction::DeliverChunk { file_index, hits } => self
                .sink
                .on_file_chunk(file_index, hits)
                .map(|()| StreamTransportReply::Delivered),
            StreamTransportAction::DeliverFile(delivery) => self
                .sink
                .on_file(delivery)
                .map(|()| StreamTransportReply::Delivered),
        }
    }
}

impl<L: FileLoaderServicePort, S: QuerySinkServicePort> StreamingEnabledServicePort
    for StreamTransportService<L, S>
{
    type Loader = L;
    type Sink = S;
}

/// Construct a [`QueryUseCase`] from injected compile, batch, and instrumentation services.
pub(crate) fn new<LS, C, B, T, I>(
    languages: PhantomData<LS>,
    compile: C,
    batch: B,
    screening: ScreeningPolicy,
    instruments: I,
) -> impl QueryUseCase<Languages = LS, Transport = T>
where
    LS: LanguageSetServicePort,
    C: CompileServicePort + Send + Sync,
    B: BatchServicePort + Send + Sync,
    T: StreamTransportServicePort,
    I: Instruments + Send + Sync,
{
    QueryUseCaseImpl::<LS, C, B, T, I>::new(languages, compile, batch, screening, instruments)
}
