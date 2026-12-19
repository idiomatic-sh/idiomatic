//! Implementation of `ManifestsServicePort`.

use super::interface::ManifestsServicePort;
use crate::domain::package_index::constants::MANIFESTS;
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::author::concepts::files::interface::FilesServicePort;
use ryo_language::author::types::ManifestName;
use ryo_language::author::types::PrimaryFileRole;
use ryo_language::author::types::SourcePath;

/// Project manifest recognition bound to the selected worker.
#[derive(Debug)]
pub(super) struct ManifestsService<I, F> {
    /// The kit selected by the provider.
    instruments: I,
    /// Classifier selected by the project root.
    files: F,
}

impl<I: Instruments, F: FilesServicePort> ManifestsService<I, F> {
    /// Bind the project's measurements and the selected manifest file reader.
    pub(super) const fn new(instruments: I, files: F) -> Self {
        Self { instruments, files }
    }
}

impl<I: Instruments, F: FilesServicePort> ManifestsServicePort for ManifestsService<I, F> {
    fn names(&self) -> &'static [ManifestName] {
        MANIFESTS
    }

    fn primary_role(&self, path: SourcePath<'_>) -> PrimaryFileRole {
        self.instruments.measure(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ManifestsService.primary_role)
            )),
            || {
                self.files
                    .primary_role_from_manifests(path, self.names().iter().copied())
            },
        )
    }
}
