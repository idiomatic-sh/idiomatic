//! Checked wire shapes for the `query cache` entry.

use ryo_query::outbound::cache::types::CacheFailure;
use std::path::PathBuf;

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;

/// Diagnostic used when a caller passes an empty path to `cache::at` or `cache::at_with`.
const EMPTY_CACHE_DIRECTORY_MESSAGE: &str = "cache directory path must not be empty";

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

/// Decodes a caller-supplied cache directory through [`CacheDirectorySchema`].
pub(super) fn read(directory: PathBuf) -> Result<PathBuf, CacheFailure> {
    match PathBuf::try_from(CacheDirectorySchema { path: directory }) {
        Ok(valid_dir) => Ok(valid_dir),
        Err(CacheDirectorySchemaError::Empty) => {
            Err(CacheFailure::from(EMPTY_CACHE_DIRECTORY_MESSAGE))
        }
    }
}
