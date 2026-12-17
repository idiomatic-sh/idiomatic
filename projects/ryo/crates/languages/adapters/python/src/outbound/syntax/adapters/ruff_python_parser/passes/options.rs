//! The parser options a run's settings and a file's kind select.

use super::RuffPasses;
use super::RuffReader;
use crate::domain::language::types::PythonSourceKind;
use crate::settings::PythonTargetVersion;
use ruff_python_ast::{PySourceType, PythonVersion};
use ruff_python_parser::ParseOptions;
use ryo_language::Instruments;
use ryo_language::PointName;

/// The parser options derived from Python-owned settings and the source path's kind.
pub(in super::super) fn options(
    source_kind: PythonSourceKind,
    version: PythonTargetVersion,
) -> ParseOptions {
    let source_type = source_type(source_kind);
    let target_version = match version {
        PythonTargetVersion::Py37 => PythonVersion::PY37,
        PythonTargetVersion::Py38 => PythonVersion::PY38,
        PythonTargetVersion::Py39 => PythonVersion::PY39,
        PythonTargetVersion::Py310 => PythonVersion::PY310,
        PythonTargetVersion::Py311 => PythonVersion::PY311,
        PythonTargetVersion::Py312 => PythonVersion::PY312,
        PythonTargetVersion::Py313 => PythonVersion::PY313,
        PythonTargetVersion::Py314 => PythonVersion::PY314,
        PythonTargetVersion::Py315 => PythonVersion::PY315,
        PythonTargetVersion::Latest => PythonVersion::latest(),
    };
    ParseOptions::from(source_type).with_target_version(target_version)
}

/// Map the language-owned Python source kind to Ruff's parser source type.
pub(in super::super) const fn source_type(source_kind: PythonSourceKind) -> PySourceType {
    match source_kind {
        PythonSourceKind::Python => PySourceType::Python,
        PythonSourceKind::Stub => PySourceType::Stub,
    }
}

/// Configuration selected for parsing a whole module.
pub(in super::super) trait ModuleOptionsServicePort {
    /// Derive the native source mode and Python target for the module.
    fn module_options(&self, kind: PythonSourceKind) -> ParseOptions;
}

impl<I: Instruments, N, G, T, H> ModuleOptionsServicePort
    for RuffReader<'_, RuffPasses<I, N, G>, T, H>
{
    fn module_options(&self, kind: PythonSourceKind) -> ParseOptions {
        let mark = self.config.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(RuffPasses.module_options)
        )));
        let selected = options(kind, self.config.settings.target_version());
        self.config.instruments.leave(mark, &[]);
        selected
    }
}
