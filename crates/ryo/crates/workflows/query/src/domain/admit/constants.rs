//! String constants used by the `admit` domain concept.

/// Display text for [`super::types::FlagState::Raised`].
pub(super) const FLAG_RAISED_TEXT: &str = "true";

/// Display text for [`super::types::FlagState::Lowered`].
pub(super) const FLAG_LOWERED_TEXT: &str = "false";

/// Substring distinguishing a missing-parameter refusal during load classification.
pub(super) const MISSING_PARAMETER_SUBSTR: &str = "missing parameter";
