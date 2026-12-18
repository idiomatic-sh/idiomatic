//! Markers at the start of a comment body.

/// Recognize the directive before validating the brackets, rule and reason.
pub const MARKER: &str = "tastemaker-ignore";
/// A pending deletion directive, handled separately from finding suppression.
pub const DELETE_MARKER: &str = "tastemaker-delete";
