//! Static contract for lazily loading on-disk file bytes during cross-file span location.

use super::types::{ProjectSource};
use ryo_language::author::types::{SourcePath};

/// Lazily reads source bytes for a repository-relative path when locating emitted cross-file spans.
pub trait SourceReadServicePort: Sync {
    /// Reads immutable source bytes for `path`, or returns [`ProjectSource::Unavailable`].
    fn read_bytes(&self, path: SourcePath<'_>) -> ProjectSource;
}
