//! Worker-bound service implementing `FilesServicePort` manifest role classification.

use super::interface::FilesServicePort;
use crate::author::types::{ManifestName, PrimaryFileRole, SourcePath};
use crate::project::interface::WorkerRoles;
use instrumentation::{Instruments, PointName};

/// File classification on the project worker.
#[derive(Debug)]
pub(super) struct FilesService<I: Instruments> {
    /// The worker supplied by the linked project.
    instruments: I,
}

impl<I: Instruments> FilesService<I> {
    /// Bind the instruments selected by the composition root.
    #[must_use = "use the bound classifier"]
    pub(super) fn new(instruments: I) -> Self {
        instruments.clone().measure_leaf(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(FilesService.new)
            )),
            || Self { instruments },
        )
    }
}

impl<I: Instruments> WorkerRoles for FilesService<I> {}

impl<I: Instruments> FilesServicePort for FilesService<I> {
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
