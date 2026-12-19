//! Bind a scalar matcher for repeated tests in one active file.
use crate::file_resources::interface::FileResourcesServicePort;
use crate::scalar_match::interface::ScalarMatchServicePort;

/// Borrow the selected comparison worker and its file for one scan.
pub trait MatchBindingServicePort {
    /// Select a constructor before borrowing the active file.
    fn matcher<'a, W>(&'a self) -> impl MatcherConstructorServicePort<'a, W>
    where
        W: FileResourcesServicePort + 'a;
}

/// A one-shot constructor that binds a worker to the active file.
pub trait MatcherConstructorServicePort<'a, W: 'a>: FnOnce(&'a mut W) -> Self::Worker {
    /// The worker retains the file borrow for this scan.
    type Worker: ScalarMatchServicePort + 'a;
}

impl<'a, W: 'a, F, T> MatcherConstructorServicePort<'a, W> for F
where
    F: FnOnce(&'a mut W) -> T,
    T: ScalarMatchServicePort + 'a,
{
    type Worker = T;
}
