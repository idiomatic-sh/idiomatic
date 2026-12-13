//! Contract for the `manifests` domain concept.

use ryo_language::{ManifestName, PrimaryFileRole, SourcePath};

/// Operations exposing the manifest names recognized by Rust.
pub(crate) trait Manifests {
    /// Row readers used for all requested manifest relations.
    type Readers: RowReaders;
    /// Access the selected readers for this project.
    fn readers(&self) -> &Self::Readers;
    /// Returns the manifest basenames recognized by the Rust project reader.
    fn names(&self) -> &'static [ManifestName];
    /// Classify an explicit file path against the manifest names this provider owns.
    fn primary_role(&self, path: SourcePath<'_>) -> PrimaryFileRole;
}

/// Collaborators retained by the manifest readers for a resolved project.
pub(crate) trait RowReaders: Clone + Send + Sync + 'static {
    /// Cargo diagnostics and symbol interning.
    fn packages(&self) -> &impl crate::domain::packages::interface::Packages;
    /// Dependency field formatting.
    fn dependencies(&self) -> &impl crate::domain::dependencies::interface::Dependencies;
    /// Project file and span identities.
    fn links(&self) -> &impl crate::domain::links::interface::Links;
}
