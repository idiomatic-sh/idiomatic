//! Bind caller-selected dependencies behind the component contract.
use super::interface::RyoQlSyntaxServicePort;
use super::service::RyoQlSyntaxService;
use crate::program_text::interface::ProgramTextServicePort;
use instrumentation::Instruments;
/// Bind the selected collaborators for all requests.
#[must_use = "use this service to process queries"]
pub fn new(
    documents: impl ProgramTextServicePort,
    instruments: impl Instruments,
) -> impl RyoQlSyntaxServicePort {
    RyoQlSyntaxService::new(documents, instruments)
}
