//! Storage type for `LinkedProject`.
use crate::project::interface::ProjectUseCase;
use core::fmt::{Debug, Formatter, Result as FmtResult};
use core::marker::PhantomData;
use instrumentation::Instruments;

/// Wraps a language's `ProjectUseCase` and measuring kit as the `ProjectEngine` the engine calls.
pub struct LinkedProject<P, I, D = RegisteredManifest>
where
    P: ProjectUseCase,
    I: Instruments,
{
    /// Static routing plan chosen by the provider composition root.
    pub(super) plan: PhantomData<fn() -> D>,
    /// The crate root borrows this provider alongside the dispatcher's instruments.
    pub(crate) project: P,
    /// Measuring adapter injected at link time.
    pub(crate) dispatcher: ManifestDispatcher<I>,
}

impl<P, I, D> Debug for LinkedProject<P, I, D>
where
    P: ProjectUseCase,
    I: Instruments,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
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
    /// The crate root lends this same kit to the project entry collector.
    pub(crate) instruments: I,
}
