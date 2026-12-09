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
    project: P,
    /// Measuring adapter injected at link time.
    instruments: I,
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

/// Constructs a `LinkedProject` from its project use case and instruments kit.
pub(super) const fn make_linked<P, I>(project: P, instruments: I) -> LinkedProject<P, I>
where
    P: ProjectUseCase,
    I: Instruments,
{
    LinkedProject {
        project,
        instruments,
    }
}

/// Borrows the underlying `ProjectUseCase` from `linked`.
pub(super) const fn project_ref<P, I>(linked: &LinkedProject<P, I>) -> &P
where
    P: ProjectUseCase,
    I: Instruments,
{
    &linked.project
}

/// Borrows the injected instruments kit from `linked`.
pub(super) const fn instruments_ref<P, I>(linked: &LinkedProject<P, I>) -> &I
where
    P: ProjectUseCase,
    I: Instruments,
{
    &linked.instruments
}
