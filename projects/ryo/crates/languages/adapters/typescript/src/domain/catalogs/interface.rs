//! Resolve dependencies against the nearest workspace.
use super::types::{CatalogEntries, CatalogRefusals, OverriddenPackage};
use crate::domain::packages::types::{Binding, Catalog, PackageSet};
/// Convert workspace catalog and override declarations to package entries.
pub(crate) trait CatalogEntriesServicePort {
    /// Extracts an unqualified package name from an override key, if applicable.
    fn overridden(&self, key: Binding<'_>) -> OverriddenPackage;

    /// Constructs a `Catalog` from raw string pairs.
    fn catalog<Name, Range>(&self, entries: CatalogEntries<Name, Range>) -> Catalog
    where
        Name: Into<Box<str>>,
        Range: Into<Box<str>>;
}

/// Resolve a project’s workspace catalog references.
pub(crate) trait CatalogsServicePort: CatalogEntriesServicePort {
    /// Resolves `catalog:` requirements across `packages`, returning any unresolved refusals.
    fn resolved(&self, packages: &mut PackageSet) -> CatalogRefusals;
}
