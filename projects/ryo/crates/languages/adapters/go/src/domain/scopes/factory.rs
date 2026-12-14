//! Bind the worker's scopes reader.

use super::interface::ScopesServicePort;

/// Measure scope rows with the same worker that locates enclosing scopes.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
) -> impl ScopesServicePort + super::interface::WriteScopes + Clone + Send + Sync + 'static {
    super::service::ScopesService::new(instruments)
}
