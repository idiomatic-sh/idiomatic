//! Install the caller's collaborators once, before processing any requests.
use super::{interface::AssemblyServicePort, service::AssemblyService};
use crate::load::concepts::admission::interface::AdmissionServicePort;
use instrumentation::Instruments;
use ryo_operators::Prepare;
use ryo_plan::lower::interface::LowerServicePort;
use ryo_relations::terms::interface::Terms;
use ryo_symbols::intern::interface::InternServicePort;

/// Bind the collaborators and recorder selected by the loader.
pub(crate) fn new<I>(
    lower: impl LowerServicePort,
    prepare: impl Prepare + Send,
    terms: impl Terms + Send + Sync,
    dictionaries: impl InternServicePort<Instruments = I>,
    admission: impl AdmissionServicePort,
    instruments: I,
) -> impl AssemblyServicePort
where
    I: Instruments,
{
    AssemblyService::new(lower, prepare, terms, dictionaries, admission, instruments)
}
