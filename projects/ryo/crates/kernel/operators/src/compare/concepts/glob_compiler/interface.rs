//! Bind the selected compiler to a worker recorder.
use crate::compare::concepts::glob_matching::interface::GlobMatchingServicePort;

/// Select the glob program builder for a single binding session.
pub(crate) trait GlobCompilerServicePort {
    /// Borrow the observer installed at worker construction.
    fn glob_compiler(&self) -> impl GlobMatchingServicePort;
}
