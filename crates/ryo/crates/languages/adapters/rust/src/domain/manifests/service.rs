//! Implementation of `Manifests`.

use super::interface::Manifests;
use crate::domain::package_index::constants::MANIFESTS;
use ryo_language::ManifestName;

/// Stateless service implementing `Manifests`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ManifestsService;

impl Manifests for ManifestsService {
    fn names(&self) -> &'static [ManifestName] {
        MANIFESTS
    }
}
