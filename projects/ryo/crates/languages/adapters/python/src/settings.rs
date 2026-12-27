//! Immutable settings that affect how the Python parser reads a source file.

/// Settings that determine version-related parser diagnostics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Settings {
    /// Version used by the parser's syntax feature gates.
    target_version: PythonTargetVersion,
}

impl Settings {
    /// Parse using `target_version`. `Latest` selects `ruff_python_parser`'s latest supported version.
    #[must_use = "discarding the constructed settings drops the configured target version"]
    pub const fn new(target_version: PythonTargetVersion) -> Self {
        Self { target_version }
    }

    /// Construct settings targeting the newest supported Python version (`PythonTargetVersion::Latest`).
    #[must_use = "discarding the constructed settings drops the configured target version"]
    pub const fn latest() -> Self {
        Self {
            target_version: PythonTargetVersion::Latest,
        }
    }

    /// The configured language version.
    #[must_use = "returns a value that should be used by the caller"]
    pub(crate) const fn target_version(self) -> PythonTargetVersion {
        self.target_version
    }
}

/// A Python version `ruff_python_parser` may use to decide whether syntax is supported.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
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
    Latest,
}

impl PythonTargetVersion {
    /// Stable ASCII tag identifying this target version in cache keys.
    pub(crate) const fn identity_tag(self) -> &'static str {
        match self {
            Self::Py37 => "Py37",
            Self::Py38 => "Py38",
            Self::Py39 => "Py39",
            Self::Py310 => "Py310",
            Self::Py311 => "Py311",
            Self::Py312 => "Py312",
            Self::Py313 => "Py313",
            Self::Py314 => "Py314",
            Self::Py315 => "Py315",
            Self::Latest => "Latest",
        }
    }
}
