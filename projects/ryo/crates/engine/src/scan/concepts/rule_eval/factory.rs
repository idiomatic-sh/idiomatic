//! Bind the file provider and operator buffers for one node execution.
use super::interface::RuleEvalServicePort;
use super::service::RuleEvalService;
use crate::answers::interface::AnswersServicePort;
use crate::completeness::interface::CompletenessServicePort;
use crate::scan::concepts::file_inputs::interface::FileInputsServicePort;
use instrumentation::Instruments;
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort as OperatorCatalog;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Select publication, coverage, operator vocabulary, file inputs, and the worker recorder.
pub fn new<S, I>(
    answers: impl AnswersServicePort,
    classifier: impl CompletenessServicePort + Send + Sync,
    operators: impl OperatorCatalog + Send + Sync,
    words: impl FileInputsServicePort + Send + Sync,
    instruments: I,
) -> impl RuleEvalServicePort<S, I> + Send + Sync
where
    S: Tables,
    I: Instruments,
{
    RuleEvalService::new(answers, classifier, operators, words, instruments)
}
