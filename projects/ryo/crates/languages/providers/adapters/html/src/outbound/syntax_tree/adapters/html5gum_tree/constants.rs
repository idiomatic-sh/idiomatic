//! Static constants for the `html5gum_tree` flat-arena HTML5 adapter.

/// Behavioral identity digest encoding parser dialect/settings for warm-cache isolation.
pub(super) const PROVIDER_IDENTITY: &str = "html:html5gum_tree";

/// Optional leading UTF-8 BOM character stripped before tokenizing.
pub(super) const BOM: char = '\u{feff}';

/// Initial stack capacity for iterative preorder DOM traversal.
pub(super) const WALK_STACK_INIT_CAP: usize = 64_usize;

/// Initial child buffer capacity for iterative preorder DOM traversal.
pub(super) const CHILD_VEC_INIT_CAP: usize = 16_usize;

/// Maximum recorded node count retained in worker-local storage across files.
pub(super) const RETAIN_NODE_CAP: usize = 4_096_usize;

/// Maximum decoded text slab bytes retained in worker-local storage across files.
pub(super) const RETAIN_SLAB_BYTES: usize = 32_768_usize;

/// Maximum recorded token capacity retained in worker-local storage across files.
pub(super) const RETAIN_TOKEN_CAP: usize = 4_096_usize;

/// Maximum parse diagnostics retained in worker-local storage across files.
pub(super) const RETAIN_DIAG_CAP: usize = 256_usize;

/// Maximum retained capacity for reusable parser scratch buffers inside `HtmlTreeBuilder`.
pub(super) const RETAIN_SCRATCH_CAP: usize = 1_024_usize;

/// Decimal radix reported for numeric HTML attribute values.
pub(super) const DECIMAL_RADIX: i64 = 10_i64;

/// HTML ASCII whitespace characters defined by the WHATWG Infra Standard.
pub(super) const HTML_WHITESPACE: [char; 5] = ['\t', '\n', '\u{0c}', '\r', ' '];

/// Empty text slice constant used as an explicit default without inline literals.
pub(super) const EMPTY_TEXT: &str = "";

/// Canonical HTML5 document quirks mode strings.
pub(super) const MODE_NO_QUIRKS: &str = "no-quirks";
/// Canonical HTML5 limited-quirks mode string.
pub(super) const MODE_LIMITED_QUIRKS: &str = "limited-quirks";
/// Canonical HTML5 quirks mode string.
pub(super) const MODE_QUIRKS: &str = "quirks";

/// Canonical HTML comment opening delimiter (`<!--`).
pub(super) const COMMENT_OPEN: &str = "<!--";
/// Bogus HTML comment opening delimiter (`<!`).
pub(super) const COMMENT_OPEN_SHORT: &str = "<!";
/// Canonical HTML comment closing delimiter (`-->`).
pub(super) const COMMENT_CLOSE: &str = "-->";

/// Canonical structural HTML tag names.
pub(super) const TAG_HTML: &str = "html";
/// Canonical `<head>` tag name.
pub(super) const TAG_HEAD: &str = "head";
/// Canonical `<body>` tag name.
pub(super) const TAG_BODY: &str = "body";
/// Canonical `<frameset>` tag name.
pub(super) const TAG_FRAMESET: &str = "frameset";
/// Canonical `<table>` tag name.
pub(super) const TAG_TABLE: &str = "table";
/// Canonical `<tbody>` tag name.
pub(super) const TAG_TBODY: &str = "tbody";
/// Canonical `<template>` tag name.
pub(super) const TAG_TEMPLATE: &str = "template";
/// Canonical `<svg>` tag name.
pub(super) const TAG_SVG: &str = "svg";
/// Canonical `<math>` tag name.
pub(super) const TAG_MATH: &str = "math";
/// Canonical `<title>` tag name.
pub(super) const TAG_TITLE: &str = "title";
/// Canonical `<textarea>` tag name.
pub(super) const TAG_TEXTAREA: &str = "textarea";
/// Canonical `<script>` tag name.
pub(super) const TAG_SCRIPT: &str = "script";
/// Canonical `<plaintext>` tag name.
pub(super) const TAG_PLAINTEXT: &str = "plaintext";
/// Canonical `<tr>` tag name.
pub(super) const TAG_TR: &str = "tr";
/// Canonical `<td>` tag name.
pub(super) const TAG_TD: &str = "td";
/// Canonical `<th>` tag name.
pub(super) const TAG_TH: &str = "th";

/// Canonical HTML `id` attribute name.
pub(super) const ATTR_ID: &str = "id";

/// SVG HTML-integration-point tag names.
pub(super) const SVG_HTML_INTEGRATION_TAGS: &[&str] = &["foreignObject", "desc", "title"];

/// `MathML` text-integration-point tag names.
pub(super) const MATHML_HTML_INTEGRATION_TAGS: &[&str] =
    &["mi", "mo", "mn", "ms", "mtext", "annotation-xml"];

/// HTML RAWTEXT element tag names.
pub(super) const RAWTEXT_TAGS: &[&str] =
    &["style", "xmp", "iframe", "noembed", "noframes", "noscript"];

/// Bit flag in `TextRef::len_tagged` indicating bytes live in `HtmlArena::slab`.
pub(super) const SLAB_TAG_BIT: u32 = 1_u32 << 31_u32;

/// Sentinel value for `NodeIdx::NONE`.
pub(super) const NODE_IDX_NONE: u32 = u32::MAX;

/// Attribute flag bit: attribute explicitly specifies a value (`=`).
pub(crate) const NODE_FLAG_HAS_VALUE: u8 = 1_u8 << 0_u32;
/// Attribute flag bit: attribute value was enclosed in `"` or `'`.
pub(crate) const NODE_FLAG_QUOTED: u8 = 1_u8 << 1_u32;
/// Attribute/text flag bit: raw source contained a character reference decoded into value.
pub(crate) const NODE_FLAG_ESCAPED: u8 = 1_u8 << 2_u32;
/// Attribute flag bit: attribute belongs to a foreign namespace (`xlink`, `xml`, `xmlns`).
pub(crate) const NODE_FLAG_FOREIGN_NS: u8 = 1_u8 << 3_u32;
