//! Constants for the zero-copy `cssparser` syntax-tree adapter.

/// Stable provider identity digest for warm-cache isolation.
pub(super) const PROVIDER_IDENTITY: &str = "css:cssparser_tree";

/// Leading UTF-8 byte order mark stripped before tokenization.
pub(super) const BOM: char = '\u{feff}';

/// Opening CSS block-comment delimiter.
pub(super) const COMMENT_OPEN: &str = "/*";

/// Closing CSS block-comment delimiter.
pub(super) const COMMENT_CLOSE: &str = "*/";

/// Empty unit suffix for unitless CSS `<number-token>` values.
pub(super) const EMPTY_SUFFIX: &str = "";

/// Percent unit suffix for CSS `<percentage-token>` values.
pub(super) const PERCENT_SUFFIX: &str = "%";

/// Prefix identifying CSS custom properties (whose values may hold curly blocks).
pub(super) const CUSTOM_PROPERTY_PREFIX: &str = "--";

/// ASCII `!` delimiter introducing a declaration's `!important` flag.
pub(super) const IMPORTANT_BANG: &str = "!";

/// ASCII `important` keyword closing a declaration's `!important` flag.
pub(super) const IMPORTANT_KEYWORD: &str = "important";

/// Initial stack capacity for preorder traversal.
pub(super) const WALK_STACK_INIT_CAP: usize = 64;

/// Maximum retained node vector capacity in worker storage across files.
pub(super) const SOFT_CAP_NODES: usize = 4_096;

/// Maximum retained decoded text buffer capacity in worker storage across files (`16 KiB`).
pub(super) const SOFT_CAP_TEXT_BYTES: usize = 16 * 1024;

/// Maximum retained expression-key scratch UTF-8 buffer capacity per pool slot (`4 KiB`).
pub(super) const SOFT_CAP_EXPR_KEY_BYTES: usize = 4 * 1024;

/// Maximum retained expression-key delimiter stack capacity per pool slot.
pub(super) const SOFT_CAP_EXPR_DELIMS: usize = 64;

/// Maximum number of reusable expression-key scratch slots retained in worker storage.
pub(super) const SOFT_CAP_EXPR_KEY_SLOTS: usize = 2;

/// CSS at-rules whose curly block holds declarations and/or nested rules per CSS specifications.
pub(super) const RULE_BODY_AT_RULES: &[&str] = &[
    "media",
    "supports",
    "container",
    "layer",
    "scope",
    "starting-style",
    "document",
    "font-face",
    "page",
    "keyframes",
    "counter-style",
    "property",
    "font-feature-values",
    "font-palette-values",
    "view-transition",
    "position-try",
    "viewport",
    "swash",
    "annotation",
    "ornaments",
    "stylistic",
    "styleset",
    "character-variant",
    "top-left-corner",
    "top-left",
    "top-center",
    "top-right",
    "top-right-corner",
    "bottom-left-corner",
    "bottom-left",
    "bottom-center",
    "bottom-right",
    "bottom-right-corner",
    "left-top",
    "left-middle",
    "left-bottom",
    "right-top",
    "right-middle",
    "right-bottom",
];
