//! The `manifests` service: the implementation of the concept's interface, with no IO and no ports.

use super::interface::{LinksDemand, ManifestsServicePort};
use ryo_language::Relation;

/// The `manifests` concept's implementation.
#[derive(Clone, Debug)]
pub(super) struct ManifestsService<I> {
    /// Kit chosen at project construction.
    instruments: I,
}

impl<I: ryo_language::Instruments> ManifestsService<I> {
    /// Bind the kit selected by the project composition root.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: ryo_language::Instruments> ManifestsServicePort for ManifestsService<I> {
    fn links_demand(&self, wanted: &[Relation]) -> LinksDemand {
        let mark = self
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
        self.instruments.leave(mark, &[]);
        demand
    }
}
