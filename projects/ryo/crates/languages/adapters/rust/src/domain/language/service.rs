//! The `language` service: free functions named by verb over the domain's types, with no IO and
//! no ports. It says which files are Rust.

use super::constants::EXTENSION;
use ryo_language::{Recognition, SourcePath};

/// Whether `path` names a Rust source file.
#[must_use = "discarding the returned value drops computed data"]
pub(crate) fn reads(path: SourcePath<'_>) -> Recognition {
    if path.as_ref().ends_with(EXTENSION) {
        Recognition::Reads
    } else {
        Recognition::Declines
    }
}
