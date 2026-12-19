//! The names of the `language` concept: the file names the language reads, text that came from disk.

use ryo_language::ReasonName;
use ryo_language::UnknownName;
use ryo_language::UnknownReason;
use ryo_language::connection::concepts::vocabulary::types::SkippedDirectory;
/// The ending of the paths of go files.
pub(crate) const EXTENSION: &str = ".go";

/// The manifest filename for a Go module.
pub(crate) const MODULE_BASENAME: &str = "go.mod";

/// Path separator for Go source paths.
pub(crate) const PATH_SEPARATOR: char = '/';

/// The directories the language never reads: the go command does not match the packages of a `vendor` directory with `./...` (`go help packages`).
pub(crate) const SKIPS: &[SkippedDirectory] = &[SkippedDirectory::literal(b"vendor")];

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
pub(crate) const UNKNOWN_REASONS: &[UnknownName] = &[
    UnknownName {
        reason: UnknownReason::declared::<32_u8>(),
        text: ReasonName::literal("dynamic-callee"),
    },
    UnknownName {
        reason: UnknownReason::declared::<33_u8>(),
        text: ReasonName::literal("declared-by-package"),
    },
    UnknownName {
        reason: UnknownReason::declared::<34_u8>(),
        text: ReasonName::literal("dot-import"),
    },
    UnknownName {
        reason: UnknownReason::declared::<35_u8>(),
        text: ReasonName::literal("not-text"),
    },
    UnknownName {
        reason: UnknownReason::declared::<36_u8>(),
        text: ReasonName::literal("unnamed"),
    },
    UnknownName {
        reason: UnknownReason::declared::<37_u8>(),
        text: ReasonName::literal("ambiguous-key"),
    },
];

/// Reclaim per-file relation storage.
pub(crate) const POINT_WORKER_RESET: &str = "go.worker.reset";
/// Reclaim parser storage and reset the grammar state.
pub(crate) const POINT_PARSER_RESET: &str = "go.parser.reset";
