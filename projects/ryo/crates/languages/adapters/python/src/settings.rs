//! Immutable settings that affect how the Python parser reads a source file.

use crate::domain::standard_library::types::{PythonMajor, PythonMinor, TargetVersion};
use ryo_language::ParseConfigurationIdentity;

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

    /// Canonical identity of the effective parser setting.
    #[must_use = "returns a value that should be used by the caller"]
    pub(crate) const fn identity(self) -> ParseConfigurationIdentity<'static> {
        match self.target_version {
            PythonTargetVersion::Py37 => ParseConfigurationIdentity::literal(b"python-target=3.7"),
            PythonTargetVersion::Py38 => ParseConfigurationIdentity::literal(b"python-target=3.8"),
            PythonTargetVersion::Py39 => ParseConfigurationIdentity::literal(b"python-target=3.9"),
            PythonTargetVersion::Py310 => {
                ParseConfigurationIdentity::literal(b"python-target=3.10")
            }
            PythonTargetVersion::Py311 => {
                ParseConfigurationIdentity::literal(b"python-target=3.11")
            }
            PythonTargetVersion::Py312 => {
                ParseConfigurationIdentity::literal(b"python-target=3.12")
            }
            PythonTargetVersion::Py313 => {
                ParseConfigurationIdentity::literal(b"python-target=3.13")
            }
            PythonTargetVersion::Py314 => {
                ParseConfigurationIdentity::literal(b"python-target=3.14")
            }
            PythonTargetVersion::Py315 | PythonTargetVersion::Latest => {
                ParseConfigurationIdentity::literal(b"python-target=3.15")
            }
        }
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

impl From<PythonTargetVersion> for TargetVersion {
    fn from(version: PythonTargetVersion) -> Self {
        match version {
            PythonTargetVersion::Py37 => Self {
                major: PythonMajor(3),
                minor: PythonMinor(7),
            },
            PythonTargetVersion::Py38 => Self {
                major: PythonMajor(3),
                minor: PythonMinor(8),
            },
            PythonTargetVersion::Py39 => Self {
                major: PythonMajor(3),
                minor: PythonMinor(9),
            },
            PythonTargetVersion::Py310 => Self {
                major: PythonMajor(3),
                minor: PythonMinor(10),
            },
            PythonTargetVersion::Py311 => Self {
                major: PythonMajor(3),
                minor: PythonMinor(11),
            },
            PythonTargetVersion::Py312 => Self {
                major: PythonMajor(3),
                minor: PythonMinor(12),
            },
            PythonTargetVersion::Py313 => Self {
                major: PythonMajor(3),
                minor: PythonMinor(13),
            },
            PythonTargetVersion::Py314 => Self {
                major: PythonMajor(3),
                minor: PythonMinor(14),
            },
            PythonTargetVersion::Py315 | PythonTargetVersion::Latest => Self {
                major: PythonMajor(3),
                minor: PythonMinor(15),
            },
        }
    }
}
