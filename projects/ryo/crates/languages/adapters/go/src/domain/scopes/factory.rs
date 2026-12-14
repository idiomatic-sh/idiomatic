//! Bind the worker's scopes reader.

use super::interface::ScopesServicePort;

/// Measure scope rows with the same worker that locates enclosing scopes.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
) -> impl ScopesServicePort + Clone + Send + Sync {
    super::service::ScopesService::new(instruments)
}
