//! Contract for classifying and resolving link targets written inside source files.

use super::types::{ResolvedTarget, TargetReach, WrittenTarget};
use crate::author::types::SourcePath;

/// Classifies external vs. internal targets and resolves relative repository paths.
pub trait TargetsServicePort {
    /// Determines whether `written` points inside the repository or outside it.
    fn reach_of(&self, written: WrittenTarget<'_>) -> TargetReach;

    /// Resolves `written` relative to the file at `located`, preserving queries and fragments.
    fn resolve_target(&self, located: SourcePath<'_>, written: WrittenTarget<'_>)
    -> ResolvedTarget;
}
