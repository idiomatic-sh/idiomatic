//! What the `path_globs` outbound port promises to the query workflow.

use super::errors::PathGlobsError;
use super::types::Glob;
use crate::outbound::corpus::types::ListedNumber;
use ryo_language::FilePath;

/// Compiles, validates, and evaluates path glob filters against sorted repository path slices.
pub trait PathGlobsPort: Send + Sync {
    /// Compiled representation of a glob list retained across selections.
    type Compiled: Send + Sync + 'static;

    /// Compiles a slice of validated globs into a reusable matcher.
    ///
    /// # Errors
    ///
    /// Returns [`PathGlobsError::BadGlob`] if a pattern cannot be compiled.
    fn compile(&self, globs: &[Glob]) -> Result<Self::Compiled, PathGlobsError>;

    /// Validates one glob without building a compiled set.
    ///
    /// # Errors
    ///
    /// Returns [`PathGlobsError::BadGlob`] if the pattern is invalid.
    fn parse(&self, glob: &Glob) -> Result<(), PathGlobsError>;

    /// Clears `out` and writes the ascending [`ListedNumber`] indices of sorted `paths` that
    /// match every compiled filter in `includes` (empty include set matches all) and do not match
    /// `exclude` (empty exclude set matches none).
    fn select(
        &self,
        paths: &[FilePath],
        includes: &[&Self::Compiled],
        exclude: &Self::Compiled,
        out: &mut Vec<ListedNumber>,
    );
}
