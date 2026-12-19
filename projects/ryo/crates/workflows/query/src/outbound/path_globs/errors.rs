//! Failures returned by the `path_globs` outbound port.

use crate::outbound::path_globs::types::{GlobRefusal, GlobSchema};

/// Why a path glob pattern could not be parsed or compiled.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum PathGlobsError {
    /// The pattern text is not a valid path glob.
    #[error("`{glob}` is not a glob: {reason}")]
    BadGlob {
        /// The original glob text supplied by the caller.
        glob: GlobSchema,
        /// The parser's explanation for why the glob is invalid.
        reason: GlobRefusal,
    },
}
