//! The names of the `language` concept: the file names the language reads, and the values it cannot resolve.

/// The ending of the paths of CSS files, compared without regard to case.
pub(crate) const EXTENSION: &str = ".css";

/// The names of the directories the language never reads, at any depth: the dependency, environment and build directories of its
/// ecosystem. None: CSS Syntax Module Level 3 defines a stylesheet's syntax and no package, environment or build directory, so every directory may hold stylesheets.
pub(crate) const SKIPS: &[ryo_language::SkippedDirectory] = &[];

/// The manifest files CSS defines: none, because CSS Syntax Module Level 3 parses each stylesheet from its text alone.
pub(crate) const MANIFESTS: &[ryo_language::ManifestName] = &[];

/// What the language is called, in listings: the name of its directory.
pub(crate) const NAME: &str = "css";

/// Measurement point name for parsing CSS source into the file tree.
pub(crate) const POINT_WALK_SYNTAX: &str = "css.walk.syntax";

/// Measurement point name for finalizing the file tree writer.
pub(crate) const POINT_WALK_FINISHED: &str = "css.walk.finished";

/// The reasons a name column holds an unknown value: an `@import` brings in every rule of the stylesheet it names, and binds no name
/// it could list. The language's numbers are 48 to 63.
pub(crate) const UNKNOWN_REASONS: &[ryo_language::UnknownName] = &[ryo_language::UnknownName {
    reason: ryo_language::unknown_reason_from_le_bytes(48_u8.to_le_bytes()),
    text: ryo_language::reason_name_literal(b"imports-every-rule"),
}];
