//! Checked wire shapes for the `query cache` entry.

use super::types::CacheSettingsSchema;
use ryo_query::outbound::cache::types::{CacheBuild, CacheDirectory, CacheLocation};
use std::path::PathBuf;

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;

/// Diagnostic used when a caller passes an empty path to `CacheAdapter::at` or `CacheAdapter::at_with`.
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

impl From<CacheSettingsSchema> for CacheLocation {
    fn from(settings: CacheSettingsSchema) -> Self {
        match PathBuf::try_from(CacheDirectorySchema {
            path: settings.directory,
        }) {
            Ok(directory) => Self {
                directory: CacheDirectory::from(directory),
                build: settings.build,
            },
            Err(CacheDirectorySchemaError::Empty) => Self {
                directory: CacheDirectory::from(PathBuf::new()),
                build: CacheBuild::Unavailable(EMPTY_CACHE_DIRECTORY_MESSAGE.into()),
            },
        }
    }
}
