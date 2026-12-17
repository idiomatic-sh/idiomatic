//! Construct the component behind its contract.
use super::interface::CompileServicePort;
use super::service::CompileService;
use crate::screen::concepts::exact::interface::RelationFactsServicePort;
use crate::screen::concepts::word_patterns::interface::WordPatternsServicePort;
use instrumentation::Instruments;
use ryo_relations::description::interface::DescriptionServicePort as Description;

/// Bind the supplied collaborators to the screening scope.
pub fn new<C, A, Desc, I>(
    patterns: C,
    exact: A,
    description: Desc,
    instruments: I,
) -> impl CompileServicePort<Analysis = A>
where
    C: WordPatternsServicePort,
    A: RelationFactsServicePort + Send + Sync,
    Desc: Description + Send + Sync,
    I: Instruments,
{
    CompileService::new(patterns, exact, description, instruments)
}
