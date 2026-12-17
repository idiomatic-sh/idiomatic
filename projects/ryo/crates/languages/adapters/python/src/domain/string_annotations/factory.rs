//! Bind the worker's string annotations operations.
use super::interface::StringAnnotationsServicePort;
use super::service::StringAnnotationsService;
use crate::domain::lexical_facts::interface::LexicalFactsServicePort;
use crate::domain::model_lexical::interface::ModelLexicalServicePort;
use crate::domain::model_view::interface::ModelViewServicePort;
use crate::domain::semantic_syntax::interface::SemanticSyntaxServicePort;
use ryo_language::Instruments;
use std::sync::Arc;

/// Construct the reader once for all files handled by the worker.
pub(crate) fn new(
    builder: impl ModelViewServicePort + Send + Sync + 'static,
    lexical: impl ModelLexicalServicePort + Send + Sync + 'static,
    facts: Arc<impl LexicalFactsServicePort + Send + Sync + 'static>,
    syntax: impl SemanticSyntaxServicePort + Send + Sync + 'static,
    instruments: impl Instruments,
) -> impl StringAnnotationsServicePort + Send + Sync + 'static {
    StringAnnotationsService::new(builder, lexical, facts, syntax, instruments)
}
