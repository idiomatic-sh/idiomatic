//! Implementation of `Manifests`.

use super::interface::Manifests;
use crate::domain::package_index::constants::MANIFESTS;
use ryo_language::{
    Files as _, FilesService, Instruments, ManifestName, PointName, PrimaryFileRole, SourcePath,
};

/// Project manifest recognition bound to the selected worker.
#[derive(Debug)]
pub(crate) struct ManifestsService<'i, I> {
    /// The kit selected by the provider.
    instruments: &'i I,
}

impl<'i, I> ManifestsService<'i, I> {
    /// Borrow the project reader's instruments.
    pub(crate) const fn new(instruments: &'i I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> Manifests for ManifestsService<'_, I> {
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
                FilesService::new(self.instruments)
                    .primary_role_from_manifests(path, self.names().iter().copied())
            },
        )
    }
}
