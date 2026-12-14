//! The names of the `language` concept: the file names the language reads, text that came from disk.

use ryo_language::ParseConfigurationIdentity;

/// The extension of a Python source module.
pub(crate) const EXTENSION: &str = ".py";

/// The endings of the paths of Python files: modules, stubs and the modules Windows runs without a console.
pub(crate) const EXTENSIONS: [&str; 3] = [EXTENSION, ".pyi", ".pyw"];

/// Extension identifying Python type stub files, without leading dot.
pub(crate) const STUB_EXTENSION: &str = "pyi";

/// The directories the language never reads: virtual environments, bytecode caches (PEP 3147) and the tool caches and environments that ruff's default `exclude` lists (`.venv`, `venv`, `.tox`, `.nox`, `.eggs`, `.mypy_cache`, `.pytest_cache`, `.ruff_cache`).
pub(crate) const SKIPS: &[ryo_language::SkippedDirectory] = &[
    ryo_language::SkippedDirectory::literal(b".venv"),
    ryo_language::SkippedDirectory::literal(b"venv"),
    ryo_language::SkippedDirectory::literal(b"__pycache__"),
    ryo_language::SkippedDirectory::literal(b".tox"),
    ryo_language::SkippedDirectory::literal(b".nox"),
    ryo_language::SkippedDirectory::literal(b".eggs"),
    ryo_language::SkippedDirectory::literal(b".mypy_cache"),
    ryo_language::SkippedDirectory::literal(b".pytest_cache"),
    ryo_language::SkippedDirectory::literal(b".ruff_cache"),
];

/// The label of an answer the language cannot resolve statically.
pub(crate) const UNKNOWN: &str = "unknown";

/// What the language is called, in listings: the name of its directory.
pub(crate) const NAME: &str = "python";

/// The reasons the language declares for a name it cannot resolve statically, each named once: what a row's unknown value says.
pub(crate) const UNKNOWN_REASONS: &[ryo_language::UnknownName] = &[
    ryo_language::UnknownName {
        reason: ryo_language::unknown_reason_from_le_bytes((16_u8).to_le_bytes()),
        text: ryo_language::reason_name_literal(b"wildcard-import"),
    },
    ryo_language::UnknownName {
        reason: ryo_language::unknown_reason_from_le_bytes((17_u8).to_le_bytes()),
        text: ryo_language::reason_name_literal(b"dynamic-decorator"),
    },
    ryo_language::UnknownName {
        reason: ryo_language::unknown_reason_from_le_bytes((18_u8).to_le_bytes()),
        text: ryo_language::reason_name_literal(b"dynamic-base"),
    },
    ryo_language::UnknownName {
        reason: ryo_language::unknown_reason_from_le_bytes((19_u8).to_le_bytes()),
        text: ryo_language::reason_name_literal(b"star-base"),
    },
    ryo_language::UnknownName {
        reason: ryo_language::unknown_reason_from_le_bytes((20_u8).to_le_bytes()),
        text: ryo_language::reason_name_literal(b"dynamic-callee"),
    },
    ryo_language::UnknownName {
        reason: ryo_language::unknown_reason_from_le_bytes((21_u8).to_le_bytes()),
        text: ryo_language::reason_name_literal(b"interpolated-string"),
    },
    ryo_language::UnknownName {
        reason: ryo_language::unknown_reason_from_le_bytes((22_u8).to_le_bytes()),
        text: ryo_language::reason_name_literal(b"unnamed-requirement"),
    },
    ryo_language::UnknownName {
        reason: ryo_language::unknown_reason_from_le_bytes((23_u8).to_le_bytes()),
        text: ryo_language::reason_name_literal(b"qualified-origin"),
    },
    ryo_language::UnknownName {
        reason: ryo_language::unknown_reason_from_le_bytes((24_u8).to_le_bytes()),
        text: ryo_language::reason_name_literal(b"semantic-rendering-unsupported"),
    },
];

/// All manifest basenames claimed across the five Python package manager adapters.
pub(crate) const PYTHON_MANIFESTS: &[ryo_language::ManifestName] = &[
    ryo_language::ManifestName::literal(b"pyproject.toml"),
    ryo_language::ManifestName::literal(b"requirements.txt"),
    ryo_language::ManifestName::literal(b"requirements-dev.txt"),
    ryo_language::ManifestName::literal(b"requirements-test.txt"),
    ryo_language::ManifestName::literal(b"requirements-prod.txt"),
    ryo_language::ManifestName::literal(b"requirements-docs.txt"),
    ryo_language::ManifestName::literal(b"Pipfile"),
];

/// Measurement point name for syntax tree writing during a walk.
pub(crate) const POINT_WALK_SYNTAX: &str = "python.walk.syntax";
/// Measurement point name for finishing a walked file tree.
pub(crate) const POINT_WALK_FINISHED: &str = "python.walk.finished";
/// Measurement point name for string-annotation model expansion during a walk.
pub(crate) const POINT_WALK_MODEL: &str = "python.walk.model";
/// Measurement point name for reading repository manifests.
pub(crate) const POINT_PROJECT_MANIFEST: &str = "python.project.manifest";
/// Measurement point name for resolving module identity and package context.
pub(crate) const POINT_PROJECT_CONTEXT: &str = "python.project.context";

/// Measurement count name for manifests read.
pub(crate) const COUNT_MANIFESTS: &str = "manifests";
/// Measurement count name for files consulted during context resolution.
pub(crate) const COUNT_CONSULTED: &str = "consulted";
/// Measurement count name for tree elements written.
pub(crate) const COUNT_ELEMENTS: &str = "elements";
/// Measurement count name for string annotations examined.
pub(crate) const COUNT_STRINGS: &str = "strings";
/// Standard-library probe module name used to verify target-version catalog coverage.
pub(crate) const STDLIB_PROBE_MODULE: &str = "os";

/// Configuration identity for Python 3.7.
pub(crate) const IDENTITY_PY37: ParseConfigurationIdentity<'static> =
    ParseConfigurationIdentity::literal(b"python-target=3.7");
/// Configuration identity for Python 3.8.
pub(crate) const IDENTITY_PY38: ParseConfigurationIdentity<'static> =
    ParseConfigurationIdentity::literal(b"python-target=3.8");
/// Configuration identity for Python 3.9.
pub(crate) const IDENTITY_PY39: ParseConfigurationIdentity<'static> =
    ParseConfigurationIdentity::literal(b"python-target=3.9");
/// Configuration identity for Python 3.10.
pub(crate) const IDENTITY_PY310: ParseConfigurationIdentity<'static> =
    ParseConfigurationIdentity::literal(b"python-target=3.10");
/// Configuration identity for Python 3.11.
pub(crate) const IDENTITY_PY311: ParseConfigurationIdentity<'static> =
    ParseConfigurationIdentity::literal(b"python-target=3.11");
/// Configuration identity for Python 3.12.
pub(crate) const IDENTITY_PY312: ParseConfigurationIdentity<'static> =
    ParseConfigurationIdentity::literal(b"python-target=3.12");
/// Configuration identity for Python 3.13.
pub(crate) const IDENTITY_PY313: ParseConfigurationIdentity<'static> =
    ParseConfigurationIdentity::literal(b"python-target=3.13");
/// Configuration identity for Python 3.14.
pub(crate) const IDENTITY_PY314: ParseConfigurationIdentity<'static> =
    ParseConfigurationIdentity::literal(b"python-target=3.14");
/// Configuration identity for Python 3.15.
pub(crate) const IDENTITY_PY315: ParseConfigurationIdentity<'static> =
    ParseConfigurationIdentity::literal(b"python-target=3.15");
