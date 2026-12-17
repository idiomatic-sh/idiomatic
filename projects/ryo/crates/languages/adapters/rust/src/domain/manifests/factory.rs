//! Bind Cargo's manifest names to the file classifier selected by the project.

use super::interface::ManifestsServicePort;
use super::service::ManifestsService;
use ryo_language::Instruments;
use ryo_language::author::concepts::files::interface::FilesServicePort;

/// Reuse the same classifier and measuring kit for every project path.
pub(crate) fn new(
    instruments: impl Instruments,
    files: impl FilesServicePort + Send + Sync,
) -> impl ManifestsServicePort + Send + Sync {
    ManifestsService::new(instruments, files)
}
