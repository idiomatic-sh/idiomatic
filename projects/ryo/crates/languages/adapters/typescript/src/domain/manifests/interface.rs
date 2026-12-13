//! Contract for classifying manifest-driven source-link demand in TypeScript.

use ryo_language::Relation;

/// Whether a project request requires linking per-file import notes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LinksDemand {
    /// At least one source-link relation (`SourceDependency` or `AnalyzedSource`) is requested.
    Needed,
    /// Only package/manifest relations are requested; per-file import linking can be skipped.
    Unneeded,
}

/// Interface classifying manifest-level demand for TypeScript project resolution.
pub(crate) trait Manifests {
    /// Answers whether `wanted` requires decoding and linking per-file import notes.
    fn links_demand(&self, wanted: &[Relation]) -> LinksDemand;
}

/// Project facts and the provider's row readers for this dispatch.
pub(crate) struct ProjectRows<R> {
    /// Pure results of linking the project.
    pub(crate) linked: crate::domain::links::types::Linked,
    /// The operations used to turn these results into requested rows.
    pub(crate) readers: R,
}

/// Manifest projection operations selected by the provider.
pub(crate) trait RowReaders: Send + Sync + 'static {
    /// Intern manifest text in the project dictionary.
    fn symbols(&self) -> &impl crate::domain::packages::interface::ManifestSymbols;
    /// Repository package projections.
    fn packages(&self) -> &impl crate::domain::packages::interface::Packages;
    /// Dependency spec interpretation.
    fn catalogs(&self) -> &impl crate::domain::catalogs::interface::Catalogs;
    /// Source import spans and partial reports.
    fn links(&self) -> &impl crate::domain::links::interface::Links;
}

/// Typed reader parts bound once at project composition.
#[derive(Clone)]
pub(crate) struct RowParts<P, C, L, T> {
    /// Derived spellings.
    pub(crate) symbols: T,
    /// Package projections.
    pub(crate) packages: P,
    /// Dependency specification policy.
    pub(crate) catalogs: C,
    /// Source link projections.
    pub(crate) links: L,
}
impl<P, C, L, T> RowReaders for RowParts<P, C, L, T>
where
    T: crate::domain::packages::interface::ManifestSymbols + Send + Sync + 'static,
    P: crate::domain::packages::interface::Packages + Send + Sync + 'static,
    C: crate::domain::catalogs::interface::Catalogs + Send + Sync + 'static,
    L: crate::domain::links::interface::Links + Send + Sync + 'static,
{
    fn symbols(&self) -> &impl crate::domain::packages::interface::ManifestSymbols {
        &self.symbols
    }
    fn packages(&self) -> &impl crate::domain::packages::interface::Packages {
        &self.packages
    }
    fn catalogs(&self) -> &impl crate::domain::catalogs::interface::Catalogs {
        &self.catalogs
    }
    fn links(&self) -> &impl crate::domain::links::interface::Links {
        &self.links
    }
}
