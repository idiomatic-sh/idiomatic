//! Stable measuring-point, outcome, and count names for the `path_globs` port.

/// Measuring point covering `PathGlobsOutboundPort::compile`.
pub(crate) const POINT_PATH_GLOBS_COMPILE: &[u8] = b"path_globs.compile";

/// Measuring point covering `PathGlobsOutboundPort::parse`.
pub(crate) const POINT_PATH_GLOBS_PARSE: &[u8] = b"path_globs.parse";

/// Measuring point covering `PathGlobsOutboundPort::select`.
pub(crate) const POINT_PATH_GLOBS_SELECT: &[u8] = b"path_globs.select";

/// Count name for globs compiled in one call.
pub(crate) const COUNT_GLOBS_IN: &[u8] = b"globs_in";

/// Count name for candidate paths scanned in `select`.
pub(crate) const COUNT_PATHS_IN: &[u8] = b"paths_in";

/// Count name for path ordinals emitted by `select`.
pub(crate) const COUNT_SELECTED_OUT: &[u8] = b"selected_out";

/// Outcome name for a valid glob or compiled set.
pub(crate) const OUTCOME_OK: &[u8] = b"ok";

/// Outcome name for an invalid glob pattern.
pub(crate) const OUTCOME_BAD_GLOB: &[u8] = b"bad_glob";
