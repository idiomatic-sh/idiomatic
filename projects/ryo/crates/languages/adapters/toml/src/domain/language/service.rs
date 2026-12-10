//! The `language` service: free functions named by verb over the domain's types, with no IO and
//! no ports. It says which files are TOML.

use super::constants::{EXTENSION, LOCK_FILES};
use ryo_language::{Recognition, SourcePath};

/// Whether `path` names a TOML file: one ending in `.toml`, or a lock file written in TOML.
#[must_use = "returns whether the language recognizes the file path"]
pub(crate) fn reads(path: SourcePath<'_>) -> Recognition {
    let raw: &str = path.into();
    let name = raw.rsplit('/').next().unwrap_or(raw);
    if raw.ends_with(EXTENSION) || LOCK_FILES.contains(&name) {
        Recognition::Reads
    } else {
        Recognition::Declines
    }
}
