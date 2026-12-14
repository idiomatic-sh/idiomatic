//! Implementation of `ManifestsServicePort` for TypeScript project demand classification.

use super::interface::{LinksDemand, ManifestsServicePort};
use crate::domain::packages::{interface::CombineDeclarationsServicePort, types::Declared};
use ryo_language::Relation;

/// Select project phases with the instruments chosen at provider composition.
#[derive(Clone, Debug)]
pub(super) struct ManifestsService<I> {
    /// The same worker kit used by the project resolver.
    instruments: I,
}

impl<I: ryo_language::Instruments> ManifestsService<I> {
    /// Bind link demand classification to this provider.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: ryo_language::Instruments> ManifestsServicePort for ManifestsService<I> {
    type Instruments = I;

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

impl<I: ryo_language::Instruments> CombineDeclarationsServicePort for ManifestsService<I> {
    fn combined(&self, mut left: Declared, right: Declared) -> Declared {
        left.name = left.name.or(right.name);
        left.members.extend(right.members);
        left.members.sort();
        left.members.dedup();
        left.requirements.extend(right.requirements);
        left.references.extend(right.references);
        left.catalogs.default.0.extend(right.catalogs.default.0);
        left.catalogs.named.extend(right.catalogs.named);
        left.base_url = left.base_url.or(right.base_url);
        left.aliases.extend(right.aliases);
        left.extends.extend(right.extends);
        left.overrides.extend(right.overrides);
        left
    }
}
