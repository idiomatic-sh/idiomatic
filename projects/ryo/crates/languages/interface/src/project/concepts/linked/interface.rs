//! Statically dispatched manifest reader for one relation and derived model.

use super::types::ManifestPlan;
use crate::connection::concepts::manifest::types::ManifestReader;
use crate::project::interface::ProjectUseCase;

/// Measure a typed reader at the point declared by its item.
pub trait ManifestMeasurement {
    /// Keep the complete reader body in one scope, including empty output.
    #[track_caller]
    fn measure(&self, point: instrumentation::PointName, emit: impl FnOnce());
}

/// A relation's reader supplies its entry point at the declaring item.
/// The registered route keeps the SDK's original reader when no item is selected.
pub trait ManifestRoute<Item, R, D, I>: ManifestMeasurement
where
    R: ryo_relations::RelationsItem,
    ryo_relations::CatalogMembership: From<[R; 0]>,
{
    /// Run the selected reader with the kit supplied by the linked project.
    fn emit<F>(&self, registered: &ManifestReader<R, D, I>, emit: F)
    where
        F: FnOnce(&ManifestReader<R, D, I>);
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
            $( ManifestRoute<D::$variant, ryo_relations::$module::$variant, P::Derived, I> + )* Send + Sync {}
        impl<P, D, I, T> ManifestRoutes<P, D, I> for T
        where
            P: ProjectUseCase,
            D: ManifestPlan<P>,
            T: $( ManifestRoute<D::$variant, ryo_relations::$module::$variant, P::Derived, I> + )* Send + Sync,
        {}
    }
}
ryo_relations::each_relation!(manifest_routes);
