//! Construct the component behind its contract.
use super::interface::CompileServicePort;
use super::service::CompileService;
use crate::screen::concepts::exact::interface::RelationFactsServicePort;
use crate::screen::concepts::patterns::interface::PatternsServicePort;
use instrumentation::Instruments;
use ryo_relations::description::interface::Description;

/// Bind the supplied collaborators to the screening scope.
pub(crate) fn new<C, A, Desc, I>(
    patterns: C,
    exact: A,
    description: Desc,
    instruments: I,
) -> impl CompileServicePort<Analysis = A>
where
    C: PatternsServicePort,
    A: RelationFactsServicePort + Send + Sync,
    Desc: Description + Send + Sync,
    I: Instruments,
{
    CompileService::new(patterns, exact, description, instruments)
}
