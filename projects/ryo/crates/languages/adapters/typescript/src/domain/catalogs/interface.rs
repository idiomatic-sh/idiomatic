//! Contract for parsing dependency specs, git revisions, overrides, exactness, and resolving workspace catalogs.

use crate::domain::packages::types::{
    Binding, Catalog, Directory, PackageName, PackageSet, Requirement, Spec, Version,
};
use ryo_language::{DependencyKind, DependencyOrigin, Flag, Optionality, Refused};
use std::collections::BTreeMap;

/// Operations over npm/pnpm/Bun dependency specs and workspace catalogs.
pub(crate) trait Catalogs {
    /// Project operation bound to the provider's measuring kit.
    type CatalogResolver<I: ryo_language::Instruments>: ResolveCatalogs;

    /// Bind the project operation once when linking the provider.
    fn resolver<I>(&self, instruments: I) -> Self::CatalogResolver<I>
    where
        I: ryo_language::Instruments;

    /// Parses one manifest requirement entry.
    fn requirement(
        &self,
        base: Directory<'_>,
        binding: Binding<'_>,
        spec: Spec<'_>,
        kind: DependencyKind,
        optional: Optionality,
    ) -> Requirement;

    /// Extracts the git revision fragment from `spec` when `origin == Git`.
    fn revision_of<'a>(&self, spec: &'a Version, origin: DependencyOrigin) -> Spec<'a>;

    /// Extracts an unqualified package name from an override key, if applicable.
    fn overridden(&self, key: Binding<'_>) -> Option<PackageName>;

    /// Whether `spec` pins an exact semver triple.
    fn exactness(&self, spec: &Version) -> Flag;

    /// Constructs a `Catalog` from raw string pairs.
    fn catalog<Name, Range>(&self, entries: BTreeMap<Name, Range>) -> Catalog
    where
        Name: Into<Box<str>>,
        Range: Into<Box<str>>;
}

/// Resolve a project’s workspace catalog references.
pub(crate) trait ResolveCatalogs {
    /// Resolves `catalog:` requirements across `packages`, returning any unresolved refusals.
    fn resolved(&self, packages: &mut PackageSet) -> Vec<Refused>;
}
