//! Bind the selected catalog, vocabularies and statement sessions.
use super::interface::TypingServicePort;
use super::service::TypingService;
use crate::typing_sessions::interface::TypingSessionsServicePort;
use instrumentation::Instruments;
use ryo_relations::catalog::interface::CatalogServicePort;
use ryo_relations::description::interface::DescriptionServicePort;
use ryo_relations::terms::interface::TermsServicePort;

/// Build the checker with caller-selected query preparation and session dependencies.
pub(crate) fn new(
    catalog: impl CatalogServicePort + Send + Sync,
    description: impl DescriptionServicePort + Send + Sync,
    terms: impl TermsServicePort + Send + Sync,
    sessions: impl TypingSessionsServicePort,
    instruments: impl Instruments,
) -> impl TypingServicePort {
    TypingService::new(catalog, description, terms, sessions, instruments)
}
