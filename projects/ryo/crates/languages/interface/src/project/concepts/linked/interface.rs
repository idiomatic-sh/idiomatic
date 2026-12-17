//! Statically dispatched manifest reader for one relation and derived model.
use super::types::ManifestPlan;
use crate::connection::concepts::manifest::types::ManifestReader;
use crate::project::interface::ProjectUseCase;
use ryo_relations::cells::interface::RelationsItem;
use ryo_relations::catalog::types::CatalogMembership;
use ryo_relations::rows::interface::RowsServicePort as Rows;

/// A relation's reader supplies its entry point at the declaring item.
/// The registered route keeps the SDK's original reader when no item is selected.
pub trait ManifestRoute<Item, R, D, I>
where
    R: RelationsItem,
    CatalogMembership: From<[R; 0]>,
{
    /// Run the selected reader with the kit supplied by the linked project.
    fn emit<Out, F>(&self, registered: &ManifestReader<R, D, I, Out>, emit: F)
    where
        Out: Rows<R::Row>,
        F: FnOnce(&ManifestReader<R, D, I, Out>);
}

/// Require the route selected for each catalog relation to match the owning project.
macro_rules! manifest_routes {
    (
        syntax { $( $syntax:tt )* }
        manifest { $( $variant:ident $module:ident $row:ident $column:ident ; )* }
        engine { $( $engine:tt )* }
    ) => {
        /// A dispatcher implements every route in the selected project's plan.
        pub trait ManifestRoutes<P: ProjectUseCase, D: ManifestPlan<P>, I>:
            $( ManifestRoute<D::$variant, ryo_relations::catalog::schema::$variant, P::Derived, I> + )* Send + Sync {}
        impl<P, D, I, T> ManifestRoutes<P, D, I> for T
        where
            P: ProjectUseCase,
            D: ManifestPlan<P>,
            T: $( ManifestRoute<D::$variant, ryo_relations::catalog::schema::$variant, P::Derived, I> + )* Send + Sync,
        {}
    }
}
ryo_relations::each_relation!(manifest_routes);
