//! The names of the `language` concept: the file names the language reads, text that came from disk.
use ryo_language::connection::concepts::vocabulary::types::SkippedDirectory;

/// The ending of the paths of Rust source files.
pub(crate) const EXTENSION: &str = ".rs";

/// The directories the language never reads: Cargo writes a package's build output to `target`.
pub(crate) const SKIPS: &[SkippedDirectory] = &[SkippedDirectory::literal(b"target")];

/// What the language is called, in listings.
pub(crate) const NAME: &str = "rust";

/// Measurement point name for parsing Rust source into the syntax tape.
pub(crate) const POINT_WALK_SYNTAX: &str = "rust.walk.syntax";

/// Measurement point name for finalizing the file tree writer.
pub(crate) const POINT_WALK_FINISHED: &str = "rust.walk.finished";

/// Measurement point name for replaying the syntax tape into the file tree.
pub(crate) const POINT_WALK_TREE: &str = "rust.walk.tree";

/// Measurement point name for spreading parallel project jobs across workers.
pub(crate) const POINT_PROJECT_SPREAD: &str = "rust.project.spread";

/// Measurement count name for parallel project jobs.
pub(crate) const COUNT_JOBS: &str = "jobs";

/// Measurement count name for replayed tree elements.
pub(crate) const COUNT_ELEMENTS: &str = "elements";

/// Empty text passed when opening an embedded macro expansion in the file tree.
pub(crate) const EMPTY_TEXT: &str = "";

/// File numbers double as positions in the sorted project inventory.
pub(crate) const UNORDERED_PROJECT: &str = "project file paths must be strictly ordered";

/// Linking requires a slot even for files without Rust notes.
pub(crate) const UNPAIRED_NOTES: &str = "linking requires a note slot for each project file";
