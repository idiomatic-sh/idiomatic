//! The relation and model declared by a manifest item do not depend on its sink.

use ryo_relations::{catalog::interface::RelationsItem, catalog::types::CatalogMembership};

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
