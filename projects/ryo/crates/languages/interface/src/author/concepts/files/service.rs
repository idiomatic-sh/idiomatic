//! Stateless service implementing `Files` manifest role classification.

use super::interface::Files;
use crate::author::types::{ManifestName, PrimaryFileRole, SourcePath};

/// Stateless unit service for `Files` operations.
#[derive(Clone, Copy, Debug, Default)]
pub struct FilesService;

impl Files for FilesService {
    fn primary_role_from_manifests(
        &self,
        path: SourcePath<'_>,
        mut names: impl Iterator<Item = ManifestName>,
    ) -> PrimaryFileRole {
        let raw = <&str>::from(path);
        let basename = raw.rsplit('/').next().unwrap_or(raw);
        if names.any(|manifest| <&str>::from(manifest) == basename) {
            PrimaryFileRole::Configuration
        } else {
            PrimaryFileRole::Source
        }
    }
}
