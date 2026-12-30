//! Static Markdown fixed-name vocabulary and file-extension constants.

/// Fixed operator and delimiter spellings registered by the Markdown provider.
pub(crate) const MARKDOWN_FIXED_NAMES: &[&str] = &[
    "-", "*", "+", ".", ")", "`", "~", "_", "**", "__", "#", "##", "###", "####", "#####",
    "######", ">",
];

/// Recognized Markdown file extensions (matched ASCII case-insensitively without leading dot).
pub(crate) const MARKDOWN_EXTENSIONS: &[&str] = &["md", "markdown", "mkd", "mkdn", "mdown", "mdx"];
