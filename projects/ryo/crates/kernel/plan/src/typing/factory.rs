//! Bind the selected catalog, vocabularies and statement sessions.

use super::interface::TypingServicePort;
use crate::typing_sessions::interface::TypingSessionsServicePort;
use ryo_relations::catalog::interface::ResolveCatalog;
use ryo_relations::description::interface::DescribeColumns;
use ryo_relations::terms::interface::Terms;

/// Build the checker with caller-selected query preparation and session dependencies.
pub(crate) fn new(
    catalog: impl ResolveCatalog + Send + Sync,
    description: impl DescribeColumns + Send + Sync,
    terms: impl Terms + Send + Sync,
    sessions: impl TypingSessionsServicePort,
) -> impl TypingServicePort {
    super::service::TypingService::new(catalog, description, terms, sessions)
}
