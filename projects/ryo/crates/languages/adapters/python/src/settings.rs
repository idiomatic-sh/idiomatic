//! Immutable settings that affect how the Python parser reads a source file.

/// Settings that determine version-related parser diagnostics.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Settings {
    /// Version used by the parser's syntax feature gates.
    target_version: PythonTargetVersion,
}

impl Settings {
    /// Parse using `target_version`. `Latest` selects Ruff's latest supported version.
    #[must_use = "discarding the constructed settings drops the configured target version"]
    pub const fn new(target_version: PythonTargetVersion) -> Self {
        Self { target_version }
    }

    /// The configured language version.
    #[must_use = "returns a value that should be used by the caller"]
    pub(crate) const fn target_version(self) -> PythonTargetVersion {
        self.target_version
    }
}

/// A Python version Ruff may use to decide whether syntax is supported.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PythonTargetVersion {
    /// Python 3.7.
    Py37,
    /// Python 3.8.
    Py38,
    /// Python 3.9.
    Py39,
    /// Python 3.10.
    Py310,
    /// Python 3.11.
    Py311,
    /// Python 3.12.
    Py312,
    /// Python 3.13.
    Py313,
    /// Python 3.14.
    Py314,
    /// Python 3.15.
    Py315,
    /// The newest version supported by the linked parser library.
    #[default]
    Latest,
}
