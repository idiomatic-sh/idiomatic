//! Project catalog resolution.

/// Resolve a project’s workspace catalog references.
#[derive(Clone, Debug)]
pub(crate) struct CatalogResolver<I, P, R> {
    /// The same requirement policy used for the manifest's direct entries.
    pub requirements: R,
    /// Measuring kit supplied at provider construction.
    pub instruments: I,
    /// Path operations selected by the project root.
    pub packages: P,
}

/// Interpret a dependency relative to its declaring manifest.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RequirementReader<P> {
    /// Path rules for local dependencies.
    pub packages: P,
}
