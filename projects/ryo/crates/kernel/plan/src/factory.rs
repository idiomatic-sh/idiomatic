//! Bind the selected catalog, vocabularies and statement sessions.
use crate::typing::interface::TypingServicePort;

use crate::typing_sessions::interface::TypingSessionsServicePort;
use instrumentation::Instruments;
use ryo_relations::catalog::interface::CatalogServicePort;
use ryo_relations::description::interface::DescriptionServicePort;
use ryo_relations::terms::interface::TermsServicePort;

/// Build the checker with caller-selected query preparation and session dependencies.
pub fn new(
    catalog: impl CatalogServicePort + Send + Sync,
    description: impl DescriptionServicePort + Send + Sync,
    terms: impl TermsServicePort + Send + Sync,
    sessions: impl TypingSessionsServicePort,
    instruments: impl Instruments,
) -> impl TypingServicePort {
    crate::typing::factory::new(catalog, description, terms, sessions, instruments)
}
