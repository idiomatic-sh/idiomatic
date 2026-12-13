//! Implementation of `Manifests`.

use super::interface::Manifests;
use crate::domain::package_index::constants::MANIFESTS;
use ryo_language::{Files, Instruments, ManifestName, PointName, PrimaryFileRole, SourcePath};

/// Project manifest recognition bound to the selected worker.
#[derive(Debug)]
pub(crate) struct ManifestsService<I, F, R> {
    /// The kit selected by the provider.
    instruments: I,
    /// Classifier selected by the project root.
    files: F,
    /// Manifest and file-link row policies.
    readers: R,
}

impl<I: Instruments, F: Files, R: super::interface::RowReaders> ManifestsService<I, F, R> {
    /// Bind the project's measurements and the selected manifest file reader.
    pub(crate) const fn new(instruments: I, files: F, readers: R) -> Self {
        Self {
            instruments,
            files,
            readers,
        }
    }
}

impl<I: Instruments, F: Files, R: super::interface::RowReaders> Manifests
    for ManifestsService<I, F, R>
{
    type Readers = R;
    fn readers(&self) -> &Self::Readers {
        &self.readers
    }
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
