//! Implementation of `Manifests` for TypeScript project demand classification.

use super::interface::{LinksDemand, Manifests, RowReaders};
use ryo_language::Relation;

/// Select project phases with the instruments chosen at provider composition.
#[derive(Debug)]
pub(crate) struct ManifestsService<I, R> {
    /// The same worker kit used by the project resolver.
    instruments: I,
    /// Project policies used by all requested manifest projections.
    readers: R,
}

impl<I: ryo_language::Instruments, R: RowReaders> ManifestsService<I, R> {
    /// Bind link demand classification to this provider.
    pub(crate) const fn new(instruments: I, readers: R) -> Self {
        Self {
            instruments,
            readers,
        }
    }
}

impl<I: ryo_language::Instruments, R: RowReaders> Manifests for ManifestsService<I, R> {
    type Readers = R;
    fn readers(&self) -> &Self::Readers {
        &self.readers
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
