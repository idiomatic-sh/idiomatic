//! Build a comparison program from literal glob alternatives.
use crate::compare::concepts::glob_pattern::types::{GlobText, TextGlobProgram};

/// Compile exact regex alternatives and retain interpreted patterns.
pub(crate) trait GlobMatchingServicePort {
    /// Prepare a single matcher for the supplied alternatives.
    fn compile_globs<'a>(
        &self,
        patterns: impl IntoIterator<Item = GlobText<'a>>,
    ) -> TextGlobProgram;
}
