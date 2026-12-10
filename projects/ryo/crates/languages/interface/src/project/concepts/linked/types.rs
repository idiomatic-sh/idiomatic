//! Storage type for `LinkedProject`.

use crate::project::interface::ProjectUseCase;
use core::fmt;
use instrumentation::Instruments;

/// Wraps a language's `ProjectUseCase` and measuring kit as the `ProjectEngine` the engine calls.
pub struct LinkedProject<P, I>
where
    P: ProjectUseCase,
    I: Instruments,
{
    /// Underlying language project use case.
    pub(super) project: P,
    /// Measuring adapter injected at link time.
    pub(super) instruments: I,
}

impl<P, I> fmt::Debug for LinkedProject<P, I>
where
    P: ProjectUseCase,
    I: Instruments,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(core::any::type_name::<Self>())
            .finish_non_exhaustive()
    }
}
