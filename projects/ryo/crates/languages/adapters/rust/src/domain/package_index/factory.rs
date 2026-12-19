//! Construct the component behind its contract.
use super::interface::PackageIndexServicePort;
use super::service::PackageIndexService;
use crate::domain::paths::interface::PathsServicePort;
use crate::domain::rust_targets::interface::BatchServicePort;
use ryo_language::Instruments;

/// Bind the caller's policies and recorder to the project worker.
#[must_use = "creates the project worker"]
pub(crate) fn new(
    paths: impl PathsServicePort + Send + Sync,
    targets: impl BatchServicePort + Send + Sync,
    instruments: impl Instruments,
) -> impl PackageIndexServicePort + Send + Sync {
    PackageIndexService::new(paths, targets, instruments)
}
