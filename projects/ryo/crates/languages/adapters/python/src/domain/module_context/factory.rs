//! Construct the module naming policy.

/// Resolve source names and package boundaries for a project.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
) -> impl super::interface::ModuleContextServicePort + Send + Sync {
    super::service::ModuleContextService::new(instruments)
}
