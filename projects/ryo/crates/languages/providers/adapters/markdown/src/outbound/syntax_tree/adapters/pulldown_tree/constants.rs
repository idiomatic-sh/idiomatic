//! Constants and soft retention caps for the `pulldown-cmark` syntax-tree adapter.

/// Behavioral identity digest encoding parser dialect/settings for warm-cache isolation.
pub(super) const PROVIDER_IDENTITY: &str = "markdown:pulldown_tree";

/// UTF-8 byte order mark prefix stripped before parsing.
pub(super) const BOM: char = '\u{FEFF}';

/// Initial traversal stack capacity for `MarkdownPreorderWalkService`.
pub(super) const WALK_STACK_INIT_CAP: usize = 64;

/// Retained node capacity cap across files per worker.
pub(super) const SOFT_CAP_NODES: usize = 4_096;

/// Retained decoded-text byte capacity cap across files per worker.
pub(super) const SOFT_CAP_TEXT_BYTES: usize = 32_768;

/// HTML comment opening delimiter.
pub(super) const HTML_COMMENT_OPEN: &str = "<!--";

/// HTML comment closing delimiter.
pub(super) const HTML_COMMENT_CLOSE: &str = "-->";

/// Empty text slice constant used as an explicit default without inline literals.
pub(super) const EMPTY_TEXT: &str = "";

/// Plain-text representation of a soft line break.
pub(super) const SOFT_BREAK_TEXT: &str = " ";

/// Plain-text representation of a hard line break.
pub(super) const HARD_BREAK_TEXT: &str = "\n";
