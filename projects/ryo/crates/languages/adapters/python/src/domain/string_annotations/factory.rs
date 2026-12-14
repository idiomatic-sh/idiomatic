//! Bind the worker's string annotations operations.

use super::interface::StringAnnotationsServicePort;
use crate::domain::lexical_facts::interface::LexicalFactsServicePort;
use crate::domain::model_lexical::interface::ModelLexical;
use crate::domain::model_view::interface::BuildModel;
use crate::domain::semantic_syntax::interface::SemanticSyntax;

/// Construct the reader once for all files handled by the worker.
pub(crate) fn new(
    builder: impl BuildModel + Clone + Send + Sync + 'static,
    lexical: impl ModelLexical + Clone + Send + Sync + 'static,
    facts: impl LexicalFactsServicePort + Clone + Send + Sync + 'static,
    syntax: impl SemanticSyntax + Clone + Send + Sync + 'static,
    instruments: impl ryo_language::Instruments,
) -> impl StringAnnotationsServicePort + Clone + Send + Sync + 'static {
    super::service::StringAnnotationsService::new(builder, lexical, facts, syntax, instruments)
}
