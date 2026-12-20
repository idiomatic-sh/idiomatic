//! The types of the `module_lines` concept: plain data with no inherent impl.

use crate::domain::modules::types::ModuleMapping;

/// Result of locating the `Mapping` row metadata for a `go.mod` element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FoundModuleMapping {
    /// The element represents a `go.mod` file or `require` block mapping.
    Present(ModuleMapping),
    /// The element does not represent a module mapping.
    Absent,
}

impl From<Option<ModuleMapping>> for FoundModuleMapping {
    fn from(value: Option<ModuleMapping>) -> Self {
        match value {
            Some(mapping) => Self::Present(mapping),
            None => Self::Absent,
        }
    }
}

impl From<FoundModuleMapping> for Option<ModuleMapping> {
    fn from(value: FoundModuleMapping) -> Self {
        match value {
            FoundModuleMapping::Present(mapping) => Some(mapping),
            FoundModuleMapping::Absent => None,
        }
    }
}
