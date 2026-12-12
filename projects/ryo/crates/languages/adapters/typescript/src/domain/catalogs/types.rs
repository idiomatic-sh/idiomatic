//! Project catalog resolution.

/// Resolve a project’s workspace catalog references.
#[derive(Debug)]
pub(crate) struct CatalogResolver<I> {
    /// Measuring kit supplied at provider construction.
    pub(crate) instruments: I,
}
