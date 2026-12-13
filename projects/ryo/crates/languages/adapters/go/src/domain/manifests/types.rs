//! Type-level bindings for the static manifest routes.

/// Project module rows using the provider's selected policy.
pub(crate) trait ManifestModules {
    /// The provider's projection of an assembled workspace.
    type Projection: crate::domain::modules::interface::ModuleProjection;
    /// Shared projection for this item.
    const MODULES: Self::Projection;
}

/// Project links using the provider's selected policy.
pub(crate) trait ManifestLinks {
    /// The provider's projection of import metadata.
    type Projection: crate::domain::links::interface::LinkProjection;
    /// Shared projection for this item.
    const LINKS: Self::Projection;
}

/// Symbol table selected once per manifest item by the provider.
pub(crate) trait ManifestSymbols {
    /// The provider's project symbol operations.
    type Table: ryo_language::SymbolTable;
    /// The source-independent symbol table used when the item emits a row.
    const TABLE: Self::Table;
}

/// Whether a project request requires linking per-file import notes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LinksDemand {
    /// At least one source-link relation (`SourceDependency` or `AnalyzedSource`) is requested.
    Needed,
    /// Only package/manifest relations are requested; per-file import linking can be skipped.
    Unneeded,
}
