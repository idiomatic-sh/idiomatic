//! Implementation of `ManifestsServicePort` for Go project demand classification.

use super::interface::{LinksDemand, ManifestsServicePort};
use crate::domain::modules::constants::MANIFESTS;
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::Relation;
use ryo_language::author::types::ManifestName;
/// Select project phases with the instruments chosen at provider composition.
#[derive(Debug)]
pub(super) struct ManifestsService<I> {
    /// The same worker kit used by the project resolver.
    instruments: I,
}

impl<I: Instruments> ManifestsService<I> {
    /// Bind link demand classification to this provider.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> ManifestsServicePort for ManifestsService<I> {
    fn names(&self) -> &'static [ManifestName] {
        MANIFESTS
    }

    fn links_demand(&self, wanted: &[Relation]) -> LinksDemand {
        let start = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(ManifestsService.links_demand)
        )));
        let demand = if wanted
            .iter()
            .any(|each| matches!(each, Relation::SourceDependency | Relation::AnalyzedSource))
        {
            LinksDemand::Needed
        } else {
            LinksDemand::Unneeded
        };
        self.instruments.leave(start, &[]);
        demand
    }
}
