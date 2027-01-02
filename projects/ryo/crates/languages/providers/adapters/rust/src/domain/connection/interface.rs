//! Contract validating raw borrowed file bytes into a reusable UTF-8 view.

use ryo_language::author::types::{ByteSlice, ValidatedSource};

/// Validates raw borrowed file bytes into a reusable UTF-8 view for the Rust provider.
pub(crate) trait ConnectionServicePort: Send + Sync {
    /// Validate `source` once, preserving valid UTF-8 prefix and recovery runs.
    fn validate_source<'a>(&self, source: ByteSlice<'a>) -> ValidatedSource<'a>;
}
