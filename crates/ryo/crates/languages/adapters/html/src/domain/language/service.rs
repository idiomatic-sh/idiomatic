//! The `language` service: free functions named by verb over the domain's types, with no IO and
//! no ports. It says which files are html.

use super::constants::{EXTENSION, SHORT_EXTENSION};
use ryo_language::{Recognition, SourcePath};

/// Whether `path` names a html file: one ending in `.html` or `.htm`.
#[must_use = "returns whether this path is recognized as an HTML document"]
pub(crate) fn reads(path: SourcePath<'_>) -> Recognition {
    let raw = <&str>::from(path);
    if raw.ends_with(EXTENSION) || raw.ends_with(SHORT_EXTENSION) {
        Recognition::Reads
    } else {
        Recognition::Declines
    }
}
