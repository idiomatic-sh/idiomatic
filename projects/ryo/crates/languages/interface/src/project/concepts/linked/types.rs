//! Storage type for `LinkedProject`.

use crate::project::interface::ProjectUseCase;
use core::fmt;
use instrumentation::Instruments;

/// Wraps a language's `ProjectUseCase` and measuring kit as the `ProjectEngine` the engine calls.
pub struct LinkedProject<P, I, D = RegisteredManifest>
where
    P: ProjectUseCase,
    I: Instruments,
{
    /// Static routing plan chosen by the provider composition root.
    pub(super) plan: core::marker::PhantomData<fn() -> D>,
    /// Underlying language project use case.
    pub(super) project: P,
    /// Worker shared by every selected manifest item across project requests.
    pub(super) worker: P::Worker<I>,
    /// Measuring adapter injected at link time.
    pub(super) dispatcher: ManifestDispatcher<I>,
}

impl<P, I, D> fmt::Debug for LinkedProject<P, I, D>
where
    P: ProjectUseCase,
    I: Instruments,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(core::any::type_name::<Self>())
            .finish_non_exhaustive()
    }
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
