//! Bind caller-selected dependencies behind the component contract.
use super::interface::ProgramTextServicePort;

use super::service::ProgramTextService;
use crate::program::interface::ProgramServicePort;
use crate::program_line::interface::ProgramLineServicePort;
use crate::query_tokens::schema::QueryCursor;
use crate::query_tokens::types::GrammarFault;
use instrumentation::Instruments;
/// Bind the selected collaborators for all requests.
#[must_use = "use this service to process queries"]
pub fn new(
    lines: impl for<'i> ProgramLineServicePort<QueryCursor<'i>, GrammarFault>,
    identities: impl ProgramServicePort,
    instruments: impl Instruments,
) -> impl ProgramTextServicePort {
    ProgramTextService::new(lines, identities, instruments)
}
