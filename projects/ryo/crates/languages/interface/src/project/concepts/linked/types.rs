//! Manifest plans and dispatch state.

use crate::project::interface::ProjectUseCase;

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
        pub trait ManifestPlan<P: ProjectUseCase>: Send + Sync {
            $(
                #[doc = stringify!($module)]
                type $variant;
            )*
        }
    }
}

ryo_relations::each_relation!(manifest_plan);

/// All manifest readers in a linked project share the kit chosen at construction.
#[derive(Debug)]
pub struct ManifestDispatcher<I> {
    /// Injected by the connection root.
    pub(super) instruments: I,
}
