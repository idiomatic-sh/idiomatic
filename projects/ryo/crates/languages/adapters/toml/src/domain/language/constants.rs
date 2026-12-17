//! The names of the `language` concept: the file names the language reads, text that came from disk.
use ryo_language::author::types::ManifestName;
use ryo_language::connection::concepts::vocabulary::types::SkippedDirectory;

/// The ending of the paths of TOML files.
pub(crate) const EXTENSION: &str = ".toml";

/// The names of the directories the language never reads, at any depth: the dependency, environment and build directories of its
/// ecosystem. None: the TOML specification defines a file format and no package, environment or build directory.
pub(crate) const SKIPS: &[SkippedDirectory] = &[];

/// The manifest file names owned by the language: none, because TOML is a data format with no project manifests of its own.
pub(crate) const MANIFESTS: &[ManifestName] = &[];

/// What the language is called, in listings: the name of its directory.
pub(crate) const NAME: &str = "toml";

/// The names of the lock files written in TOML, which end in no `.toml`.
pub(crate) const LOCK_FILES: [&str; 3] = ["Cargo.lock", "uv.lock", "poetry.lock"];

/// Measurement point name for parsing TOML source and writing its tree.
pub(crate) const POINT_WALK_SYNTAX: &str = "toml.walk.syntax";

/// Measurement point name for finalizing the file tree writer at the end of a walk.
pub(crate) const POINT_WALK_FINISHED: &str = "toml.walk.finished";
