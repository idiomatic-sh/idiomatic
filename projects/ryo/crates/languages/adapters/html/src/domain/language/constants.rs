//! The names of the `language` concept: the file names the language reads, text that came from disk.
use ryo_language::author::types::ManifestName;
use ryo_language::connection::concepts::vocabulary::types::SkippedDirectory;

/// The ending of the paths of html files.
pub(crate) const EXTENSION: &str = ".html";

/// The short ending of the paths of html files, from the systems that kept three letters.
pub(crate) const SHORT_EXTENSION: &str = ".htm";

/// The names of the directories the language never reads, at any depth: the dependency, environment and build directories of its
/// ecosystem. None: the WHATWG HTML Standard defines documents and no package, environment or build directory.
pub(crate) const SKIPS: &[SkippedDirectory] = &[];

/// The manifest file names the language reads. None: HTML defines document trees and no package manifests.
pub(crate) const MANIFESTS: &[ManifestName] = &[];

/// What the language is called, in listings: the name of its directory.
pub(crate) const NAME: &str = "html";

/// Measurement point name for parsing HTML source into the file tree.
pub(crate) const POINT_WALK_SYNTAX: &str = "html.walk.syntax";

/// Measurement point name for finalizing the file tree writer.
pub(crate) const POINT_WALK_FINISHED: &str = "html.walk.finished";
