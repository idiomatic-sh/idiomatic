//! The names of the `language` concept: the file names the language reads, text that came from disk.

/// The ending of the paths of go files.
pub(crate) const EXTENSION: &str = ".go";

/// The manifest filename for a Go module.
pub(crate) const MODULE_BASENAME: &str = "go.mod";

/// Path separator for Go source paths.
pub(crate) const PATH_SEPARATOR: char = '/';

/// The directories the language never reads: the go command does not match the packages of a `vendor` directory with `./...` (`go help packages`).
pub(crate) const SKIPS: &[ryo_language::SkippedDirectory] =
    &[ryo_language::SkippedDirectory::literal(b"vendor")];

/// What the language is called, in listings: the name of its directory.
pub(crate) const NAME: &str = "go";

/// Measurement point name for parsing Go source or `go.mod` text into the tree writer.
pub(crate) const POINT_WALK_SYNTAX: &str = "go.walk.syntax";

/// Measurement point name for finalizing the file tree writer.
pub(crate) const POINT_WALK_FINISHED: &str = "go.walk.finished";

/// Measurement point name for classifying written field roles in the tree.
pub(crate) const POINT_WALK_TREE: &str = "go.walk.tree";

/// Measurement count name for classified tree elements.
pub(crate) const COUNT_ELEMENTS: &str = "elements";

/// The reasons the language declares for a name it cannot resolve statically, each named once, in the order of `Unresolved`: what a
/// row's unknown value says.
pub(crate) const UNKNOWN_REASONS: &[ryo_language::UnknownName] = &[
    ryo_language::UnknownName {
        reason: ryo_language::unknown_reason_from_le_bytes((32_u8).to_le_bytes()),
        text: ryo_language::reason_name_literal(b"dynamic-callee"),
    },
    ryo_language::UnknownName {
        reason: ryo_language::unknown_reason_from_le_bytes((33_u8).to_le_bytes()),
        text: ryo_language::reason_name_literal(b"declared-by-package"),
    },
    ryo_language::UnknownName {
        reason: ryo_language::unknown_reason_from_le_bytes((34_u8).to_le_bytes()),
        text: ryo_language::reason_name_literal(b"dot-import"),
    },
    ryo_language::UnknownName {
        reason: ryo_language::unknown_reason_from_le_bytes((35_u8).to_le_bytes()),
        text: ryo_language::reason_name_literal(b"not-text"),
    },
    ryo_language::UnknownName {
        reason: ryo_language::unknown_reason_from_le_bytes((36_u8).to_le_bytes()),
        text: ryo_language::reason_name_literal(b"unnamed"),
    },
    ryo_language::UnknownName {
        reason: ryo_language::unknown_reason_from_le_bytes((37_u8).to_le_bytes()),
        text: ryo_language::reason_name_literal(b"ambiguous-key"),
    },
];

/// Stable field-classification measurement used by relation replays.
pub(crate) const POINT_FIELD_CLASSIFICATION: &str =
    "ryo_go::domain::roles::service::RoleClassifier.classify";
