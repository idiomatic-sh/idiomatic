//! Static HTML5 fixed-name vocabulary and file-extension constants.

/// Fixed names registered by the HTML5 provider.
pub(crate) const HTML_FIXED_NAMES: &[&str] = &["no-quirks", "limited-quirks", "quirks"];

/// Recognized HTML5 file extensions (matched ASCII case-insensitively without leading dot).
pub(crate) const HTML_EXTENSIONS: &[&str] = &["html", "htm", "xhtml", "shtml"];
