//! Construct the module naming policy.
use super::interface::ModuleContextServicePort;
use super::service::ModuleContextService;
use ryo_language::Instruments;

/// Resolve source names and package boundaries for a project.
pub(crate) fn new(instruments: impl Instruments) -> impl ModuleContextServicePort + Send + Sync {
    ModuleContextService::new(instruments)
}
