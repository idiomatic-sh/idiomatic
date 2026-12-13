//! Project catalog resolution.

/// Resolve a project’s workspace catalog references.
#[derive(Clone, Debug)]
pub(crate) struct CatalogResolver<I, P> {
    /// Measuring kit supplied at provider construction.
    pub instruments: I,
    /// Path operations selected by the project root.
    pub packages: P,
}
