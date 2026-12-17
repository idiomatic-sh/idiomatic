//! A static declaration selects either the registered reader or a measured item.
use crate::connection::concepts::manifest::types::ManifestReader;
use crate::connection::concepts::project_rows::types::ProjectFileRows;
use crate::project::concepts::provider::interface::ProviderServicePort as ProjectUseCase;
use ryo_relations::catalog::types::CatalogMembership;
use ryo_relations::cells::interface::RelationsItem;
use ryo_relations::rows::interface::RowsServicePort as Rows;

/// A statically declared alternative to the provider's registered route.
pub trait ManifestRoute<R: RelationsItem, D, I>
where
    CatalogMembership: From<[R; 0]>,
    ProjectFileRows: Rows<R::Row>,
{
    /// Optional measured reader and its declaration point.
    const READER: Option<(&'static str, ManifestReader<R, D, I>)>;
}

/// Use the existing registered reader for a project or an individual relation.
#[derive(Clone, Copy, Debug)]
pub struct RegisteredManifest;

/// Require every catalog route to accept the owning project's derived model.
macro_rules! manifest_plan {
    (
        syntax { $( $syntax:tt )* }
        manifest { $( $variant:ident $module:ident $row:ident $column:ident ; )* }
        engine { $( $engine:tt )* }
    ) => {
        /// A statically checked routing plan for one project implementation.
        pub trait ManifestPlan<P: ProjectUseCase,I>: Send + Sync {
            $(
                #[doc = stringify!($module)]
                type $variant:ManifestRoute<ryo_relations::catalog::schema::$variant,P::Derived,I>;
            )*
        }
        impl<P:ProjectUseCase,I,D:ManifestPlan<P,I>> ManifestPlan<P,I> for core::marker::PhantomData<D>{
            $(type $variant=D::$variant;)*
        }
    }
}

ryo_relations::each_relation!(manifest_plan);
