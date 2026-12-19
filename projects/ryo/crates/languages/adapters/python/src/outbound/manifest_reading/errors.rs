//! The `manifest_reading` port's failures.

use ryo_language::author::types::ToolMessage;

/// Why an operation of `project` failed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum ManifestReadingError {
    /// The tool that reads manifests could not read one.
    #[error("{}", reason.as_ref())]
    Unreadable {
        /// What the tool said.
        reason: ToolMessage,
    },
}
