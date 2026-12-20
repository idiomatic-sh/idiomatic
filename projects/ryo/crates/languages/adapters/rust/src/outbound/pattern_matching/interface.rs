//! What the `pattern_matching` port asks of the outside: whether a path matches a pattern a manifest writes.

use super::errors::PatternMatchingError;
use super::types::PatternMatches;
use crate::domain::paths::types::EntryName;
use crate::domain::paths::types::Matching;
use crate::domain::rust_targets::types::Pattern;

/// What every `pattern_matching` adapter implements.
pub(crate) trait PatternMatchingOutboundPort: Send + Sync {
    /// Whether `text`, a path, matches `pattern`, where `*` and `?` and `[..]` stand for part of one segment of the path and
    /// never for a `/`.
    ///
    /// # Errors
    ///
    /// `Invalid` when the pattern is not one.
    fn matches(
        &self,
        pattern: &Pattern,
        text: &EntryName,
    ) -> Result<Matching, PatternMatchingError>;

    /// Compiles `pattern` once and tests every entry name in `names` against it in order.
    ///
    /// # Errors
    ///
    /// `Invalid` when the pattern is not one.
    fn match_batch(
        &self,
        pattern: &Pattern,
        names: &[&EntryName],
    ) -> Result<PatternMatches, PatternMatchingError>;
}
