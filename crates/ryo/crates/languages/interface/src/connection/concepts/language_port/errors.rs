//! Failures returned by `LanguagePort`.

use crate::author::types::ToolMessage;

/// Why a `LanguagePort` project read failed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum LanguageError {
    /// A manifest failed to parse or a project invariant was violated.
    #[error("a manifest failed: {}", reason.as_ref())]
    Manifest {
        /// Diagnostic sentence explaining the refusal.
        reason: ToolMessage,
    },
}
