//! Python source file classification.

/// The file kinds considered when finding package roots.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum PythonFileKind {
    /// A module, type stub, or windowed script.
    Source,
    /// A path with no Python source extension.
    Other,
}
