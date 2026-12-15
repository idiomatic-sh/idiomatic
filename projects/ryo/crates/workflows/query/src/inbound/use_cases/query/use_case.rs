//! Execute batches through the caller-supplied pipeline.

use super::errors::QueryError;
use super::interface::QueryUseCase;
use super::types::{QueryUseCaseOutcome, QueryUseCasePoint};
use crate::application::pipeline::interface::PipelineServicePort;
use crate::application::pipeline::types::{CorpusQueryRequest, QueryReport};
use instrumentation::{Instruments, OutcomeName, PointName};

/// Query execution and measurement at the use-case boundary.
pub(super) struct QueryUseCaseImpl<P, I> {
    /// Pipeline shared across batches.
    pub(super) pipeline: P,
    /// Caller-selected recorder.
    pub(super) instruments: I,
}

impl<P: PipelineServicePort, I: Instruments> QueryUseCase for QueryUseCaseImpl<P, I> {
    fn query(&self, requests: Vec<CorpusQueryRequest>) -> Vec<Result<QueryReport, QueryError>> {
        let point = PointName::from(QueryUseCasePoint::Call);
        let start = self.instruments.enter(point);
        let answers = self
            .pipeline
            .execute(requests)
            .into_iter()
            .map(|result| result.map_err(QueryError::from))
            .collect();
        self.instruments
            .outcome(point, OutcomeName::from(QueryUseCaseOutcome::Completed));
        self.instruments.leave(start, &[]);
        answers
    }
}
