//! Immutable parser settings value selecting the effective Python target version.

use super::super::constants::{
    IDENTITY_LATEST, IDENTITY_PY37, IDENTITY_PY38, IDENTITY_PY39, IDENTITY_PY310, IDENTITY_PY311,
    IDENTITY_PY312, IDENTITY_PY313, IDENTITY_PY314, IDENTITY_PY315,
};
use super::super::types::PythonTargetVersion;
use ryo_language::ParseConfigurationIdentity;

/// Settings that determine version-related parser diagnostics.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct PythonParserSettings {
    /// Version used by the parser's syntax feature gates.
    target_version: PythonTargetVersion,
}

impl PythonParserSettings {
    /// Parse using `target_version`; `Latest` selects Ruff's latest supported version.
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
            PythonTargetVersion::Py37 => IDENTITY_PY37,
            PythonTargetVersion::Py38 => IDENTITY_PY38,
            PythonTargetVersion::Py39 => IDENTITY_PY39,
            PythonTargetVersion::Py310 => IDENTITY_PY310,
            PythonTargetVersion::Py311 => IDENTITY_PY311,
            PythonTargetVersion::Py312 => IDENTITY_PY312,
            PythonTargetVersion::Py313 => IDENTITY_PY313,
            PythonTargetVersion::Py314 => IDENTITY_PY314,
            PythonTargetVersion::Py315 => IDENTITY_PY315,
            PythonTargetVersion::Latest => IDENTITY_LATEST,
        }
    }
}
