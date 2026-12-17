//! The relation and model declared by a manifest item do not depend on its sink.

use ryo_relations::{catalog::types::CatalogMembership, cells::interface::RelationsItem};

/// Manifest declaration supplied by `reads!` for every concrete item.
pub trait Manifest
where
    CatalogMembership: From<[Self::Relation; 0]>,
{
    /// Catalog relation filled from manifests by this item.
    type Relation: RelationsItem;

    /// Derived project state produced by `ProjectUseCase::resolve`.
    type Derived: Send + Sync + 'static;
}

/// Whether a project request's `wanted` relations intersect this language's supported relations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WantedMatch {
    /// At least one wanted relation is answered by this language.
    Matched,
    /// No wanted relation is answered by this language.
    Unmatched,
}
