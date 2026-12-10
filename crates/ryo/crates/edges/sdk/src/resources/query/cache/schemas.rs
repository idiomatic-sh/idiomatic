//! Checked wire shapes for the `query cache` entry.

use std::path::PathBuf;

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;

/// Caller-supplied cache directory path before emptiness validation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CacheDirectorySchema {
    /// Candidate native directory path.
    pub(super) path: PathBuf,
}

/// Refusal returned when a cache directory path is empty.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CacheDirectorySchemaError {
    /// The supplied path had no components.
    Empty,
}

impl TryFrom<CacheDirectorySchema> for PathBuf {
    type Error = CacheDirectorySchemaError;

    fn try_from(schema: CacheDirectorySchema) -> Result<Self, Self::Error> {
        if schema.path.as_os_str().is_empty() {
            return Err(CacheDirectorySchemaError::Empty);
        }
        Ok(schema.path)
    }
}
