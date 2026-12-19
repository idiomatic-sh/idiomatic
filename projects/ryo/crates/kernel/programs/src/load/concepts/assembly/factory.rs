//! Install the caller's collaborators once, before processing any requests.
use super::{interface::AssemblyServicePort, service::AssemblyService};
use crate::load::concepts::admission::interface::AdmissionServicePort;
use instrumentation::Instruments;
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort;
use ryo_operators::prepare::interface::PrepareServicePort as Prepare;
use ryo_plan::lower::interface::LowerServicePort;
use ryo_relations::terms::interface::TermsServicePort as Terms;
use ryo_symbols::intern::interface::InternServicePort;

/// Bind the collaborators and recorder selected by the loader.
pub fn new<I>(
    lower: impl LowerServicePort,
    logical: impl LogicalProgramServicePort + Send + Sync,
    prepare: impl Prepare + Send,
    terms: impl Terms + Send + Sync,
    dictionaries: impl InternServicePort<Instruments = I>,
    admission: impl AdmissionServicePort,
    instruments: I,
) -> impl AssemblyServicePort
where
    I: Instruments,
{
    AssemblyService::new(
        lower,
        logical,
        prepare,
        terms,
        dictionaries,
        admission,
        instruments,
    )
}
