//! Markers at the start of a comment body.

/// Recognize the directive before validating the brackets, rule and reason.
pub const MARKER: &str = "tastemaker-ignore";
/// Continue reading suppressions written before bracketed directives.
pub const LEGACY_MARKER: &str = "ignore:";
/// A pending deletion directive, handled separately from finding suppression.
pub const DELETE_MARKER: &str = "tastemaker-delete";
