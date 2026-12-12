//! The `manifests` service: the implementation of the concept's interface, with no IO and no ports.

use super::interface::{LinksDemand, Manifests};
use ryo_language::Relation;

/// The `manifests` concept's implementation.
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
