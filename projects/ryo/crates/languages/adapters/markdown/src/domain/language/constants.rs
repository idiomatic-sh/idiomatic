//! The names of the `language` concept: the file names the language reads, text that came from disk.
use ryo_language::author::types::ManifestName;
use ryo_language::connection::concepts::vocabulary::types::SkippedDirectory;

/// The short extension of a Markdown document.
pub(crate) const EXTENSION: &str = ".md";

/// The endings of the paths of Markdown files.
pub(crate) const EXTENSIONS: [&str; 2] = [EXTENSION, ".markdown"];

/// The manifest files Markdown recognizes: none, since Markdown is a document format.
pub(crate) const MANIFESTS: &[ManifestName] = &[];

/// The names of the directories the language never reads, at any depth: the dependency, environment and build directories of its
/// ecosystem. None: `CommonMark` defines documents and no package, environment or build directory.
pub(crate) const SKIPS: &[SkippedDirectory] = &[];

/// What the language is called, in listings: the name of its directory.
pub(crate) const NAME: &str = "markdown";

/// Measurement point name for parsing Markdown source into the file tree.
pub(crate) const POINT_WALK_SYNTAX: &str = "markdown.walk.syntax";

/// Measurement point name for finalizing the file tree writer.
pub(crate) const POINT_WALK_FINISHED: &str = "markdown.walk.finished";
