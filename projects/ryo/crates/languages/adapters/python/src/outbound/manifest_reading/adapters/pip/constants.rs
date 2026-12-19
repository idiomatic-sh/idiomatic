//! The names and syntax constants of the `pip` adapter.

use ryo_language::author::types::ManifestName;

/// The names of the files the adapter asks the repository for.
pub(super) const NAMES: &[ManifestName] = &[
    ManifestName::literal(b"requirements.txt"),
    ManifestName::literal(b"requirements-dev.txt"),
    ManifestName::literal(b"requirements-test.txt"),
    ManifestName::literal(b"requirements-prod.txt"),
    ManifestName::literal(b"requirements-docs.txt"),
];

/// What a requirements file's name begins with, when it is one of several in a directory.
pub(super) const PREFIX: &str = "requirements-";

/// The directory whose text files are all requirements files.
pub(super) const DIRECTORY: &str = "requirements";

/// What a requirements file's name ends with.
pub(super) const SUFFIX: &str = ".txt";

/// What opens the options a requirement carries after it, such as `--hash`.
pub(super) const TRAILING_OPTIONS: &str = " --";

/// Where a name of a distribution ends and what follows it begins.
pub(super) const AFTER_NAME: &str = " \t[<>=!~;(@,";

/// Marks a URL's scheme.
pub(super) const SCHEME: &str = "://";

/// The URL schemes pip reads that have no `://`.
pub(super) const SCHEMES: [&str; 2] = ["git+", "file:"];

/// What marks the name of a distribution in the URL of a repository.
pub(super) const EGG: &str = "#egg=";

/// The endings of a file of a built distribution.
pub(super) const ARCHIVES: [&str; 4] = [".whl", ".tar.gz", ".zip", ".tar.bz2"];

/// The names after `requirements-`, and the directories `requirements/`, of the files that are for development.
pub(super) const DEVELOPMENT: [&str; 5] = ["dev", "test", "tests", "lint", "docs"];

/// Short flag for including another requirements file.
pub(super) const SHORT_REQUIREMENT: &str = "-r";

/// Long flag for including another requirements file.
pub(super) const LONG_REQUIREMENT: &str = "--requirement";

/// Short flag for an editable requirement.
pub(super) const SHORT_EDITABLE: &str = "-e";

/// Long flag for an editable requirement.
pub(super) const LONG_EDITABLE: &str = "--editable";
