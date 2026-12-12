//! Statically dispatched manifest reader for one relation and derived model.

use super::types::ManifestPlan;
use crate::connection::concepts::manifest::types::ManifestReader;
use crate::project::interface::ProjectUseCase;

/// A relation's reader supplies its entry point at the declaring item.
/// The registered route keeps the SDK's original reader when no item is selected.
pub trait ManifestRoute<Item, R, D>
where
    R: ryo_relations::RelationsItem,
    ryo_relations::CatalogMembership: From<[R; 0]>,
{
    /// Run the selected reader with the kit supplied by the linked project.
    fn emit<F>(&self, registered: &ManifestReader<R, D>, emit: F)
    where
        F: FnOnce(&ManifestReader<R, D>);
}

/// Require the route selected for each catalog relation to match the owning project.
macro_rules! manifest_routes {
    (
        syntax { $( $syntax:tt )* }
        manifest { $( $variant:ident $module:ident $row:ident $column:ident ; )* }
        engine { $( $engine:tt )* }
    ) => {
        /// A dispatcher implements every route in the selected project's plan.
        pub trait ManifestRoutes<P: ProjectUseCase, D: ManifestPlan<P>>:
            $( ManifestRoute<D::$variant, ryo_relations::$module::$variant, P::Derived> + )* Send + Sync {}
        impl<P, D, T> ManifestRoutes<P, D> for T
        where
            P: ProjectUseCase,
            D: ManifestPlan<P>,
            T: $( ManifestRoute<D::$variant, ryo_relations::$module::$variant, P::Derived> + )* Send + Sync,
        {}
    }
}
ryo_relations::each_relation!(manifest_routes);
