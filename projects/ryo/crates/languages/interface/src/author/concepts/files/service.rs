//! Worker-bound service implementing `Files` manifest role classification.

use super::interface::Files;
use crate::author::types::{ManifestName, PrimaryFileRole, SourcePath};
use instrumentation::{Instruments, PointName};

/// File classification on the project worker.
#[derive(Debug)]
pub struct FilesService<'i, I: Instruments> {
    /// The worker supplied by the linked project.
    instruments: &'i I,
}

impl<'i, I: Instruments> FilesService<'i, I> {
    /// Borrow the instruments selected by the composition root.
    #[must_use = "use the bound classifier"]
    pub const fn new(instruments: &'i I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> Files for FilesService<'_, I> {
    fn primary_role_from_manifests(
        &self,
        path: SourcePath<'_>,
        mut names: impl Iterator<Item = ManifestName>,
    ) -> PrimaryFileRole {
        let start = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(FilesService.primary_role_from_manifests)
        )));
        let raw = <&str>::from(path);
        let basename = raw.rsplit('/').next().unwrap_or(raw);
        let role = if names.any(|manifest| <&str>::from(manifest) == basename) {
            PrimaryFileRole::Configuration
        } else {
            PrimaryFileRole::Source
        };
        self.instruments.leave(start, &[]);
        role
    }
}
