//! Python source file classification.

/// The file kinds considered when finding package roots.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum PythonFileKind {
    /// A module, type stub, or windowed script.
    Source,
    /// A path with no Python source extension.
    Other,
}

/// The Python source form inferred from a path by the Python parse contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PythonSourceKind {
    /// An executable Python module (`.py`).
    Python,
    /// A type stub (`.pyi`).
    Stub,
}
