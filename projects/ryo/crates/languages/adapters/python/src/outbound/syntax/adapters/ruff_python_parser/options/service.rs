//! The parser options a run's settings and a file's kind select.

use crate::outbound::syntax::types::PythonSourceKind;
use crate::settings::parser_settings::value::PythonParserSettings;
use crate::settings::types::PythonTargetVersion;
use ruff_python_ast::{PySourceType, PythonVersion};
use ruff_python_parser::ParseOptions;

/// Map the language-owned Python source kind to Ruff's parser source type.
const fn source_type(source_kind: PythonSourceKind) -> PySourceType {
    match source_kind {
        PythonSourceKind::Python => PySourceType::Python,
        PythonSourceKind::Stub => PySourceType::Stub,
    }
}

/// Configuration selected for parsing a whole module.
pub(in super::super) trait ModuleOptions {
    /// Derive the native source mode and Python target for the module.
    fn module_options(&self, kind: PythonSourceKind) -> ParseOptions;
}

/// Configured options pass of the native Python parser.
pub(in super::super) struct OptionsService<I> {
    /// Python target selected for this provider.
    target: PythonVersion,
    /// Measures this pass on the provider's recorder.
    instruments: I,
}

impl<I: ryo_language::Instruments> OptionsService<I> {
    /// Bind this pass once for the provider.
    pub(in super::super) fn new(settings: PythonParserSettings, instruments: I) -> Self {
        Self {
            target: match settings.target_version() {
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
            },
            instruments,
        }
    }
}

impl<I: ryo_language::Instruments> ModuleOptions for OptionsService<I> {
    fn module_options(&self, kind: PythonSourceKind) -> ParseOptions {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(RuffPasses.module_options)
            )));
        let selected = ParseOptions::from(source_type(kind)).with_target_version(self.target);
        self.instruments.leave(mark, &[]);
        selected
    }
}
