//! Bind the caller’s recorder for this service.
use super::interface::ManifestServicePort;
use super::service::ManifestService;
use crate::author::concepts::symbol_table::interface::SymbolTableServicePort;
use instrumentation::Instruments;

/// Bind the project recorder and the policy for interning manifest spellings.
pub fn new<I>(
    instruments: I,
    table: impl SymbolTableServicePort + Send + Sync,
) -> impl ManifestServicePort<Kit = I>
where
    I: Instruments,
{
    ManifestService::new(instruments, table)
}
