//! Counters describing the model at the end of a reset.

/// Number of container ordinals still present.
pub(crate) const REMAINING_PLACES: &str = "remaining_places";
/// Number of line offsets still present.
pub(crate) const REMAINING_LINES: &str = "remaining_lines";

/// Whether the file requested container ordinals before reset.
pub(crate) const HAD_PLACES: &str = "had_places";
/// Whether the file requested line offsets before reset.
pub(crate) const HAD_LINES: &str = "had_lines";
