//! Implementation of `Manifests` for TypeScript project demand classification.

use super::interface::{LinksDemand, Manifests};
use ryo_language::Relation;

/// Stateless service implementing `Manifests`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ManifestsService;

impl Manifests for ManifestsService {
    fn links_demand(&self, wanted: &[Relation]) -> LinksDemand {
        if wanted
            .iter()
            .any(|each| matches!(each, Relation::SourceDependency | Relation::AnalyzedSource))
        {
            LinksDemand::Needed
        } else {
            LinksDemand::Unneeded
        }
    }
}
