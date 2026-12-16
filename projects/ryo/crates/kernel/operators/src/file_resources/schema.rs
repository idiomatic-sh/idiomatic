//! Retain a native capture path and lend its encoded spelling to symbol lookup.
use super::types::CapturePath;
use ryo_symbols::lookup::types::TextBytes;
use std::path::Path;
use std::sync::Arc;

/// Capture keeps the caller's path allocation, including non-Unicode spellings.
type PathStorage = Arc<Path>;

impl From<PathStorage> for CapturePath {
    fn from(path: PathStorage) -> Self {
        Self(path)
    }
}

impl<'a> From<&'a CapturePath> for TextBytes<'a> {
    fn from(path: &'a CapturePath) -> Self {
        path.0.as_os_str().as_encoded_bytes().into()
    }
}
