//! Pure membership against the selected language release, not the host interpreter.

use super::constants;
use super::interface::StandardLibrary;
use super::types::{ModulePath, StandardLibraryMembership, TargetVersion};

/// The `standard_library` concept's implementation.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct StandardLibraryService;

impl StandardLibrary for StandardLibraryService {
    fn contains(
        &self,
        target: TargetVersion,
        absolute_module: ModulePath<'_>,
    ) -> StandardLibraryMembership {
        let Some(root) = absolute_module.0.split('.').next() else {
            return StandardLibraryMembership::Other;
        };
        if root.is_empty() {
            return StandardLibraryMembership::Other;
        }
        let versioned: &[&str] = match (target.major.0, target.minor.0) {
            (3, 10) => constants::PY3_10,
            (3, 11) => constants::PY3_11,
            (3, 12) => constants::PY3_12,
            (3, 13) => constants::PY3_13,
            (3, 14) => constants::PY3_14,
            (3, 15) => constants::PY3_15,
            _ => return StandardLibraryMembership::UnverifiedRelease,
        };
        if constants::COMMON.binary_search(&root).is_ok() || versioned.binary_search(&root).is_ok()
        {
            StandardLibraryMembership::Standard
        } else {
            StandardLibraryMembership::Other
        }
    }
}
