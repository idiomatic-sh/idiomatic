//! Implementation of `Manifests` for Go project demand classification.

use super::interface::Manifests;
use super::types::LinksDemand;
use crate::domain::modules::constants::MANIFESTS;
use ryo_language::{ManifestName, Relation};

/// Select project phases with the instruments chosen at provider composition.
#[derive(Debug)]
pub(crate) struct ManifestsService<I> {
    /// The same worker kit used by the project resolver.
    instruments: I,
}

impl<I: ryo_language::Instruments> ManifestsService<I> {
    /// Bind link demand classification to this provider.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: ryo_language::Instruments> Manifests for ManifestsService<I> {
    fn names(&self) -> &'static [ManifestName] {
        MANIFESTS
    }

    fn links_demand(&self, wanted: &[Relation]) -> LinksDemand {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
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
