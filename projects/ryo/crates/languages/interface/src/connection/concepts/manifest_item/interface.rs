//! Static manifest reader contracts specialized to the worker and sink.
use crate::connection::concepts::manifest::interface::ManifestReader;
use crate::connection::concepts::manifest::types::ManifestSelection;
use crate::connection::concepts::project_rows::types::ProjectFileRows;
use ryo_relations::catalog::types::CatalogMembership;
use ryo_relations::cells::interface::RelationsItem;
use ryo_relations::rows::interface::RowsServicePort as Rows;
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

/// A statically declared alternative to the provider's registered route.
pub trait ManifestRoute<R: RelationsItem, D, I>
where
    CatalogMembership: From<[R; 0]>,
    ProjectFileRows: Rows<R::Row>,
{
    /// A declared reader owns its measurement at the provider's declaration site.
    const ROUTE: ManifestSelection<ManifestReader<R, D, I>>;
}

/// Collection-member item implemented by `reads!` for a manifest relation.
pub trait ManifestItemServicePort<Worker, Out = ProjectFileRows>:
    Manifest + ManifestRoute<Self::Relation, Self::Derived, Worker>
where
    CatalogMembership: From<[Self::Relation; 0]>,
    ProjectFileRows: Rows<<Self::Relation as RelationsItem>::Row>,
    Out: Rows<<Self::Relation as RelationsItem>::Row>,
{
    /// Reader specialized for the selected worker and concrete sink.
    const READER: ManifestReader<Self::Relation, Self::Derived, Worker, Out>;
}
