//! The `standard_library` concept's interface.

use super::types::{ModulePath, StandardLibraryMembership, TargetVersion};

/// The `standard_library` concept interface.
pub(crate) trait StandardLibrary {
    /// Whether the first component of an absolute module path is in the selected
    /// Python release's standard library. Platform-specific modules remain members
    /// on every host, matching the language catalog rather than local availability.
    #[must_use = "returns a value that should be used by the caller"]
    fn contains(
        &self,
        target: TargetVersion,
        absolute_module: ModulePath<'_>,
    ) -> StandardLibraryMembership;
}
