//! The names of the `language` concept: the file names the language reads, text that came from disk.
use ryo_language::ReasonName;
use ryo_language::UnknownName;
use ryo_language::UnknownReason;
use ryo_language::author::types::ManifestName;
use ryo_language::connection::concepts::vocabulary::types::ParseConfigurationIdentity;
use ryo_language::connection::concepts::vocabulary::types::SkippedDirectory;

/// The extension of a Python source module.
pub(crate) const EXTENSION: &str = ".py";

/// The endings of the paths of Python files: modules, stubs and the modules Windows runs without a console.
pub(crate) const EXTENSIONS: [&str; 3] = [EXTENSION, ".pyi", ".pyw"];

/// Extension identifying Python type stub files, without leading dot.
pub(crate) const STUB_EXTENSION: &str = "pyi";

/// The directories the language never reads: virtual environments, bytecode caches (PEP 3147) and the tool caches and environments that ruff's default `exclude` lists (`.venv`, `venv`, `.tox`, `.nox`, `.eggs`, `.mypy_cache`, `.pytest_cache`, `.ruff_cache`).
pub(crate) const SKIPS: &[SkippedDirectory] = &[
    SkippedDirectory::literal(b".venv"),
    SkippedDirectory::literal(b"venv"),
    SkippedDirectory::literal(b"__pycache__"),
    SkippedDirectory::literal(b".tox"),
    SkippedDirectory::literal(b".nox"),
    SkippedDirectory::literal(b".eggs"),
    SkippedDirectory::literal(b".mypy_cache"),
    SkippedDirectory::literal(b".pytest_cache"),
    SkippedDirectory::literal(b".ruff_cache"),
];

/// The label of an answer the language cannot resolve statically.
pub(crate) const UNKNOWN: &str = "unknown";

/// What the language is called, in listings: the name of its directory.
pub(crate) const NAME: &str = "python";

/// The reasons the language declares for a name it cannot resolve statically, each named once: what a row's unknown value says.
pub(crate) const UNKNOWN_REASONS: &[UnknownName] = &[
    UnknownName {
        reason: UnknownReason::declared::<16_u8>(),
        text: ReasonName::literal("wildcard-import"),
    },
    UnknownName {
        reason: UnknownReason::declared::<17_u8>(),
        text: ReasonName::literal("dynamic-decorator"),
    },
    UnknownName {
        reason: UnknownReason::declared::<18_u8>(),
        text: ReasonName::literal("dynamic-base"),
    },
    UnknownName {
        reason: UnknownReason::declared::<19_u8>(),
        text: ReasonName::literal("star-base"),
    },
    UnknownName {
        reason: UnknownReason::declared::<20_u8>(),
        text: ReasonName::literal("dynamic-callee"),
    },
    UnknownName {
        reason: UnknownReason::declared::<21_u8>(),
        text: ReasonName::literal("interpolated-string"),
    },
    UnknownName {
        reason: UnknownReason::declared::<22_u8>(),
        text: ReasonName::literal("unnamed-requirement"),
    },
    UnknownName {
        reason: UnknownReason::declared::<23_u8>(),
        text: ReasonName::literal("qualified-origin"),
    },
    UnknownName {
        reason: UnknownReason::declared::<24_u8>(),
        text: ReasonName::literal("semantic-rendering-unsupported"),
    },
];

/// All manifest basenames claimed across the five Python package manager adapters.
pub(crate) const PYTHON_MANIFESTS: &[ManifestName] = &[
    ManifestName::literal(b"pyproject.toml"),
    ManifestName::literal(b"requirements.txt"),
    ManifestName::literal(b"requirements-dev.txt"),
    ManifestName::literal(b"requirements-test.txt"),
    ManifestName::literal(b"requirements-prod.txt"),
    ManifestName::literal(b"requirements-docs.txt"),
    ManifestName::literal(b"Pipfile"),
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

/// End of a single Python file visit.
pub(crate) const POINT_WORKER_RESET: &str = "python.worker.reset";
