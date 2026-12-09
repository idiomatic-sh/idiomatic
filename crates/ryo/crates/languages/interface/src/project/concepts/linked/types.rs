//! Storage type for `LinkedProject`.

use crate::project::interface::ProjectUseCase;
use core::fmt;
use instrumentation::Instruments;

/// Internal state wrapped by `LinkedProject`.
pub(super) struct LinkedProjectState<P, I>
where
    P: ProjectUseCase,
    I: Instruments,
{
    /// Underlying language project use case.
    pub project: P,
    /// Measuring adapter injected at link time.
    pub instruments: I,
}

/// Wraps a language's `ProjectUseCase` and measuring kit as the `ProjectEngine` the engine calls.
pub struct LinkedProject<P, I>(LinkedProjectState<P, I>)
where
    P: ProjectUseCase,
    I: Instruments;

impl<P, I> From<LinkedProjectState<P, I>> for LinkedProject<P, I>
where
    P: ProjectUseCase,
    I: Instruments,
{
    #[inline]
    fn from(state: LinkedProjectState<P, I>) -> Self {
        Self(state)
    }
}

impl<P, I> AsRef<LinkedProjectState<P, I>> for LinkedProject<P, I>
where
    P: ProjectUseCase,
    I: Instruments,
{
    #[inline]
    fn as_ref(&self) -> &LinkedProjectState<P, I> {
        &self.0
    }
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
